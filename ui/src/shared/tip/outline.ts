import type { BufferAttribute } from "three";
import { axesOf, type Turn, type V3, WAIST } from "../space.ts";
import type { Shapes, Shot } from "./body.ts";

/** How Tip is seen while he is in no scene. Pixels are those of the screen. */
export interface Sight {
  /** In the picture: x to the right, y into it, z up. Without a turn he stands and looks at us. */
  turn: Turn;
  /** How far away his middle is, in units, how many pixels a unit has there, and how far beside our line of sight he is, to the right and up, as a share of the distance. */
  far: number;
  unit: number;
  beside: readonly [number, number];
  /** From the light of the forest, 0, to the light that he has at home, 1. */
  home: number;
  /** The dark into which he goes, in units: how far its lip is above his middle and its own middle to the right of him, and how deep it is until nothing of him may be seen. */
  dark: { lip: number; beside: number; deep: number };
}
/** A part of the picture around his middle, in pixels: its left and upper edge seen from there, and its size. */
export interface Cut { left: number; top: number; width: number; height: number }

type Skin = Pick<Shapes, "joints" | "solid" | "fur">;
/** A vertex that follows a joint less than this does not count for its box. */
const FOLLOWS = 0.01;
/** The most that his fur grows with his size, as in `furFor`. */
const LENGTHEN = 1.35;

/** Knows how much of a picture he needs. */
export class Outline {
  readonly #boxes: { slot: number; corners: V3[] }[];

  constructor(shapes: Skin) { this.#boxes = boxesOf(shapes); }

  /**
   * A part of the picture with all of him in it, whatever he does. Skin lies between the places to which its joints would
   * take it, so nothing of him is ever outside of the boxes around everything that follows a joint.
   */
  around({ skeleton: { bones } }: Pick<Shot, "skeleton">, { far, unit, beside: [bx, bz], turn }: Sight): Cut {
    const [x, y, z] = axesOf(turn);
    let [left, right, top, low] = [Infinity, -Infinity, Infinity, -Infinity];
    for (const { slot, corners } of this.#boxes) {
      const m = bones.subarray(slot * 12, slot * 12 + 12);
      for (const [a, b, c] of corners) {
        const px = m[0]! * a + m[1]! * b + m[2]! * c + m[3]!, py = m[4]! * a + m[5]! * b + m[6]! * c + m[7]!, pz = m[8]! * a + m[9]! * b + m[10]! * c + m[11]! - WAIST;
        const deep = x[1] * px + y[1] * py + z[1] * pz, k = (unit * far) / Math.max(1, far + deep);
        const sx = (bx * far + x[0] * px + y[0] * py + z[0] * pz) * k - bx * far * unit, sy = bz * far * unit - (bz * far + x[2] * px + y[2] * py + z[2] * pz) * k;
        [left, right, top, low] = [Math.min(left, sx), Math.max(right, sx), Math.min(top, sy), Math.max(low, sy)];
      }
    }
    return { left, top, width: right - left, height: low - top };
  }
}

/** For each joint the corners of a box around everything that follows it, fur and all, as it lies in the model. */
function boxesOf({ joints, solid, fur }: Skin): { slot: number; corners: V3[] }[] {
  const boxes = joints.map(() => ({ from: [Infinity, Infinity, Infinity], to: [-Infinity, -Infinity, -Infinity] }));
  for (const shape of [solid, fur]) {
    const { position, joint, weight, comb, fur: long } = shape.attributes as Record<string, BufferAttribute | undefined>;
    for (let i = 0; i < position!.count; i++) {
      const p = [position!.getX(i), position!.getY(i), position!.getZ(i)], lid = long?.getY(i) ?? 0;
      // As in the shader: a lid lies on the ball of the eye, and strands stand up from the skin and lean over.
      const k = lid > 0 ? lid / Math.hypot(p[0]!, p[1]!, p[2]!) : 1, round = long && comb ? long.getX(i) * LENGTHEN * (0.75 + 8 * Math.hypot(comb.getX(i), comb.getY(i), comb.getZ(i))) : 0;
      for (let n = 0; n < 4; n++) {
        if (weight!.getComponent(i, n) < FOLLOWS) continue;
        const { from, to } = boxes[joint!.getComponent(i, n)]!;
        for (let c = 0; c < 3; c++) { from[c] = Math.min(from[c]!, p[c]! * k - round); to[c] = Math.max(to[c]!, p[c]! * k + round); }
      }
    }
  }
  return boxes.flatMap(({ from, to }, slot) => (from[0]! > to[0]! ? [] : [{
    slot, corners: Array.from({ length: 8 }, (_, i): V3 => [(i & 1 ? to : from)[0]!, (i & 2 ? to : from)[1]!, (i & 4 ? to : from)[2]!]),
  }]));
}
