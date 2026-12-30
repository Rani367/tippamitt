import { add, clamp, cross, mix, RAD, unit, type V3 } from "../space.ts";
import { trunkAt } from "./numbers.ts";
import type { Piece } from "./read.ts";

/*
 * Where the bark is. The trunk is lumpy, has rims and holes, and boughs grow out of it, so whoever wants to hold on to it
 * has to ask what is really drawn and not only how thick the trunk is there.
 */

/** From the middle of the trunk to its surface, at an angle in degrees and a height. */
export type Bark = (angle: number, z: number) => number;

/** Without a drawing there is only the smooth trunk. */
export const SMOOTH: Bark = (_, z) => trunkAt(z).radius;

/** The grid that remembers the surface: columns around the trunk, rows for each unit of height, and how high it reaches. */
const AROUND = 180, ROWS = 8, TOP = 46;
/** Gaps in the bark up to this many columns are filled from beside them. */
const GAP = 4;

/** What stands out from the trunk further than this is a bough. */
export const RIM = 0.45;
/** How deep a point is in the wood, less than nothing outside of it, and the way straight out. A bough is no reason to go all the way around it, and a hole is none to reach into it. */
export function deepIn(bark: Bark, [px, py, z]: V3): { deep: number; out: V3 } {
  const { x, y, radius } = trunkAt(z), far = Math.hypot(px - x, py - y), stands = Math.max(0, bark(Math.atan2(py - y, px - x) / RAD, z) - radius);
  return { deep: radius + Math.min(stands, Math.max(0, 2 * RIM - stands)) - far, out: [(px - x) / far, (py - y) / far, 0] };
}

/** Reads the surface off the shapes of the forest: where a line straight out from the middle of the trunk leaves it. */
export function barkOf(pieces: readonly Piece[]): Bark {
  const high = TOP * ROWS + 1, far = new Float32Array(AROUND * high), column = 2 * Math.PI / AROUND;
  for (const { kind, geometry } of pieces) {
    if (kind !== "bark") continue;
    const at = geometry.getAttribute("position"), corners = geometry.index!.array;
    for (let t = 0; t < corners.length; t += 3) {
      const [a, b, c] = [corners[t]!, corners[t + 1]!, corners[t + 2]!], [za, zb, zc] = [at.getZ(a), at.getZ(b), at.getZ(c)];
      for (let row = Math.max(0, Math.ceil(Math.min(za, zb, zc) * ROWS)); row <= Math.min(high - 1, Math.max(za, zb, zc) * ROWS); row++) {
        // Where the triangle cuts this height, seen from the middle of the trunk.
        const z = row / ROWS, { x, y } = trunkAt(z), cut: number[] = [];
        for (const [p, q, zp, zq] of [[a, b, za, zb], [b, c, zb, zc], [c, a, zc, za]] as const) {
          if (zp <= z === zq <= z) continue;
          const s = (z - zp) / (zq - zp);
          cut.push(mix(at.getX(p), at.getX(q), s) - x, mix(at.getY(p), at.getY(q), s) - y);
        }
        if (cut.length < 4) continue;
        const [px, py, qx, qy] = cut as [number, number, number, number], area = px * qy - py * qx, first = area < 0 ? Math.atan2(qy, qx) : Math.atan2(py, px);
        const wide = Math.abs(Math.atan2(area, px * qx + py * qy)), dx = qx - px, dy = qy - py;
        for (let i = Math.ceil(first / column); i * column <= first + wide; i++) {
          const cell = (i + AROUND) % AROUND + row * AROUND, out = area / (Math.cos(i * column) * dy - Math.sin(i * column) * dx);
          if (out > far[cell]!) far[cell] = out;
        }
      }
    }
  }
  // What nobody ever sees is not in the file. There the bark goes on as it does beside it, or as the smooth trunk.
  const seen = far.slice();
  for (let i = 0; i < far.length; i++) {
    const row = i - i % AROUND;
    for (let k = 1; !far[i] && k <= GAP; k++) far[i] = seen[row + (i + k) % AROUND] || seen[row + (i - k + AROUND) % AROUND]!;
    far[i] ||= trunkAt(row / AROUND / ROWS).radius;
  }
  return (angle, z) => {
    const u = ((angle / 360) % 1 + 1) % 1 * AROUND, v = clamp(z, 0, TOP - 0.001) * ROWS, i = Math.floor(u), j = Math.floor(v), k = (i + 1) % AROUND, row = j * AROUND;
    return mix(mix(far[row + i % AROUND]!, far[row + k]!, u - i), mix(far[row + AROUND + i % AROUND]!, far[row + AROUND + k]!, u - i), v - j);
  };
}

/** A place on the bark, and the way straight out of it. */
export interface Hold { at: V3; out: V3 }

const pointOn = (bark: Bark, angle: number, z: number): V3 => {
  const { x, y } = trunkAt(z), r = bark(angle, z);
  return [x + Math.cos(angle * RAD) * r, y + Math.sin(angle * RAD) * r, z];
};

/** The bark under a mitt: as flat as the mitt feels it. */
export function holdOn(bark: Bark, angle: number, z: number): Hold {
  const [a, b] = [pointOn(bark, angle + 6, z), pointOn(bark, angle - 6, z)], [c, d] = [pointOn(bark, angle, z + 0.18), pointOn(bark, angle, z - 0.18)];
  return { at: pointOn(bark, angle, z), out: unit(cross(add(a, b, -1), add(c, d, -1))) };
}

/** How uneven a place is, from 0 for smooth bark: the edge of a hollow, a hole or the root of a bough is no place to hold on to. */
export function rough(bark: Bark, angle: number, z: number): number {
  const { radius } = trunkAt(z), all = [[0, 0], [7, 0], [-7, 0], [0, 0.2], [0, -0.2]].map(([a, h]) => bark(angle + a!, z + h!) - radius);
  return Math.max(...all) - Math.min(...all) + Math.max(0, Math.abs(all[0]!) - 0.25);
}
