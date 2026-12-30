import file from "../../../../assets/forest/export/scene.json";

/*
 * The numbers of the forest: the seven stops, the trunk, and what sky, air and lamps do at each hour.
 * World space is Blender's: z is up and the camera looks towards +y. assets/forest/README.md explains every value.
 */
export type V3 = readonly [number, number, number];
type V2 = readonly [number, number];

/** A soft lamp. `at` is right, back and up from Tip's seat. */
export interface Lamp { at: V3; size: number; watts: number; colour: V3 }
export interface Hour {
  sky: V3[];
  glow: { angles: V2; colour: V3; amount: number; tight: number };
  air: { start: number; reach: number; most: number };
  mist: { left: V3; right: V3; top: V2 };
  soft: { under: V3; over: V3; amount: number };
  dew: number;
  sun: { angles: V2; colour: V3; strength: number };
  key: Lamp; fill: Lamp; tipKey: Lamp; tipRim: Lamp;
}
export interface Stop { name: string; pose: string; z: number; around: number; tree: number; tall: number; feet: number; pitch: number; lean: number; seat: V3; turn: number }
export type Scheme = "dusk" | "morning";
interface Numbers {
  camera: { fov: number; near: number; far: number; narrow: { below: number; shift: number } };
  stops: Stop[];
  trunk: { step: number; axis: V2[]; radius: number[] };
  light: { most: V3; watts: { key: number } };
  bark: { tile: number; relief: number; slope: number };
  moss: { length: number; shells: number };
  dusk: Hour[]; morning: Hour[];
}
export const NUMBERS = file as unknown as Numbers;
// Nobody stops at the burrow any more. The camera swings out on the way past it, so that Tip has room on the right flank of the trunk.
NUMBERS.stops[1]!.tree = 0.52;
export const STOPS = NUMBERS.stops.length;
export const LAST = STOPS - 1;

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

/** Any two sets of numbers of the same shape. */
export function blend<T>(a: T, b: T, t: number): T {
  if (typeof a === "number") return mix(a, b as number, t) as T;
  if (Array.isArray(a)) return a.map((v, i) => blend(v, (b as unknown[])[i], t)) as T;
  if (a && typeof a === "object") return Object.fromEntries(Object.entries(a).map(([k, v]) => [k, blend(v, (b as Record<string, unknown>)[k], t)])) as T;
  return t < 0.5 ? a : b;
}

/** The stop below a place of the climb, and how far on from it. */
export const between = (t: number): [number, number] => { const i = clamp(Math.floor(t), 0, STOPS - 2); return [i, t - i]; };

/** Middle and thickness of the trunk at a height. */
export function trunkAt(z: number): { x: number; y: number; radius: number } {
  const { step, axis, radius } = NUMBERS.trunk;
  const k = clamp(z / step, 0, axis.length - 1.001), i = Math.floor(k), f = k - i;
  return { x: mix(axis[i]![0], axis[i + 1]![0], f), y: mix(axis[i]![1], axis[i + 1]![1], f), radius: mix(radius[i]!, radius[i + 1]!, f) };
}

export interface View {
  /** Numbers of the stop, mixed between two of them on the way. */
  stop: Stop;
  /** The camera's axes on the ground, for the lamps and the glow. */
  right: V3; back: V3;
  /** Middle of the trunk at this height, and its share of the width. */
  axis: V3; tree: number; narrow: boolean;
  eye: V3;
  /** The camera's own axes. */
  across: V3; above: V3; ahead: V3;
  /** Units from top to bottom at the distance of the trunk, and that distance. */
  tall: number; far: number; aspect: number;
}

/**
 * The camera at a place of the climb, 0 to 6, in a window of any shape. `sway` moves the eye to the right
 * and up, in units, while the trunk keeps its place: near things and far things then move against each other. `aside`
 * moves the trunk to the right, as a share of the width.
 */
export function view(t: number, aspect: number, sway: V2 = [0, 0], aside = 0): View {
  const { camera, stops } = NUMBERS;
  const [i, f] = between(t), stop = blend(stops[i]!, stops[i + 1]!, f), narrow = aspect < camera.narrow.below;
  const right: V3 = [Math.cos(stop.around * RAD), Math.sin(stop.around * RAD), 0], back: V3 = [-right[1], right[0], 0];
  const { x, y } = trunkAt(stop.z), axis: V3 = [x, y, stop.z];
  const tree = stop.tree + (narrow ? camera.narrow.shift : 0) + aside, { tall } = stop, far = tall / 2 / Math.tan(camera.fov * RAD / 2);
  const middle = add([x, y, stop.z + (stop.feet - 0.5) * tall], right, -(tree - 0.5) * tall * aspect);
  const level = add([back[0] * Math.cos(stop.pitch * RAD), back[1] * Math.cos(stop.pitch * RAD), 0], UP, Math.sin(stop.pitch * RAD));
  // It turns about the trunk and not about the middle of the picture, so that the trunk stands still.
  const eye = add(add(add(middle, level, -far), right, sway[0]), UP, sway[1]);
  const hold = add(axis, UP, (stop.feet - 0.5) * tall), away = Math.hypot(...sub(hold, add(middle, level, -far)));
  const turn = sway[0] / away, tilt = sway[1] / away;
  const ahead = unit(add(add(level, right, -turn), UP, -tilt));
  const across = unit(cross(ahead, UP)), above = cross(across, ahead);
  return { stop, right, back, axis, tree, narrow, eye, across, above, ahead, tall, far, aspect };
}

/** Where a point is in the picture, as shares of its height from the top left, and how large one unit is there. */
export function project(v: View, p: V3): { x: number; y: number; unit: number } {
  const d = sub(p, v.eye), unit = v.far / (v.tall * dot(d, v.ahead));
  return { x: v.aspect / 2 + dot(d, v.across) * unit, y: 0.5 - dot(d, v.above) * unit, unit };
}
/** The point that is seen at a place of the picture, as far away as another point. */
export function unproject(v: View, x: number, y: number, like: V3): V3 {
  const deep = dot(sub(like, v.eye), v.ahead), unit = v.far / (v.tall * deep);
  return add(add(add(v.eye, v.ahead, deep), v.across, (x - v.aspect / 2) / unit), v.above, (0.5 - y) / unit);
}

/** Unit vector at angles to the right of the camera and up. */
export const toward = (v: View, across: number, up: number): V3 =>
  add(add([v.right[0] * Math.sin(across * RAD) * Math.cos(up * RAD), v.right[1] * Math.sin(across * RAD) * Math.cos(up * RAD), 0], v.back, Math.cos(across * RAD) * Math.cos(up * RAD)), UP, Math.sin(up * RAD));
/** A lamp's place in the world. */
export const lampAt = (v: View, lamp: Lamp): V3 => add(add(add(v.stop.seat, v.right, lamp.at[0]), v.back, lamp.at[1]), UP, lamp.at[2]);
