import { openForest, PLACES, type Scheme } from "./index.ts";

/**
 * Takes the still pictures of every stop, without Tip, from the live scene. Not part of the app. After a change to
 * the forest or its shaders, run this in the console of the development server and save the pictures:
 *
 *   const { takeStills } = await import("/src/shared/forest/take-stills.ts"); await takeStills()
 *
 * It gives PNG as data addresses, by name. `cwebp -q 82 -m 6 -sharp_yuv dusk-0.png -o stills/dusk-0.webp` makes the files.
 */
export async function takeStills(width = 1620, height = 1080): Promise<Record<string, string>> {
  const forest = await openForest(), made: Record<string, string> = {};
  if (!forest) throw new Error("this browser has no WebGL 2");
  for (const scheme of ["dusk", "morning"] satisfies Scheme[]) {
    for (const t of PLACES) {
      forest.draw({ t, sway: [0, 0], aside: 0, scheme, width, height, density: 1, time: 0, stir: 0, acorns: 0 }, null);
      made[`${scheme}-${t}.png`] = forest.canvas.toDataURL();
    }
  }
  forest.dispose();
  return made;
}
