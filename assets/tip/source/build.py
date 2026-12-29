"""Builds everything the app uses from Tip's source. Run with Blender in the background:

    blender --background --factory-startup --python build.py -- glb                          the model for the app
    blender --background --factory-startup --python build.py -- look poses.json out.png a,b   the app's poses, rendered here
    blender --background --factory-startup --python build.py -- export poses.json           pointer, menu bar and app icon
    blender --background --factory-startup --python build.py -- blend                       tip.blend, the rig for a person to open
"""
import json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE); sys.dont_write_bytecode = True
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
import numpy as np
import export, glb, look, props, rig, scene

ROOT = os.path.normpath(os.path.join(HERE, '..', '..', '..'))
MODEL = os.path.join(ROOT, 'ui', 'src', 'shared', 'tip', 'tip.glb')
ARGS = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []

if ARGS[:1] == ['glb']:
    parts = rig.parts()
    for p in parts: print(f"{p.name:16} {p.m.tris():6} triangles")
    stats, size = glb.export(MODEL, parts, props.props()); print("GLB", stats, size)


def render_poses(source, out, names, side=700, samples=32):
    look.materials(); cam = look.stage(); parts, held, poses, imgs = rig.parts(), props.props(), json.load(open(source)), []
    for n in names:
        coll = look.new_coll(n); scene.show(coll, parts, poses[n], held); bpy.data.objects['floor'].hide_render = n in ('driving', 'climb', 'peek')
        look.aim(cam, 14, 5, (.16, 0, 1.), 2.2 * 1.7); look.render(out + '.tmp.png', side, side, samples); imgs.append(look.over(look.load(out + '.tmp.png'), look.fog(side, side))); os.remove(out + '.tmp.png'); look.drop(coll)
    look.save(out, np.hstack(imgs))

if ARGS[:1] == ['look']: render_poses(ARGS[1], ARGS[2], ARGS[3].split(','), *(int(a) for a in ARGS[4:]))
elif ARGS[:1] == ['export']: export.everything(json.load(open(ARGS[1])), os.path.join(HERE, '..', 'export'))
elif ARGS[:1] == ['blend']: scene.save_rig(os.path.join(HERE, 'tip.blend'))
