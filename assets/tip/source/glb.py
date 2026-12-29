"""Bakes Tip into one compact glTF file: occlusion, colour mask, fur length and comb direction on the vertices,
a tiling strand texture, a tiling knit texture (normal and height) and the iris."""
import json, math, os, struct, tempfile
import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree
from shapes import *
from textures import iris_pixels, knit, strands
from rig import KEYS, bind_skin, joints, pose_part

PLAIN, KNIT, IRIS, LIGHT_SPOT = 0, 1, 2, 3                       # what the solid shader does with a vertex
SOLID = {'mouth line': (LINE, .35), 'nose': (LINE * 1.15, 1.), 'mouth': (lin("#5A1F2E"), .2), 'tongue': (lin("#F2818A"), .5), 'teeth': (lin("#FFFBF2"), .4),
         'eye': (LINE, .3), 'glint': (A(1, 1, 1), 0.), 'lid line': (LINE, .25), 'lowlid line': (LINE, .25), 'rim': (lin('#EBCDB8'), .2), 'mitt': (None, .05), 'cuff': (None, .05)}

# ------------------------------------------------------------------ occlusion
def occlusion(parts, rays=72, reach=.55):
    """How much sky each vertex sees in the bind pose, 0 to 1."""
    S = bind_skin(joints()); posed = [pose_part(p, S, {}) for p in parts]; V, F, o = [], [], 0
    for p, m in zip(parts, posed):
        if p.lod == 'light' or p.name.startswith(('glint', 'mouth', 'tongue', 'teeth')): continue
        V.append(m.V); F += (m.Q + o).tolist() + (m.T + o).tolist(); o += len(m.V)
    tree = BVHTree.FromPolygons(np.vstack(V).tolist(), F)
    k = np.arange(rays) + .5; z = 1 - k / rays; r = np.sqrt(1 - z * z); a = k * math.pi * (3 - math.sqrt(5)); D = np.stack([r * np.cos(a), r * np.sin(a), z], -1)
    out = []
    for p, m in zip(parts, posed):
        n = m.normals(); ao = np.ones(len(n))
        if 'lid' in p.name: out.append(ao); continue            # hidden in the bind pose, in plain sight later
        if p.name in ('mouth', 'tongue', 'teeth'): out.append(ao * .9); continue
        for i in range(len(n)):
            z_ = n[i]; x_ = unit(np.cross(z_, A(0, 0, 1) if abs(z_[2]) < .9 else A(1, 0, 0))); y_ = np.cross(z_, x_); R = np.stack([x_, y_, z_]); at = Vector(m.V[i] + z_ * .012)
            seen = weight = 0.
            for d in D:
                hit = tree.ray_cast(at, Vector(d @ R), reach); weight += d[2]; seen += d[2] * (1 if hit[0] is None else min(1, hit[3] / reach) ** 1.5)
            ao[i] = seen / weight
        if p.name.startswith('head'):                       # a deep shadow around the eyes would look like spectacles once they shut
            near = np.min([np.linalg.norm(((p.m.at['rest'] - F[:3, 3]) @ F[:3, :3]) / ES, axis=1) for F in EYES], 0) - 1
            ao = np.maximum(ao, .84 * (1 - sstep(.25, .60, near)))
        out.append(ao)
    return out

# ------------------------------------------------------------------ textures
def png(px, linear):
    """Bytes of a PNG. px holds the values to store."""
    h, w = px.shape[:2]; im = bpy.data.images.new("bake", w, h, alpha=px.shape[2] == 4); im.colorspace_settings.name = 'Non-Color' if linear else 'sRGB'
    im.alpha_mode = 'CHANNEL_PACKED'
    b = np.ones((h, w, 4), np.float32); b[..., :px.shape[2]] = px; im.pixels.foreach_set(np.clip(b, 0, 1).ravel())
    path = os.path.join(tempfile.gettempdir(), f"tip-bake-{os.getpid()}.png"); im.filepath_raw = path; im.file_format = 'PNG'; im.save(); bpy.data.images.remove(im)
    data = open(path, 'rb').read(); os.remove(path); return data

# ------------------------------------------------------------------ vertices
def corners(part):
    """Splits vertices where texture coordinates differ. Returns source vertex, coordinates and triangles."""
    m = part.m
    if part.uv is None:
        uv = m.at.get('uv', np.zeros((len(m.V), 2))); return np.arange(len(m.V)), uv, np.vstack([m.Q[:, [0, 1, 2]], m.Q[:, [0, 2, 3]], m.T])
    q, t = part.uv; who = np.concatenate([m.Q.ravel(), m.T.ravel()]); uv = np.vstack([q.reshape(-1, 2), t.reshape(-1, 2)])
    _, first, inv = np.unique(np.column_stack([who, np.round(uv * 512)]), axis=0, return_index=True, return_inverse=True); inv = inv.ravel(); n = m.Q.size
    Q, T = inv[:n].reshape(-1, 4), inv[n:].reshape(-1, 3); return who[first], uv[first], np.vstack([Q[:, [0, 1, 2]], Q[:, [0, 2, 3]], T])

def influences(part, names, n):
    W = np.zeros((n, len(names)))
    for j, w in part.weights.items(): W[:, names.index(j)] = w
    j = np.argsort(-W, 1)[:, :4]; w = np.take_along_axis(W, j, 1); w /= w.sum(1, keepdims=True); q = np.round(w * 255).astype(int); q[:, 0] += 255 - q.sum(1)
    return np.where(q > 0, j, 0).astype(np.uint8), q.astype(np.uint8)

class Glb:
    def __init__(s): s.bin = bytearray(); s.doc = dict(asset=dict(version="2.0", generator="Tip, assets/tip/source"), bufferViews=[], accessors=[])
    def view(s, data, **kw):
        s.bin += b'\0' * (-len(s.bin) % 4); s.doc['bufferViews'].append(dict(buffer=0, byteOffset=len(s.bin), byteLength=len(data), **kw)); s.bin += data; return len(s.doc['bufferViews']) - 1
    KIND = {np.dtype(np.float32): 5126, np.dtype(np.uint8): 5121, np.dtype(np.uint16): 5123, np.dtype(np.int16): 5122}
    def accessor(s, a, target=None, normalized=False, bounds=False):
        a = np.ascontiguousarray(a); d = 1 if a.ndim == 1 else a.shape[1]; acc = dict(bufferView=s.view(a.tobytes(), **(dict(target=target) if target else {})), componentType=s.KIND[a.dtype], count=len(a), type={1: 'SCALAR', 2: 'VEC2', 3: 'VEC3', 4: 'VEC4', 16: 'MAT4'}[d])
        if normalized: acc['normalized'] = True
        if bounds: acc.update(min=a.min(0).tolist(), max=a.max(0).tolist())
        s.doc['accessors'].append(acc); return len(s.doc['accessors']) - 1
    def sparse(s, d):
        """A shape key: only the vertices that move are stored."""
        i = np.nonzero(np.abs(d).max(1) > 1e-5)[0]; v = d[i].astype(np.float32)
        acc = dict(componentType=5126, count=len(d), type='VEC3', min=np.minimum(d.min(0), 0).tolist(), max=np.maximum(d.max(0), 0).tolist())
        if len(i): acc['sparse'] = dict(count=len(i), indices=dict(bufferView=s.view(i.astype(np.uint16).tobytes()), componentType=5123), values=dict(bufferView=s.view(v.tobytes())))
        s.doc['accessors'].append(acc); return len(s.doc['accessors']) - 1
    def write(s, path):
        s.bin += b'\0' * (-len(s.bin) % 4); s.doc['buffers'] = [dict(byteLength=len(s.bin))]; j = json.dumps(s.doc, separators=(',', ':')).encode(); j += b' ' * (-len(j) % 4)
        with open(path, 'wb') as f: f.write(struct.pack('<4sII', b'glTF', 2, 28 + len(j) + len(s.bin)) + struct.pack('<I4s', len(j), b'JSON') + j + struct.pack('<I4s', len(s.bin), b'BIN\0') + s.bin)

def gather(parts, shade, names):
    """One vertex buffer from many parts, and the triangles for the full and the light version."""
    col = {k: [] for k in ('pos', 'nrm', 'uv', 'joint', 'weight', 'color', 'comb', 'mask', 'fur')}; keys = {k: [] for k in KEYS}; tris = {'all': [], 'full': [], 'light': []}; o = 0
    for p, ao in zip(parts, shade):
        src, uv, T = corners(p); uv = uv * A(1, -1) + A(0, 1); m = p.m; n = len(src); a = m.at; get = lambda k, d: a[k][src] if k in a else np.full(n, float(d)); base = p.name.split('.')[0]
        nrm = m.normals() if not p.name.startswith(('eye', 'lid', 'lowlid')) or 'line' in p.name else unit(m.V)
        nrm = m.at.get('normal', nrm)
        if p.name in ('mouth', 'tongue', 'teeth'): nrm = m.copy(m.V + p.keys['open']).normals()      # shut, they are too flat to have any
        if p.layer == 'fur': rgb = a['base'][src]; mask = np.stack([get('cream', -1), get('dark', -1), get('peach', 0), get('glow', 0)], -1)
        else:
            flat, gloss = SOLID.get(base, (None, 0)); rgb = a['base'][src] if flat is None else np.broadcast_to(flat, (n, 3))
            kind = KNIT if base in ('mitt', 'cuff') else IRIS if base == 'eye' else LIGHT_SPOT if base == 'glint' else PLAIN
            mask = np.stack([get('palm', -1), get('rib', 1), get('gloss', gloss), get('kind', kind)], -1)
        slide = np.linalg.norm(m.V, axis=1)[src] if base in ('lid', 'lowlid') else np.zeros(n)
        j, w = influences(p, names, len(m.V))
        for k, v in dict(pos=m.V[src], nrm=nrm[src], uv=uv, joint=j[src], weight=w[src], color=np.column_stack([rgb, ao[src]]), comb=a['comb'][src] if 'comb' in a else np.zeros((n, 3)), mask=mask, fur=np.stack([get('flen', 0), slide], -1)).items(): col[k].append(v)
        for k in KEYS: keys[k].append(p.keys[k][src] if k in p.keys else np.zeros((n, 3)))
        tris[p.lod].append(T + o); o += n
    return {k: np.concatenate(v) for k, v in col.items()}, {k: np.concatenate(v) for k, v in keys.items()}, {k: np.concatenate(v) if v else np.zeros((0, 3), int) for k, v in tris.items()}

def export(path, parts, props):
    g = Glb(); J_ = joints(); names = list(J_); d = g.doc; shade = occlusion(parts)
    images = {'strands': png(strands(), True), 'knit': png(knit(), True), 'iris': png(iris_pixels(256), False)}
    d['images'] = [dict(name=n, mimeType='image/png', bufferView=g.view(b)) for n, b in images.items()]; d['samplers'] = [dict(wrapS=10497, wrapT=10497, magFilter=9729, minFilter=9987)]
    d['textures'] = [dict(name=n, source=i, sampler=0) for i, n in enumerate(images)]; d['materials'] = [dict(name='fur', pbrMetallicRoughness=dict(metallicFactor=0, roughnessFactor=.85)), dict(name='solid', pbrMetallicRoughness=dict(metallicFactor=0, roughnessFactor=.6))]
    d['meshes'], d['nodes'] = [], []; stats = {}
    for n, (par, X) in J_.items():
        L = X if par is None else np.linalg.inv(J_[par][1]) @ X; sc = np.linalg.norm(L[:3, :3], axis=0); q = Matrix((L[:3, :3] / sc).tolist()).to_quaternion()
        d['nodes'].append(dict(name=n, translation=L[:3, 3].tolist(), rotation=[q.x, q.y, q.z, q.w], scale=sc.tolist()))
    for n, (par, _) in J_.items():
        if par: d['nodes'][names.index(par)].setdefault('children', []).append(names.index(n))
    # Eye parts are stored in the eye's own unit sphere, so their inverse bind matrix is the identity.
    ibm = np.stack([np.eye(4) if n.startswith(('eye', 'lid')) else np.linalg.inv(X) for n, (_, X) in J_.items()])
    d['skins'] = [dict(name='Tip', joints=list(range(len(names))), skeleton=0, inverseBindMatrices=g.accessor(ibm.transpose(0, 2, 1).reshape(-1, 16).astype(np.float32)))]
    def mesh(name, layer, ps, sh, skinned=True):
        c, keys, tris = gather(ps, sh, names if skinned else ['root'])
        at = dict(POSITION=g.accessor(c['pos'].astype(np.float32), 34962, bounds=True), NORMAL=g.accessor(c['nrm'].astype(np.float32), 34962), TEXCOORD_0=g.accessor(c['uv'].astype(np.float32), 34962),
                  COLOR_0=g.accessor(np.round(np.clip(c['color'], 0, 1) * 65535).astype(np.uint16), 34962, True), _MASK=g.accessor(c['mask'].astype(np.float32), 34962))
        if layer == 'fur': at.update(_COMB=g.accessor(np.round(np.clip(np.column_stack([c['comb'], 0 * c['comb'][:, 0]]) / 8, -1, 1) * 32767).astype(np.int16), 34962, True))
        if skinned: at.update(_FUR=g.accessor(c['fur'].astype(np.float32), 34962), JOINTS_0=g.accessor(c['joint'], 34962), WEIGHTS_0=g.accessor(c['weight'], 34962, True))
        prim = lambda T: dict(attributes=at, indices=g.accessor(T.astype(np.uint16).ravel(), 34963), material=0 if layer == 'fur' else 1)
        used = {k: v for k, v in keys.items() if np.abs(v).max() > 1e-5} if skinned else {}
        targets = [dict(POSITION=g.sparse(v)) for v in used.values()]
        for suffix, lod in (('', 'full'), ('.light', 'light')):
            if lod == 'light' and not len(tris['light']): continue
            T = np.concatenate([tris['all'], tris[lod]]); assert T.max() < 65535; pr = prim(T); stats[name + suffix] = (len(c['pos']), len(T))
            if targets: pr['targets'] = targets
            d['meshes'].append(dict(name=name + suffix, primitives=[pr], **(dict(extras=dict(targetNames=list(used)), weights=[0] * len(used)) if targets else {})))
            d['nodes'].append(dict(name='mesh ' + name + suffix, mesh=len(d['meshes']) - 1, **(dict(skin=0) if skinned else {})))
    for layer in ('fur', 'solid'):
        ps = [(p, a) for p, a in zip(parts, shade) if p.layer == layer]; mesh(layer, layer, [p for p, _ in ps], [a for _, a in ps])
    for name, ps in props.items(): mesh('prop.' + name, 'solid', ps, [np.ones(len(p.m.V)) for p in ps], False)
    # Blender and Tip are Z up, glTF is Y up. The app reads the joints directly and needs no turn.
    d['nodes'].append(dict(name='Tip', rotation=[-math.sqrt(.5), 0, 0, math.sqrt(.5)], children=[0] + [i for i, n in enumerate(d['nodes']) if n['name'].startswith('mesh ')])); d['scenes'] = [dict(name='Tip', nodes=[len(d['nodes']) - 1])]; d['scene'] = 0
    g.write(path); return stats, os.path.getsize(path)
