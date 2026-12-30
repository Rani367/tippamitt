/*
 * Places and turns in space. z is up, and Tip looks towards -y, as in Blender.
 */
export type V3 = readonly [number, number, number];

export const RAD = Math.PI / 180;
export const UP: V3 = [0, 0, 1];
export const mix = (a: number, b: number, t: number): number => a + (b - a) * t;
export const clamp = (n: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, n));
export const smooth = (a: number, b: number, n: number): number => { const t = clamp((n - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
export const add = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const unit = (a: V3): V3 => { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

/** How somebody is turned, as x, y, z, w. */
export type Turn = readonly [number, number, number, number];
/** Tip in the world: the middle of his body, and how he is turned. */
export interface Body { at: V3; turn: Turn }

/** From his feet to the middle of his body. */
export const WAIST = 0.75;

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
