import { type Bark, type Hold, holdOn, rough } from "./bark.ts";
import { add, clamp, cross, dot, LAST, mix, NUMBERS, RAD, sub, trunkAt, UP, unit, type V3, view } from "./numbers.ts";

/*
 * Tip's way up the tree: his seats, and the line on the bark along which he goes from one to the next. It winds from one
 * flank of the trunk to the other, beside the boughs and the hollows, and always where the camera can see him.
 */

/** How somebody is turned, as x, y, z, w. */
export type Turn = readonly [number, number, number, number];
/** Tip in the world: the middle of his body, and how he is turned. */
export interface Body { at: V3; turn: Turn }

/** From his feet to the middle of his body. */
export const WAIST = 0.75;
/** From the bark to the middle of a body that lies against it. */
const CLEAR = 0.49;
/** How much of the line's slant he leans into. */
const SLANT = 0.7;

/** The turn that takes x, y and z to these three directions. */
export function turnOf(x: V3, y: V3, z: V3): Turn {
  const w = Math.sqrt(Math.max(0, 1 + x[0] + y[1] + z[2])) / 2, a = Math.sqrt(Math.max(0, 1 + x[0] - y[1] - z[2])) / 2, b = Math.sqrt(Math.max(0, 1 - x[0] + y[1] - z[2])) / 2, c = Math.sqrt(Math.max(0, 1 - x[0] - y[1] + z[2])) / 2;
  // The largest of the four gives the signs of the others.
  const most = Math.max(w, a, b, c), k = 1 / (4 * most);
  if (most === w) return [(y[2] - z[1]) * k, (z[0] - x[2]) * k, (x[1] - y[0]) * k, w];
  if (most === a) return [a, (y[0] + x[1]) * k, (z[0] + x[2]) * k, (y[2] - z[1]) * k];
  if (most === b) return [(y[0] + x[1]) * k, b, (z[1] + y[2]) * k, (z[0] - x[2]) * k];
  return [(z[0] + x[2]) * k, (z[1] + y[2]) * k, c, (x[1] - y[0]) * k];
}
/** His three directions: to his left, out of his back, and up through his head. */
export function axesOf([x, y, z, w]: Turn): [V3, V3, V3] {
  return [
    [1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)], [2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)], [2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)],
  ];
}
/** The shorter way from one turn to another. */
export function between(a: Turn, b: Turn, t: number): Turn {
  const same = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3], far = Math.acos(Math.min(1, Math.abs(same))), s = Math.sin(far);
  const [p, q] = s < 1e-4 ? [1 - t, t] : [Math.sin((1 - t) * far) / s, Math.sin(t * far) / s], k = same < 0 ? -q : q;
  return [a[0] * p + b[0] * k, a[1] * p + b[1] * k, a[2] * p + b[2] * k, a[3] * p + b[3] * k];
}
/** Somebody who looks that way, with this up. */
export function facing(ahead: V3, up: V3): Turn {
  const back = unit(sub(ahead, [0, 0, 0]).map((n) => -n) as unknown as V3), z = unit(add(up, back, -dot(up, back)));
  return turnOf(cross(back, z), back, z);
}

/** Three rows of four numbers that put Tip there. */
export function placeOf({ at, turn }: Body, size = 1): number[] {
  const [x, y, z] = axesOf(turn), feet = add(at, z, -WAIST * size);
  return [0, 1, 2].flatMap((r) => [x[r]! * size, y[r]! * size, z[r]! * size, feet[r]!]);
}

/** His seats: on his feet, turned to the camera and a little to its left. */
export const SEATS: readonly Body[] = NUMBERS.stops.map(({ seat, turn }, stop) => {
  const { eye } = view(stop, 1.5), way = Math.atan2(eye[1] - seat[1], eye[0] - seat[0]) - turn * RAD;
  return { at: add(seat, UP, WAIST), turn: facing([Math.cos(way), Math.sin(way), 0], UP) };
});

/** The line on the bark: height, and degrees from the side that faces us, plus to our right. */
const LINE: readonly (readonly [z: number, angle: number])[] = [
  [1.9, -34], [3.2, -8], [5.4, 52], [7.8, 66], [9.8, 50], [12.4, 0], [13.6, -12], [15.0, -42], [16.4, -46], [18.6, -6], [20.2, -12], [21.7, -44], [23.8, 0],
  [25.4, -12], [26.9, -20], [28.4, -52], [29.6, -48], [31.6, -2], [33.6, -4], [35.0, -36], [37.2, 4], [38.9, -14],
];
/** Every slope of the line, so that it has no corner and never swings out further than its points. */
const SLOPES = LINE.map(([z, angle], i) => {
  const before = LINE[i - 1], after = LINE[i + 1];
  if (!before || !after) return 0;
  const [p, q] = [(angle - before[1]) / (z - before[0]), (after[1] - angle) / (after[0] - z)];
  return p * q <= 0 ? 0 : 2 * p * q / (p + q);
});
/** Where the line is at a height, as an angle around the trunk, and how fast it goes to our right there. */
export function lineAt(z: number): { angle: number; slope: number } {
  const at = clamp(z, LINE[0]![0], LINE.at(-1)![0]), i = Math.min(LINE.length - 2, LINE.findLastIndex(([low]) => low <= at)), [z0, a] = LINE[i]!, [z1, b] = LINE[i + 1]!;
  const h = z1 - z0, t = (at - z0) / h, m = SLOPES[i]! * h, n = SLOPES[i + 1]! * h;
  const angle = a + t * (m + t * (3 * (b - a) - 2 * m - n + t * (m + n - 2 * (b - a))));
  return { angle: angle - 90, slope: (m + t * (2 * (3 * (b - a) - 2 * m - n) + t * 3 * (m + n - 2 * (b - a)))) / h };
}

const STEP = 0.05;
/** How far it is along the line to each height. */
const LONG = [0];
for (let z = LINE[0]![0]; z < LINE.at(-1)![0] - STEP / 2; z += STEP) LONG.push(LONG.at(-1)! + STEP * Math.hypot(1, lineAt(z + STEP / 2).slope * RAD * (trunkAt(z).radius + CLEAR)));
/** The way along the line to a height, and the height after a way. */
export const wayTo = (z: number): number => { const k = clamp((z - LINE[0]![0]) / STEP, 0, LONG.length - 1.001), i = Math.floor(k); return mix(LONG[i]!, LONG[i + 1]!, k - i); };
export function heightAfter(way: number): number {
  const i = clamp(LONG.findIndex((n) => n > way) - 1, 0, LONG.length - 2);
  return LINE[0]![0] + STEP * (way >= LONG.at(-1)! ? LONG.length - 1 : i + clamp((way - LONG[i]!) / (LONG[i + 1]! - LONG[i]!), 0, 1));
}

/** Where he leaves the bark for a seat and comes onto it from there: above the seat, and below it. Heights of his middle over the seat. */
const OVER = 1.65, UNDER = 0.35, DIVE = -0.6;
export function doorOf(place: number, from: "above" | "below", dives = false): number {
  const z = NUMBERS.stops[place]!.seat[2];
  // The rim of the topmost hollow stands out so far that he takes it from further below.
  return from === "above" ? z + (place === 0 ? 1.9 : OVER) : place === LAST ? z - 1.2 : z + (dives ? DIVE : UNDER);
}
/** Where he shows his face on the way: open bark on a flank of the trunk, one place above every seat. */
export const LOOKOUTS: readonly number[] = [5.2, 15.95, 22.4, 29.1, 35.6];
/** The place of the camera, 0 to 6, that belongs to a height of his middle. */
export function placeAt(z: number): number {
  const i = clamp(SEATS.findIndex(({ at }) => at[2] > z) - 1, 0, LAST - 1);
  return z >= SEATS[LAST]!.at[2] ? LAST : clamp(i + (z - SEATS[i]!.at[2]) / (SEATS[i + 1]!.at[2] - SEATS[i]!.at[2]), 0, LAST);
}

/** The place of the camera so many units further up. */
export function placeAbove(place: number, units: number): number {
  const i = Math.min(LAST - 1, Math.floor(place));
  return placeAt(mix(SEATS[i]!.at[2], SEATS[i + 1]!.at[2], place - i) + units);
}

/** Somewhere on the bark: angle and height of his middle, how far that is from the middle of the trunk, and where his head points, in degrees from straight up. */
export interface Cling { angle: number; z: number; far: number; heading: number }

/** How far out a body has to be so that it lies on the bark and on nothing that stands out from it. */
export function clingAt(bark: Bark, z: number, down: boolean, angle = lineAt(z).angle): Cling {
  const { radius } = trunkAt(z), under = [[0, 0], [0, 0.4], [0, -0.4], [12, 0], [-12, 0]].map(([a, h]) => clamp(bark(angle + a!, z + h!) - trunkAt(z + h!).radius, -0.1, 0.3));
  const slant = Math.atan(lineAt(z).slope * RAD * (radius + CLEAR)) / RAD * SLANT;
  return { angle, z, far: radius + CLEAR + Math.max(...under) * 0.8, heading: down ? 180 + slant : slant };
}

/** The directions on the bark at a place: up along the grain, to our right around the trunk, and straight out. */
export function grainAt(angle: number, z: number): { up: V3; side: V3; out: V3 } {
  const dir: V3 = [Math.cos(angle * RAD), Math.sin(angle * RAD), 0], [low, high] = [trunkAt(z - 0.5), trunkAt(z + 0.5)], thick = high.radius - low.radius;
  const up = unit([high.x - low.x + dir[0] * thick, high.y - low.y + dir[1] * thick, 1]), side = unit(add([-dir[1], dir[0], 0], up, dir[1] * up[0] - dir[0] * up[1]));
  return { up, side, out: cross(side, up) };
}
/** Belly to the tree. `off`: how much further from the bark than he has to be. */
export function bodyOn({ angle, z, far, heading }: Cling, off = 0): Body {
  const { x, y } = trunkAt(z), { up, side, out } = grainAt(angle, z), h = heading * RAD;
  const head = add([up[0] * Math.cos(h), up[1] * Math.cos(h), up[2] * Math.cos(h)], side, Math.sin(h));
  return { at: add([x, y, z], [Math.cos(angle * RAD), Math.sin(angle * RAD), 0], far + off), turn: turnOf(cross(out, head), out, head) };
}

/** The best place to hold on to near a wanted one: the smoothest that is not far from it, among those that he can `reach`. Null if there is none. */
export function gripNear(bark: Bark, angle: number, z: number, reach: (at: Hold) => boolean): Hold | null {
  let best: Hold | null = null, least = Infinity;
  for (const h of [0, 0.15, -0.15, 0.3, -0.3]) for (const a of [0, 6, -6, 12, -12, 18, -18]) {
    const cost = rough(bark, angle + a, z + h) * 4 + Math.abs(a) * 0.012 + Math.abs(h) * 0.5;
    if (cost >= least - 1e-9) continue;
    const at = holdOn(bark, angle + a, z + h);
    if (reach(at)) [best, least] = [at, cost];
  }
  return best;
}
