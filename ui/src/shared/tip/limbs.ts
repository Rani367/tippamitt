import { type Hand, INDEX, type Param } from "./pose.ts";
import { type Affine, after, apply, inverse, rootOf, spineOf, type V3 } from "./skeleton.ts";

/*
 * Mitts and feet that take hold of something. A pose says where the limbs are on Tip himself. Here it is the other way
 * round: a place in the world is given, and the arm or leg finds its way there, wherever his body is.
 */

/** Tip's left and right mitt, then his left and right foot. */
export const LIMBS = [0, 1, 2, 3] as const;
export type Limb = (typeof LIMBS)[number];
export const isHand = (limb: Limb): boolean => limb < 2;
/** 1 for his left, on our right when he looks at us, and -1 for his right. */
export const sideOf = (limb: Limb): 1 | -1 => (limb % 2 === 0 ? 1 : -1);

/** How a mitt or a foot lies on something: the middle of the palm or sole, where fingers or toes point, and where its back faces. */
export interface Touch { at: V3; along: V3; back: V3 }

/** Upper arm and forearm. Every other pose stretches them about this far. */
const UPPER = 0.43, FORE = 0.40;
/** From shoulder to wrist and from hip to ankle, at the most. */
export const REACH = { arm: 0.82, leg: 0.62 } as const;
/** From the joint to the middle of palm and sole: along fingers or toes, and through to the skin. */
const PALM = { along: 0.27, through: 0.115 }, SOLE = { along: 0.13, through: 0.062 };
export const SHOULDER: V3 = [0.24, 0, 0.77], HIP: V3 = [0.19, -0.03, 0.19];

const RAD = Math.PI / 180;
const sum = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (a: V3): V3 => { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };
const between = (a: V3, b: V3, t: number): V3 => sum(a, sum(b, a, -1), t);
/** The part of a direction that lies flat on a surface. */
const flat = (a: V3, out: V3): V3 => unit(sum(a, out, -dot(a, out)));

/** A direction or a touch, seen from another space. */
const turned = (m: Affine, v: V3): V3 => unit([m[0]! * v[0] + m[1]! * v[1] + m[2]! * v[2], m[4]! * v[0] + m[5]! * v[1] + m[6]! * v[2], m[8]! * v[0] + m[9]! * v[1] + m[10]! * v[2]]);
export function seenFrom(m: Affine, { at, along, back }: Touch): Touch {
  const points = turned(m, along);
  return { at: apply(m, at), along: points, back: flat(turned(m, back), points) };
}

/** One touch on its way to another. */
export function blendTouch(a: Touch, b: Touch, t: number): Touch {
  const along = unit(between(a.along, b.along, t));
  return { at: between(a.at, b.at, t), along, back: flat(between(a.back, b.back, t), along) };
}

const names = (hand: boolean, side: Hand): number[] =>
  (hand ? ["ex", "ey", "ez", "wx", "wy", "wz", "fx", "fy", "fz", "nx", "ny", "nz"] : ["kx", "ky", "kz", "rx", "ry", "rz"]).map((name) => INDEX[`${name}${side}` as Param]);
/** Which numbers of a pose belong to each limb. */
const SLOTS = [names(true, "L"), names(true, "R"), names(false, "L"), names(false, "R")] as const;

/** His body at one moment: `out` takes him into the world, `home` takes the world to him. */
export interface Trunk { out: Affine; home: Affine; spine: Affine }
export function trunkOf(pose: ArrayLike<number>, place: Affine): Trunk {
  const out = after(place, rootOf(pose));
  return { out, home: inverse(out), spine: spineOf(pose) };
}

/** Where a limb begins: shoulder or hip. */
const begins = (limb: Limb, { spine }: Trunk): V3 => {
  const s = sideOf(limb), [x, y, z] = isHand(limb) ? SHOULDER : HIP;
  return isHand(limb) ? apply(spine, [x * s, y, z]) : [x * s, y, z];
};
/** Wrist or ankle for a touch. */
export const jointOf = (limb: Limb, { at, along, back }: Touch): V3 => {
  const size = isHand(limb) ? PALM : SOLE;
  return sum(sum(at, along, -size.along), back, size.through);
};

/** How much of its length a limb needs for a touch, in Tip's own space. More than 1 is out of reach. */
export function strain(limb: Limb, trunk: Trunk, touch: Touch): number {
  return Math.hypot(...sum(jointOf(limb, touch), begins(limb, trunk), -1)) / (isHand(limb) ? REACH.arm : REACH.leg);
}

/** The same touch, or as far on the way to it as the limb is long. `least`: as a share of that, how far it has to be, or the limb would fold up. */
export function within(limb: Limb, trunk: Trunk, touch: Touch, least = 0): Touch {
  const now = strain(limb, trunk, touch), wanted = Math.max(least, Math.min(1, now));
  return now === wanted ? touch : { ...touch, at: sum(touch.at, sum(jointOf(limb, touch), begins(limb, trunk), -1), wanted / Math.max(1e-6, now) - 1) };
}

/** His head as a ball, fur and cheeks and all, and what a mitt and an arm need beside it. */
const HEAD = { back: 0.02, up: 0.05, round: 0.61, mitt: 0.13, arm: 0.07 };
const headOf = (pose: ArrayLike<number>): V3 => [pose[INDEX.hx]!, pose[INDEX.hy]! + HEAD.back, pose[INDEX.hz]! + HEAD.up];
/** The way out of his head for a point that is in it or too near, or null. */
function outOf(head: V3, point: V3, room: number): V3 | null {
  const away = sum(point, head, -1), far = Math.hypot(...away), short = HEAD.round + room - far;
  return short > 0 ? sum([0, 0, 0], away, short / (far || 1)) : null;
}

/** The same touch, moved aside if his mitt or his wrist would be in his own head. */
export function besideHead(pose: ArrayLike<number>, limb: Limb, touch: Touch): Touch {
  const head = headOf(pose), middle = sum(touch.at, touch.back, PALM.through);
  let { at } = touch;
  for (const point of [jointOf(limb, touch), middle, sum(middle, touch.along, 0.2)]) {
    const push = outOf(head, sum(point, sum(at, touch.at, -1)), HEAD.mitt);
    if (push) at = sum(at, push);
  }
  return { ...touch, at };
}

/** How a limb lies in a pose, in Tip's own space. */
export function touchOf(pose: ArrayLike<number>, limb: Limb): Touch {
  const n = SLOTS[limb].map((slot) => pose[slot]!);
  let joint: V3, along: V3, back: V3;
  if (isHand(limb)) {
    joint = [n[3]!, n[4]!, n[5]!];
    along = unit([n[6]!, n[7]!, n[8]!]);
    back = flat([-n[9]!, -n[10]!, -n[11]!], along);
  } else {
    const [a, b, c] = [n[3]! * RAD, n[4]! * RAD, n[5]! * RAD], [ca, sa, cb, sb, cc, sc] = [Math.cos(a), Math.sin(a), Math.cos(b), Math.sin(b), Math.cos(c), Math.sin(c)];
    joint = [n[0]!, n[1]!, n[2]!];
    along = [-(cc * sb * sa - sc * ca), -(sc * sb * sa + cc * ca), -cb * sa];
    back = [cc * sb * ca + sc * sa, sc * sb * ca - cc * sa, cb * ca];
  }
  const size = isHand(limb) ? PALM : SOLE;
  return { at: sum(sum(joint, along, size.along), back, -size.through), along, back };
}

/** Where the elbow is in a pose. */
export const elbowOf = (pose: ArrayLike<number>, limb: Limb): V3 => { const [x, y, z] = SLOTS[limb]; return [pose[x!]!, pose[y!]!, pose[z!]!]; };

/**
 * Bends a limb so that it touches there, in Tip's own space. What is too far away it only points to: no limb is longer
 * than it is, or `stretched` times as long. `elbow` is where the elbow was in the pose he comes from, and `own` how much of that is left.
 */
export function bend(pose: Float64Array, limb: Limb, trunk: Trunk, touch: Touch, stretched = 1, elbow: V3 = [0, 0, 0], own = 0): void {
  const from = begins(limb, trunk), wanted = sum(jointOf(limb, touch), from, -1), most = (isHand(limb) ? REACH.arm : REACH.leg) * stretched;
  const far = Math.hypot(...wanted), long = Math.min(far, most), way = unit(wanted), joint = sum(from, way, long), s = sideOf(limb);
  if (!isHand(limb)) {
    const { along, back } = touch, side = cross(back, along);
    const turns = [Math.atan2(-along[2], back[2]) / RAD, Math.asin(Math.max(-1, Math.min(1, -side[2]))) / RAD, Math.atan2(side[1], side[0]) / RAD];
    [...joint, ...turns].forEach((n, i) => { pose[SLOTS[limb][i]!] = n; });
    return;
  }
  // The elbow is where both bones meet, out to his side and away from the bark.
  const upper = UPPER * stretched, fore = FORE * stretched, along = (upper ** 2 - fore ** 2 + long ** 2) / (2 * Math.max(0.05, long)), high = Math.sqrt(Math.max(0, upper ** 2 - along ** 2));
  const middle = sum(from, way, along), out = flat([0.85 * s, 0.30, -0.45], way), head = headOf(pose);
  let bent = sum(middle, out, high);
  // And clear of his own head: turned around the way to the wrist as far as that helps, and then a little out of place.
  const turns = outOf(head, between(bent, joint, 0.5), HEAD.arm);
  if (turns) bent = sum(middle, flat(sum([out[0] * high, out[1] * high, out[2] * high], turns, 2), way), high);
  bent = between(bent, elbow, own);
  const push = outOf(head, between(bent, joint, 0.5), HEAD.arm);
  if (push) bent = sum(bent, push);
  [...bent, ...joint, ...touch.along, ...sum([0, 0, 0], touch.back, -1)].forEach((n, i) => { pose[SLOTS[limb][i]!] = n; });
}
