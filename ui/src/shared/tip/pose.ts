import type { Phase } from "../bridge.ts";

/**
 * Everything about Tip that can move. Lengths are model units: Tip is about 2 units tall, stands on
 * z = 0 and faces -y, so -y is towards us. x is to our right, z is up. Angles are degrees. As we see
 * them, `turn`, `tilt` and `lean` go clockwise.
 */
const SOLO = {
  // Whole figure: place on screen, turns, size, squash
  x: 0, y: 0, turn: 0, yaw: 0, pitch: 0, size: 1, squash: 0,
  // Spine: bends the chest and carries the head along
  bow: 0, lean: 0, twist: 0,
  // Head: place, then turns
  hx: -0.03, hy: -0.07, hz: 1.28, nod: 3, tilt: 5, look: 9,
  // Where Tip looks, from -1 to 1. The eyes go first and the head follows
  gazeX: 0, gazeY: 0,
  // Lids: lidTop shuts from above, lidLow squeezes into a smile, wink shuts the eye on our right
  lidTop: 0, lidLow: 0, wink: 0, eye: 0,
  // Mouth
  grin: 0.15, open: 0, oh: 0, sad: 0,
  // Ears up, and the tuft with them
  perk: 0,
  // Tail: four points after its root, the way its flat side faces, and its width. A tail that swings free, from 0 to 1, has no way to face and rolls
  t1x: 0.36, t1y: 0.60, t1z: 0.09, t2x: 0.71, t2y: 0.62, t2z: 0.58, t3x: 0.70, t3y: 0.47, t3z: 1.10, t4x: 0.93, t4y: 0.70, t4z: 1.55,
  tnx: -0.2, tny: -1, tnz: 0.15, tw: 1, tfree: 0, troll: 0,
  // What Tip holds: place, turns, size
  px: 0, py: -0.6, pz: 0.56, pa: 0, pt: 0, pw: 0, ps: 0,
  // Air under his skin: 1 fills it like a sail, and pulls its edge straight
  sail: 0,
};

/** Every one of these exists twice, with L for Tip's own left (on our right) and R for his right. */
const PAIR = {
  // Ear leaning out, brow raised, brow worried
  ear: 0, brow: 0, worry: 0,
  // Elbow, wrist, where the mitt points, where its palm faces, curl of the mitt, thumb swung out
  ex: 0, ey: 0, ez: 0, wx: 0, wy: 0, wz: 0, fx: 0, fy: 0, fz: 0, nx: 0, ny: 0, nz: 0, curl: 0, thumb: 0,
  // Ankle, and turns of the foot
  kx: 0, ky: 0, kz: 0, rx: 0, ry: 0, rz: 0,
};

type Paired = keyof typeof PAIR;
export type Hand = "L" | "R";
export type Param = keyof typeof SOLO | `${Paired}${Hand}`;
export type Pose = Record<Param, number>;
export type Partly = Partial<Pose>;
type V3 = readonly [number, number, number];

const paired = <K extends Paired>(names: readonly K[], side: Hand, values: readonly number[]): Partly =>
  Object.fromEntries(names.map((name, i) => [`${name}${side}`, values[i]!]));

export const arm = (side: Hand, elbow: V3, wrist: V3, fingers: V3, palm: V3, curl = 0, thumb = 0): Partly =>
  paired(["ex", "ey", "ez", "wx", "wy", "wz", "fx", "fy", "fz", "nx", "ny", "nz", "curl", "thumb"], side, [...elbow, ...wrist, ...fingers, ...palm, curl, thumb]);
export const leg = (side: Hand, ankle: V3, foot: V3): Partly => paired(["kx", "ky", "kz", "rx", "ry", "rz"], side, [...ankle, ...foot]);
export const tail = (a: V3, b: V3, c: V3, d: V3, flat: V3): Partly => ({
  t1x: a[0], t1y: a[1], t1z: a[2], t2x: b[0], t2y: b[1], t2z: b[2], t3x: c[0], t3y: c[1], t3z: c[2], t4x: d[0], t4y: d[1], t4z: d[2], tnx: flat[0], tny: flat[1], tnz: flat[2],
});

const TURNS_OVER: ReadonlySet<string> = new Set([
  "x", "turn", "yaw", "lean", "twist", "hx", "tilt", "look", "gazeX", "t1x", "t2x", "t3x", "t4x", "tnx", "troll", "px", "pa", "pw",
  ...["ex", "wx", "fx", "nx", "kx", "ry", "rz"].flatMap((name) => [`${name}L`, `${name}R`]),
]);

/** The same pose seen in a mirror. */
export function mirror(pose: Partly): Partly {
  return Object.fromEntries(Object.entries(pose).map(([name, n]) => {
    const swapped = name.endsWith("L") ? `${name.slice(0, -1)}R` : name.endsWith("R") ? `${name.slice(0, -1)}L` : name;
    return [swapped, TURNS_OVER.has(name) && n !== 0 ? -n : n];
  }));
}

/** The left side, and the same on the right. */
export const both = (left: Partly): Partly => ({ ...left, ...mirror(left) });

export const REST: Pose = {
  ...SOLO,
  ...(Object.fromEntries((Object.keys(PAIR) as Paired[]).flatMap((name) => [[`${name}L`, 0], [`${name}R`, 0]])) as Record<`${Paired}${Hand}`, number>),
  ...arm("L", [0.58, -0.10, 0.52], [0.43, -0.36, 0.41], [-0.93, -0.06, 0.16], [-0.1, 1, 0.1], 20, 0),
  ...arm("R", [-0.61, -0.12, 0.55], [-0.44, -0.38, 0.47], [0.88, -0.38, -0.22], [0.25, 1, 0.05], 26, 4),
  ...leg("L", [0.215, -0.24, 0.065], [0, 0, 14]), ...leg("R", [-0.215, -0.26, 0.065], [0, 0, -12]),
  bow: 3, lean: -3, browL: 0.35, browR: 0.1,
};

export const PARAMS = Object.keys(REST) as Param[];
export const INDEX = Object.fromEntries(PARAMS.map((name, i) => [name, i])) as Record<Param, number>;

/**
 * Phases from the app, and three more: sleep, which is only for when the microphone is truly off, `ready`, the mitt held
 * out in the moment before something final, and `reading`, in place of listening for somebody who types.
 */
export type TipPhase = Phase | "asleep" | "ready" | "reading";
export type Prop = "acorn" | "card" | "microphone" | "screen" | "key";

/** Arms out, legs out, the skin between them open. */
export const GLIDE: Partly = {
  y: 0.36, yaw: 13, pitch: 5, turn: -7, size: 0.8, bow: -4, lean: 0, hx: 0, hy: -0.21, hz: 1.22, nod: -5, tilt: 7, look: 0,
  open: 0.95, eye: 0.6, browL: 1, browR: 1, earL: 14, earR: 14,
  ...both({ ...arm("L", [0.56, -0.10, 0.85], [0.96, -0.24, 0.98], [0.62, -0.30, 0.74], [0, -1, -0.25], -8, 16), ...leg("L", [0.74, -0.10, -0.08], [34, 0, 60]) }),
  ...tail([0.02, 0.36, -0.16], [0.03, 0.34, -0.50], [0, 0.22, -0.84], [-0.06, 0.04, -1.16], [0, -1, 0.2]),
};

/** Both mitts around whatever Tip was given to hold: closer together for something narrow. */
const HOLD_WIDE: Partly = {
  ...both(arm("L", [0.57, -0.12, 0.50], [0.42, -0.44, 0.42], [-0.18, -0.50, 0.86], [-0.80, 0.55, 0.1], 18, 14)), px: 0, py: -0.66, pz: 0.62, pt: -8, pa: 0, pw: 6, ps: 1.05,
};
const HOLD_NARROW: Partly = {
  ...HOLD_WIDE, ...both(arm("L", [0.56, -0.12, 0.50], [0.33, -0.42, 0.42], [-0.12, -0.62, 0.70], [-1, 0.10, 0.1], 12, 6)), py: -0.74, ps: 1.15,
};

export const POSES: Record<TipPhase, Partly> = {
  resting: {},
  listening: {
    bow: 0, lean: -5, hx: -0.05, hy: -0.06, hz: 1.275, nod: 0, tilt: -12, look: 14, gazeX: 0.25, gazeY: 0.1, grin: 0.4, browL: 1.1, browR: 0.5, worryL: 0.2, worryR: 0.1, earL: 6, perk: 0.2,
    ...arm("L", [0.62, 0.04, 0.95], [0.69, 0.10, 1.34], [-0.20, 0.02, 1], [-0.70, -0.70, 0.05], 34, 6),
    ...arm("R", [-0.42, -0.12, 0.58], [-0.30, -0.37, 0.50], [0.80, -0.22, 0.30], [0.1, 1, 0.05], 16, 4),
  },
  // Eyes on the sheet, both ears at ease: nobody is listened to
  reading: {
    ...HOLD_WIDE,
    bow: 5, lean: -2, hx: -0.02, hy: -0.10, hz: 1.265, nod: 8, tilt: 7, look: 8, gazeX: 0.15, gazeY: -0.55, eye: 0.35, grin: 0.6, browL: 1.15, browR: 0.95, worryL: 0.25, worryR: 0.2, earL: 4, earR: 4,
    pt: -22,
  },
  thinking: {
    bow: 2, lean: 2, hx: 0, hy: -0.06, hz: 1.29, nod: -3, tilt: -6, look: 8, gazeX: 0.45, gazeY: 0.75, lidTop: 0.12, grin: 0, oh: 0.12, browL: 1.2, browR: 0.1, worryR: -0.3, earL: -4, earR: 5,
    ...both(arm("L", [0.55, -0.12, 0.50], [0.36, -0.40, 0.45], [-0.10, -0.80, 0.34], [-1, 0.10, 0.1], 10, 2)),
    px: 0.02, py: -0.76, pz: 0.61, ps: 1.2, pt: -10,
  },
  driving: GLIDE,
  ready: {
    bow: 5, lean: 5, twist: -6, hx: 0.03, hy: -0.08, hz: 1.275, nod: 2, tilt: 7, look: 16, gazeX: 0.7, gazeY: -0.15, grin: 0.75, lidLow: 0.12, browL: 0.8, browR: 0.35, earL: 5, perk: 0.3,
    ...arm("L", [0.62, -0.18, 0.68], [0.92, -0.42, 0.86], [0.82, -0.40, 0.10], [0.10, 0.75, -0.8], 6, 14),
  },
  asking: {
    bow: -1, lean: 0, hx: 0, hy: -0.05, hz: 1.285, nod: -3, tilt: 5, look: 12, grin: 0.1, browL: 0.9, browR: 0.9, worryL: 0.55, worryR: 0.55, perk: 0.1,
    ...arm("L", [0.50, -0.06, 0.60], [0.66, -0.28, 0.56], [0.70, -0.36, 0.42], [-0.02, -0.80, 0.62], 12, 10),
    ...arm("R", [-0.50, -0.06, 0.60], [-0.66, -0.28, 0.56], [-0.62, -0.42, 0.42], [0.15, -0.66, 0.74], 14, 10),
  },
  yielded: {
    bow: -4, lean: 0, hx: 0, hy: -0.03, hz: 1.295, nod: -3, tilt: 3, look: 12, eye: 1, oh: 0.45, grin: 0, browL: 1.4, browR: 1.4, perk: 0.3,
    ...both(arm("L", [0.60, -0.04, 0.70], [0.86, -0.18, 0.94], [0.30, -0.12, 1], [-0.12, -1, 0], 4, 14)),
  },
  done: {
    bow: -2, lean: 2, hx: 0.01, hy: -0.06, hz: 1.285, nod: 2, tilt: 7, look: 11, lidLow: 1, open: 0.85, browL: 1, browR: 1, perk: 0.2,
    ...both(arm("L", [0.50, -0.20, 0.36], [0.21, -0.47, 0.42], [-0.20, -0.62, 0.76], [-1, 0.1, -0.1], 2, 0)),
  },
  stuck: {
    bow: 5, lean: -2, hx: -0.03, hy: -0.09, hz: 1.255, nod: 6, tilt: -8, look: 12, gazeX: 0.5, gazeY: -0.2, lidTop: 0.16, sad: 0.85, grin: 0, browL: 0.6, browR: 0.6, worryL: 1.1, worryR: 1.1, earL: 58, earR: 58, perk: -0.25,
    ...arm("L", [0.56, -0.16, 0.56], [0.66, -0.42, 0.64], [0.42, -0.75, 0.28], [0.1, -0.32, 1], 20, 12),
    ...arm("R", [-0.50, -0.04, 0.58], [-0.60, -0.16, 0.50], [-0.22, -0.36, -0.90], [0.75, 0.6, -0.4], 14, 0),
    px: 0.80, py: -0.68, pz: 0.95, ps: 1, pa: 10, pt: 8,
    ...tail([0.36, 0.60, 0.07], [0.78, 0.60, 0.22], [1.00, 0.48, 0.58], [1.18, 0.62, 0.92], [-0.25, -1, 0.3]),
  },
  asleep: {
    bow: 26, lean: 0, hx: -0.06, hy: -0.42, hz: 0.70, nod: 10, tilt: -11, look: 9, lidTop: 1, grin: 0.35, earL: 16, earR: 12, perk: -0.25, browL: 0.2, browR: 0.2,
    ...both(arm("L", [0.62, -0.26, 0.30], [0.50, -0.62, 0.16], [-0.95, -0.35, 0.03], [0, 0.1, -1], 6, 0)),
    ...tail([0.52, 0.42, 0.11], [0.86, -0.14, 0.12], [0.58, -0.80, 0.11], [-0.10, -1.08, 0.10], [0, -0.45, 1]),
  },
};

/** What Tip holds in a phase when it was not given anything else. */
export const OWN_PROP: Partial<Record<TipPhase, Prop>> = { thinking: "acorn", stuck: "acorn", reading: "card" };

/** Phases where Tip's mitts are needed for something else, so a given prop is put away. */
const BUSY: ReadonlySet<TipPhase> = new Set(["driving", "yielded", "asleep", "stuck", "done"]);

export function propIn(phase: TipPhase, given: Prop | null): Prop | null {
  if (given && !BUSY.has(phase)) return given;
  return OWN_PROP[phase] ?? null;
}

export function poseOf(phase: TipPhase, given: Prop | null = null): Pose {
  const holds = given !== null && !BUSY.has(phase) && !(given === "acorn" && phase === "thinking");
  return { ...REST, ...POSES[phase], ...(holds ? (given === "card" || given === "screen" ? HOLD_WIDE : HOLD_NARROW) : {}) };
}
