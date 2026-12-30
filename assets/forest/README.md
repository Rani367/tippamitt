# Tip's forest

The tree of the tour, built by script. `export/` is what the app draws. The app draws it from `ui/src/shared/forest`, and those shaders are the reference. `studio/` is the first version of the same scene without Tip. It still explains every formula below, but the app has moved on: Tip's shadow, lamps that carry over between stops, softer moss, moss grain on the bark, and a warmer sun on the forest floor. The scene has seven places and the tour six stops: nobody stops at the burrow, place 1, and the camera swings out there because Tip passes on the right flank of the trunk.

| File | What it does |
|---|---|
| `wood.py`, `leaves.py`, `yonder.py` | Shapes: the tree, its leaves, and what stands around it |
| `paint.py` | Materials, sky, air and lamps for Blender |
| `hours.py` | Sky, air, mist and lamps of every stop, at dusk and in the morning |
| `build.py` | Puts it together, renders stills, holds the seven stops |
| `export.py` | Bakes the light and writes `export/` |
| `words.html`, `check.py` | The interface's words over a picture, and their contrast against its real pixels |
| `raw/` | The stills without words |

```sh
node poses.ts /tmp/poses.json
b() { blender --background --factory-startup --threads 4 --python build.py -- "$@"; }
b still /tmp/poses.json 'raw/%.png' start,home 1620 1080 72
b still /tmp/poses.json 'raw/%.png' 'light,light home' 1620 1080 72      # light is the start in the morning
b export                                                                 # export/, about 20 minutes on four threads
b export keep                                                            # new files with the light of the last bake, kept in the temp folder
python3 check.py raw/home.png home 6 dark 1080 720                       # picture, words, stop, scheme, window
cd ../../ui && SAVE_TO=/tmp/forest npx vite --config ../assets/forest/studio/vite.config.ts --port 5341      # /studio/?stop=3&scheme=morning
```

## The files of the app

| File | Size | What it holds |
|---|---|---|
| `forest.glb` | 3013 KB | All shapes, split by height, with the light of everything but bark and ground |
| `light-tree.webp` | 339 KB | 2048 x 2048, light on the bark |
| `light-ground.webp` | 69 KB | 1024 x 1024, light on the ground |
| `bark.webp` | 369 KB | 1024 x 1024, shape of the bark |
| `bark-tint.webp` | 84 KB | 1024 x 1024, colour of the bark |
| `moss.webp` | 234 KB | 512 x 512, strands of moss, and the noise of all materials |
| `rosette.webp` | 43 KB | 512 x 512, the leaves on a card |
| `scene.json` | 36 KB | Camera, places, sky, air, mist and lamps |

Together 4.1 MB and 97,573 triangles. One picture draws 38,000 to 53,000 of them in 13 to 22 draw calls, without Tip.

**World.** One unit is the same as for Tip, who is about 2 tall. Z is up and the camera looks towards +y. The numbers are stored that way. The node `Forest` carries a turn to glTF's Y up, for other programs. Leave it out in the app, as with `tip.glb`.

**Pictures are WebP.** WebKit and three.js decode it by themselves, so nothing has to be loaded or downloaded for it, unlike KTX2. All six pictures hold numbers, not colours: load them with `createImageBitmap(blob, { premultiplyAlpha: "none", colorSpaceConversion: "none" })`, `flipY = false`, `NoColorSpace` and mipmaps. The first row is v = 0. They have no alpha.

| Picture | Red | Green | Blue | Repeats |
|---|---|---|---|---|
| `bark.webp` | slope along u, 0.5 is flat, 0 and 1 are 2.5 | slope along v | height | yes |
| `bark-tint.webp` | a number for every plate | fibre | fine noise, not used yet | yes |
| `rosette.webp` | form: light on top, dark at the root | a number for every leaf | outline, cut at 0.5 | no |
| `moss.webp` | distance to the nearest strand, in cells | a number for every strand | soft noise, 8 steps across the tile | yes |
| `light-tree.webp`, `light-ground.webp` | sun | lamp | sky | no |

One bark tile is 2.3 units wide and 4.6 tall. One moss tile is 4/3 units, with 40 strands across.

**Light.** Each place has three numbers without colour: sun, lamp and sky. The two pictures and every `_LIGHT` store them alike:

```glsl
vec3 l = stored * stored * light.most;                 // light.most from scene.json
lit = sun.colour * sun.strength / PI * l.x             // the sun, with its shadows
    + key.colour * key.watts / light.watts.key * l.y   // the two soft lamps near Tip. fill is already inside
    + mix(soft.under, soft.over, 0.5 + n.z / 3.0) * soft.amount * l.z;
result = colour * lit;
```

So dusk and morning share one bake: only the values of `scene.json` change. Every stretch of the tree holds the sun and the lamps of its own stop, and they hand over half way between two stops. `daylight()` in `shaders.ts` also lets bumps turn the light. Tip is not in the bake. His shadow has to be live, and `tipKey` and `tipRim` light only him.

### forest.glb

Every mesh node has `extras`: `kind`, `part` (0 to 6, the stop it is nearest to, only for things that are cut by height) and `low` and `high`, its reach in height. Draw a piece when it lies between 4.6 below and 7.6 above the height of the camera's stop. With less, foliage pops into the picture during a climb. The crowns and the canopy belong to every stop. The app's `forest.ts` also holds the rules for the ground, the lawn and the neighbours.

Short numbers are normalized and padded to four bytes, so an attribute can be wider in memory than its type says.

| Kind | Attributes besides POSITION and NORMAL | How it is drawn |
|---|---|---|
| `bark` | `TEXCOORD_0` bark of the trunk, `_ALONG` bark of the bough, `TEXCOORD_1` place in `light-tree`, `_MARKS`: how much of the bough's bark shows, dark, calm, moss | Reads the bark twice and mixes. Black where `dark` is high, whatever the air does |
| `moss` | `TEXCOORD_1` in `light-tree`, `_FUR`: how much, strand length | `moss.shells` instances as layers. Layer `h` (0.2 to 1) moves by `normal * long * smoothstep(0.02, 0.85, much) * h - up * 0.3 * long * h * h * much`, with `long = length * moss.length`. No uv for the strands: the shader takes the plane the surface faces |
| `ground` | `TEXCOORD_1` in `light-ground`, `_MARKS.w`: moss | |
| `lawn` | `TEXCOORD_1` in `light-ground`, `_FUR`: how much, strand length, moss | As `moss`, on the ground around Tip |
| `foliage`, `crowns`, `canopy` | `TEXCOORD_0` corner of the card, `COLOR_0`: colour, and how low it lies in its cushion, `_LIGHT` | Cards with `rosette`. NORMAL is the round shape of the cushion, not of the card |
| `foliage inside`, `canopy inside` | `_LIGHT` | The dark behind the cards, one colour. `canopy inside` also belongs to `crowns`: draw them together |
| `neighbours` | `TEXCOORD_0` bark, `_MARKS.w`: moss, `_LIGHT` | Bark without bumps |
| `small` | `COLOR_0`: colour and gloss, `_LIGHT` | Acorns, mushrooms, stones |
| `leaf` | `TEXCOORD_0`: along the leaf, and out from its middle | Two leaf meshes, instanced through `EXT_mesh_gpu_instancing`: TRANSLATION, ROTATION, SCALE, `_TINT` colour, `_LIGHT` |

Colours in the file are linear. The cards and the moss need alpha to coverage with four samples, or their edges flicker. Keep the alpha of the picture at 1 while doing so (see the blending in `forest.ts`), or the page shines through at every edge.

### scene.json

All colours are linear. Angles are degrees. "Right" and "back" are the camera's axes on the ground at that stop: `right = (cos around, sin around, 0)`, `back = (-sin around, cos around, 0)`.

- `camera`: vertical field of view, near, far, and `narrow`: below this shape of window (width over height) the trunk moves right by `shift`.
- `stops[7]`: `z` height, `around` how far the camera has walked around the tree, `tree` where the trunk stands as a share of the width, `tall` units from top to bottom, `feet` where Tip's feet are as a share of the height from the top, `pitch`, `lean` of the trunk to the right for every unit up, `seat` Tip's place, `turn` how far he looks to the left of the camera, `pose` the name in `poses.ts`.
- `trunk`: middle (x, y) and radius of the trunk at every half unit of height.
- `cut`: the heights where the tree is cut.
- `light`, `bark`, `moss`, `sky`: the constants used above and below.
- `dusk[7]`, `morning[7]`: the hour at each stop.
  - `sky`: 64 colours from 30 degrees below the horizon to 90 above, in even steps.
  - `glow`: the warm spot. `angles` to the right and up, `colour`, `amount`, `tight`.
  - `air`: `start`, `reach`, `most`. `mist`: `left` and `right` as begin, full and most, `top` as heights above Tip's feet.
  - `soft`, `dew`, and the lamps `sun`, `key`, `fill`, `tipKey`, `tipRim`. Sun angles as for the glow. A lamp's `at` is right, back and up from `seat`.

**Camera** at a place `t` of the climb, 0 to 6. Mix the numbers of the two stops around `t`, take the middle of the trunk at that height, then:

```
tree   = stop.tree + (aspect < narrow.below ? narrow.shift : 0)
middle = (axis.x, axis.y, z + (feet - 0.5) * tall) - right * (tree - 0.5) * tall * aspect
ahead  = back * cos(pitch) + up * sin(pitch)
eye    = middle - ahead * tall / 2 / tan(fov / 2)
```

One spring for `t` moves everything: `view()` and `at()` in `forest.ts`. There is no need for a spring of its own for any other value.

**Sky and air.** `skyAt()` and `aired()` in `shaders.ts`. The colour of the sky in a direction is the ramp plus the glow. Everything fades into the sky behind it with distance. In the morning mist also lies to the left and right of the trunk, so that dark words and the trail stay readable. The glow turns with the place of the trunk, so that it keeps to the tree in every window.

## Words over the picture

Quiet words need the full text colour (`words.html` does this). Worst contrast of any word, trail and button at each stop, from `check.py`, which leaves out the lowest twentieth of the pixels behind each line:

| | Start | The burrow | Settling in | Your yes | with the guide | Say hello | Try it | Home |
|---|---|---|---|---|---|---|---|---|
| Stills, dusk, 1080 x 720 | 5.2 | 5.7 | 4.7 | 5.6 | 5.6 | 6.0 | 4.6 | 4.8 |
| Stills, morning, 1080 x 720 | 5.1 | 4.8 | 5.8 | 6.0 | 5.7 | 5.7 | 5.6 | 5.4 |
| `studio/`, dusk, worst of 860 x 600, 1080 x 720, 1280 x 800, 1720 x 1080 | 6.0 | 5.4 | 4.7 | 5.7 | 4.5 | 5.7 | 4.6 | 4.8 |
| `studio/`, morning, the same windows | 5.4 | 4.7 | 5.7 | 5.9 | 5.7 | 5.6 | 5.4 | 5.4 |

`studio/` draws the forest without Tip. The morning mist was changed afterwards at Permissions, so that the trail does not begin on the dark trunk, and at Try it, where the headline stands higher. The pictures in `raw/` show it as it was.

In narrow windows the trail has a ground of its own, as in the app.
