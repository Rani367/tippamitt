import { HOME_TAIL } from "../flight/flight.ts";
import { PLACES } from "../shared/forest/index.ts";
import type { Partly, Prop } from "../shared/tip/index.ts";
import { arm, both, leg, tail } from "../shared/tip/pose.ts";

export interface Stance { pose?: Partly; prop?: Prop }
/** How Tip sits at a stop while there is nothing to do, as in assets/forest/poses.ts. */
export const STANCES: Partial<Record<number, Stance>> = {
  // Foot of the tree: at rest, eyes on the person
  0: { pose: { look: 8, tilt: 6, nod: 1, grin: 0.35, browL: 0.7, browR: 0.5 } },
  // Beside the store, with the next acorn
  1: { prop: "acorn" },
  // Low on the legs, arms back, eyes on the notch, and his tail where the rim hides nothing of it: he takes it along when he leaves
  5: {
    pose: {
      squash: 0.13, bow: 10, lean: -5, hx: -0.05, hy: -0.17, hz: 1.24, nod: -13, tilt: 5, look: -5, gazeX: -0.45, gazeY: 0.75, open: 0.7, grin: 0.8, eye: 0.35, browL: 1.1, browR: 1.1, perk: 0.35, earL: 6, earR: 6,
      ...tail(...HOME_TAIL),
      ...both({ ...arm("L", [0.60, 0.02, 0.66], [0.90, -0.10, 0.86], [0.55, -0.10, 0.82], [0, -1, -0.1], 0, 14), ...leg("L", [0.27, -0.24, 0.065], [0, 0, 20]) }),
    },
  },
};

/** The same for a place of the forest. */
export const stanceAt = (place: number): Stance | undefined => STANCES[PLACES.indexOf(place as (typeof PLACES)[number])];
