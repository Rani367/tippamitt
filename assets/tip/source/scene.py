"""Puts Tip into a Blender scene: posed by the app's skin matrices, or as a rig for a person to open."""
import bpy
import numpy as np
from mathutils import Matrix, Vector
import glb, look, rig
from shapes import M, ap, shells, to_object

def show(coll, parts, pose, held=None, only=None):
    """Puts the posed parts into the scene with the render materials. The skinning is the app's."""
    S = {n: np.vstack([np.reshape(m, (3, 4)), [0, 0, 0, 1]]) for n, m in pose['joints'].items()}; k = pose['size']
    for p in parts:
        if p.lod == 'light' or (only and not only(p.name)): continue
        m = rig.pose_part(p, S, pose['keys']); base = p.name.split('.')[0]
        if p.layer == 'fur':
            m.at['flen'] = m.at['flen'] * k; m.at.setdefault('h', np.zeros(len(m.V))); to_object(p.name, m, look.MATS['fur'], coll); to_object(p.name + ' fur', shells(m), look.MATS['fur'], coll)
        else:
            mat = {'mouth line': 'line', 'lid line': 'line', 'lowlid line': 'line', 'teeth': 'tooth', 'eye': 'iris', 'glint': 'glint'}.get(base, base)
            if p.uv is not None: m = flat_uv(p, m)
            to_object(p.name, m, look.MATS[mat], coll)
    if held and pose['prop']:
        X = np.vstack([np.reshape(pose['prop']['at'], (3, 4)), [0, 0, 0, 1]])
        for p in held[pose['prop']['name']]:
            m = p.m.copy(ap(X, p.m.V)); m = flat_uv(p, m) if p.uv is not None else m; to_object(p.name, m, look.prop_material(p), coll)

def flat_uv(p, m):
    """Corner coordinates become vertex coordinates on a mesh that is split along its seams."""
    src, uv, T = glb.corners(p); return M(m.V[src], (), T, uv=uv, **{k: v[src] for k, v in m.at.items() if k != 'uv'})

def save_rig(path):
    """Bind pose, skeleton, vertex groups and shape keys, from the same numbers as the glTF file."""
    look.materials(); cam = look.stage(); coll = look.new_coll('Tip'); J = rig.joints(); S = rig.bind_skin(J)
    arm = bpy.data.armatures.new('Tip skeleton'); ao = bpy.data.objects.new('Tip skeleton', arm); coll.objects.link(ao); bpy.context.view_layer.objects.active = ao; bpy.ops.object.mode_set(mode='EDIT')
    first = {}
    for n, (par, _) in J.items(): first.setdefault(par, n)
    for n, (par, X) in J.items():
        b = arm.edit_bones.new(n); b.head = Vector(X[:3, 3]); child = first.get(n); tail = J[child][1][:3, 3] if child else X[:3, 3] + X[:3, 2] / max(np.linalg.norm(X[:3, 2]), 1e-6) * .12
        b.tail = Vector(tail if np.linalg.norm(tail - X[:3, 3]) > .02 else X[:3, 3] + np.array([0, 0, .1])); b.parent = arm.edit_bones[par] if par else None
    bpy.ops.object.mode_set(mode='OBJECT')
    for p in rig.parts():
        if p.lod == 'light': continue
        m = rig.pose_part(p, S, {}); base = p.name.split('.')[0]; m.at.setdefault('h', np.zeros(len(m.V)))
        mat = 'fur' if p.layer == 'fur' else {'mouth line': 'line', 'lid line': 'line', 'lowlid line': 'line', 'teeth': 'tooth', 'eye': 'iris'}.get(base, base)
        if p.uv is not None and p.layer == 'solid': m.at['uv'] = np.zeros((len(m.V), 2)); m.at['uv'][m.Q.ravel()] = p.uv[0].reshape(-1, 2); m.at['uv'][m.T.ravel()] = p.uv[1].reshape(-1, 2)
        o = to_object(p.name, m, look.MATS[mat], coll); o.parent = ao; o.modifiers.new('skeleton', 'ARMATURE').object = ao
        for j, w in p.weights.items():
            g = o.vertex_groups.new(name=j)
            for i, x in enumerate(np.broadcast_to(w, len(m.V))):
                if x > .004: g.add([i], float(x), 'REPLACE')
        if p.keys: o.shape_key_add(name='Basis')
        for k in p.keys:
            sk = o.shape_key_add(name=k); sk.data.foreach_set('co', rig.pose_part(p, S, {k: (1, 1)}).V.ravel().astype(np.float32)); sk.value = 0
    look.aim(cam, 14, 5, (.16, 0, 1.), 3.); bpy.context.preferences.filepaths.save_version = 0; bpy.ops.wm.save_as_mainfile(filepath=path)
