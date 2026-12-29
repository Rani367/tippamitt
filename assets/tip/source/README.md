# Tip, the source

Tip is built by script. Nothing the app uses is edited by hand.

| File | What it does |
|---|---|
| `shapes.py` | Every shape: head, lids, mitts, tail, gliding skin |
| `rig.py` | Bind pose, joints, weights, shape keys, and the same skinning as the app's shader |
| `props.py` | Acorn, card, microphone, screen, key |
| `textures.py`, `glb.py` | Strand, knit and iris textures, occlusion, and the glTF file |
| `look.py`, `scene.py` | Materials, light and camera for renders, and `tip.blend` |
| `export.py` | Pointer, menu bar poses and app icon, into `../export` |
| `poses.ts` | Writes the app's poses as skin matrices, so that Blender renders what the app shows |
| `studio/` | A page that draws the live Tip, films his movements, measures them and saves the stills |

From this folder, one step at a time:

```sh
b() { blender --background --factory-startup --python build.py -- "$@"; }
b glb                                              # ui/src/shared/tip/tip.glb
node poses.ts /tmp/poses.json
b look /tmp/poses.json hero.png hero 1400 64       # any poses, side by side
b export /tmp/poses.json                           # ../export
b blend                                            # tip.blend
```

After a change to the model, a pose or the shader, save the stills again. Use a Chromium browser, because WebKit cannot write WebP:

```sh
cd ../../../ui && npx vite --config ../assets/tip/source/studio/vite.config.ts --port 5317
# in the console of http://127.0.0.1:5317/
await studio.stills()
```

`stills/acorn.webp` is the acorn that keeps Tip's place in the hollow while he is out. The practice window of the tour shows the pictures from `../export/pointer`, so the mitt is the same one as on the desktop.

`tip.blend` is written from the scripts for looking around and trying things. Changes made in it do not reach the app.

The pointer's hot spot is in `../export/pointer/pointer.json`, in points from the top left. `mitt-pat` is for the moment of the click.

## Cost of a frame

Median milliseconds at two pixels per point on an M5, in WebKit, from `studio.measure(size)`:

| Size | 64 | 120 | 160 | 320 |
|---|---|---|---|---|
| Script and graphics card together | 0.50 | 0.79 | 1.08 | 1.42 |

Script alone stays near 0.1 ms. WebKit's clock is too coarse to split it further. At 120 frames a second there are 8.3 ms. Nothing is drawn while Tip is still. A base M1 has not been measured.
