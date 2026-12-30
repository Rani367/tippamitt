import { INDEX, type Param } from "./pose.ts";

/** A turn, stretch and shift: three rows of four, as the vertex shader reads them. */
export type Affine = readonly number[];
export type V3 = readonly [number, number, number];

const RAD = Math.PI / 180;
const IDENTITY: Affine = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];

const clamp = (n: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, n));
const smooth = (a: number, b: number, n: number): number => { const t = clamp((n - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const add = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const lerp = (a: V3, b: V3, t: number): V3 => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const length = (a: V3): number => Math.hypot(a[0], a[1], a[2]);
const unit = (a: V3, fallback: V3 = [0, 0, 1]): V3 => { const l = length(a); return l > 1e-6 ? [a[0] / l, a[1] / l, a[2] / l] : fallback; };

/** a after b. */
export function after(a: Affine, b: Affine): Affine {
  const out = new Array<number>(12);
  for (let r = 0; r < 12; r += 4) {
    const x = a[r]!, y = a[r + 1]!, z = a[r + 2]!;
    for (let c = 0; c < 4; c++) out[r + c] = x * b[c]! + y * b[4 + c]! + z * b[8 + c]!;
    out[r + 3]! += a[r + 3]!;
  }
  return out;
}

export const apply = (m: Affine, p: V3): V3 => [
  m[0]! * p[0] + m[1]! * p[1] + m[2]! * p[2] + m[3]!, m[4]! * p[0] + m[5]! * p[1] + m[6]! * p[2] + m[7]!, m[8]! * p[0] + m[9]! * p[1] + m[10]! * p[2] + m[11]!,
];

export function inverse(m: Affine): Affine {
  const a: V3 = [m[0]!, m[4]!, m[8]!], b: V3 = [m[1]!, m[5]!, m[9]!], c: V3 = [m[2]!, m[6]!, m[10]!];
  const bc = cross(b, c);
  const k = 1 / dot(a, bc);
  const rows = [bc, cross(c, a), cross(a, b)];
  return rows.flatMap((r) => [r[0] * k, r[1] * k, r[2] * k, -(r[0] * m[3]! + r[1] * m[7]! + r[2] * m[11]!) * k]);
}

/** Columns and origin. */
const frame = (x: V3, y: V3, z: V3, at: V3): Affine => [x[0], y[0], z[0], at[0], x[1], y[1], z[1], at[1], x[2], y[2], z[2], at[2]];

/** Turns about x, then y, then z, in degrees, about a point, and then a shift. */
export function turn(rx: number, ry: number, rz: number, about: V3 = [0, 0, 0], shift: V3 = [0, 0, 0], size = 1): Affine {
  const [a, b, c] = [rx * RAD, ry * RAD, rz * RAD];
  const [ca, sa, cb, sb, cc, sc] = [Math.cos(a), Math.sin(a), Math.cos(b), Math.sin(b), Math.cos(c), Math.sin(c)];
  const m = [cc * cb, cc * sb * sa - sc * ca, cc * sb * ca + sc * sa, 0, sc * cb, sc * sb * sa + cc * ca, sc * sb * ca - cc * sa, 0, -sb, cb * sa, cb * ca, 0].map((n) => n * size);
  const moved = apply(m, about);
  for (let i = 0; i < 3; i++) m[i * 4 + 3] = about[i]! - moved[i]! + shift[i]!;
  return m;
}

/** Takes the bone a0-b0 to a1-b1. It stretches along its own length only. */
function bone(a0: V3, b0: V3, a1: V3, b1: V3): Affine {
  const from = sub(b0, a0), to = sub(b1, a1);
  const u = unit(from), v = unit(to), k = length(to) / length(from) - 1;
  // Shortest turn from u to v, after the stretch along u.
  const w = cross(u, v), c = Math.max(-0.999, dot(u, v)), h = 1 / (1 + c);
  const r = [c + w[0] * w[0] * h, w[0] * w[1] * h - w[2], w[0] * w[2] * h + w[1], 0, w[1] * w[0] * h + w[2], c + w[1] * w[1] * h, w[1] * w[2] * h - w[0], 0, w[2] * w[0] * h - w[1], w[2] * w[1] * h + w[0], c + w[2] * w[2] * h, 0];
  const s = [1 + k * u[0] * u[0], k * u[0] * u[1], k * u[0] * u[2], 0, k * u[1] * u[0], 1 + k * u[1] * u[1], k * u[1] * u[2], 0, k * u[2] * u[0], k * u[2] * u[1], 1 + k * u[2] * u[2], 0];
  const m = [...after(r, s)];
  const moved = apply(m, a0);
  for (let i = 0; i < 3; i++) m[i * 4 + 3] = a1[i]! - moved[i]!;
  return m;
}

/** A mitt at the wrist: z along the fingers, -y out of the palm. */
function hand(wrist: V3, fingers: V3, palm: V3): Affine {
  const z = unit(fingers);
  const y = unit(add([-palm[0], -palm[1], -palm[2]], z, dot(palm, z)), [0, 1, 0]);
  return frame(cross(y, z), y, z, wrist);
}

/** A point on a smooth curve through the given points. t runs from 0 to 1. */
function along(points: readonly V3[], t: number): V3 {
  const last = points.length - 1;
  const at = clamp(t, 0, 1) * last;
  const i = Math.min(last - 1, Math.floor(at));
  const f = at - i;
  const b = points[i]!, c = points[i + 1]!;
  const a = points[i - 1] ?? add(b, sub(b, c)), d = points[i + 2] ?? add(c, sub(c, b));
  const mix = (k: 0 | 1 | 2): number => 0.5 * (2 * b[k] + (c[k] - a[k]) * f + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * f * f + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * f * f * f);
  return [mix(0), mix(1), mix(2)];
}

export interface Joint { name: string; bind: Affine }

/** Where the whole figure is, and how much it is squashed. */
export function rootOf(values: ArrayLike<number>): Affine {
  const p = (name: Param): number => values[INDEX[name]]!, squash = p("squash"), wide = 1 + squash * 0.55;
  return after(turn(p("pitch"), p("turn"), p("yaw"), [0, 0, 0.75], [p("x"), 0, p("y")], p("size")), [wide, 0, 0, 0, 0, wide, 0, 0, 0, 0, 1 - squash, 0]);
}

/** How the chest is bent, which carries the shoulders along. */
export const spineOf = (values: ArrayLike<number>): Affine => turn(values[INDEX.bow]!, values[INDEX.lean]!, values[INDEX.twist]!, [0, 0, 0.3]);

/** The parts of the face that are shape keys: weight for Tip's left, then his right. */
export const KEYS = ["blink", "half", "happy", "wide", "browUp", "worry", "grin", "open", "oh", "sad"] as const;
export type Key = (typeof KEYS)[number];

/** Round shapes that shade what is near them, without real shadows: head, body, both mitts. */
export const SHADERS = 4;

const HEAD: V3 = [0, -0.05, 1.285];
export const TAIL_ROOT: V3 = [0, 0.24, 0.15];
const TAIL_FLAT: V3 = [-0.15, -0.75, 0.75];
const TAIL_SAMPLES = 40;
const SIDES = [["L", 1], ["R", -1]] as const;
const WEB = ["C", "A", "M", "L"] as const;
const WEB_AT = { C: [0.5, 0.5], A: [0, 1], M: [0.5, 1], L: [1, 1] } as const;
interface Skin { shoulder: V3; elbow: V3; wrist: V3; hip: V3; flank: V3; ankle: V3; under: V3; concave: number; billow: V3 }

/** The gliding skin: a soft patch between arm, leg and flank. u runs from arm to leg, v from flank to free edge. */
function patch(s: Skin, u: number, v: number): V3 {
  const arm: V3[] = [s.shoulder, add(lerp(s.shoulder, s.elbow, 0.5), s.under, 0.6), add(s.elbow, s.under), add(s.wrist, s.under, 0.7)];
  const leg: V3[] = [s.hip, add(lerp(s.hip, s.ankle, 0.5), [0, 0.03, 0.02]), add(s.ankle, [0, 0.03, 0.03])];
  const a = arm[3]!, b = leg[2]!;
  const pull = sub(lerp(s.shoulder, s.hip, 0.5), lerp(a, b, 0.5));
  const edge = add(along([a, b], u), pull, s.concave * Math.sin(Math.PI * u));
  const side = along([s.shoulder, s.flank, s.hip], u);
  const [p, q] = [along(arm, v), along(leg, v)];
  const swell = Math.sin(Math.PI * u) * Math.sin(Math.PI * Math.min(1, v * 0.85));
  const at = (k: 0 | 1 | 2): number => (1 - v) * side[k] + v * edge[k] + (1 - u) * p[k] + u * q[k]
    - ((1 - u) * (1 - v) * s.shoulder[k] + (1 - u) * v * a[k] + u * (1 - v) * s.hip[k] + u * v * b[k]) + s.billow[k] * swell;
  return [at(0), at(1), at(2)];
}

function patchFrame(s: Skin, u: number, v: number, at?: V3): Affine {
  const e = 0.12;
  const du = sub(patch(s, Math.min(1, u + e), v), patch(s, Math.max(0, u - e), v)).map((n) => n / (Math.min(1, u + e) - Math.max(0, u - e))) as unknown as V3;
  const dv = sub(patch(s, u, Math.min(1, v + e)), patch(s, u, Math.max(0, v - e))).map((n) => n / (Math.min(1, v + e) - Math.max(0, v - e))) as unknown as V3;
  return frame(du, dv, unit(cross(du, dv), [0, 1, 0]), at ?? patch(s, u, v));
}

/**
 * Turns a pose into skin matrices, shape key weights and the round shapes that shade. Limbs stretch a
 * little instead of locking, so every pose in between two poses is a pose too.
 */
export class Skeleton {
  /** Three rows of four numbers for each joint, in the order of the model's joints. */
  readonly bones: Float32Array;
  readonly keys = new Float32Array(KEYS.length * 2);
  /** Middle and radius. */
  readonly shaders = new Float32Array(SHADERS * 4);
  /** Where the prop is held. */
  readonly prop = new Float32Array(12);
  /** Shadow on the ground: x, y, radius, strength. */
  readonly ground = new Float32Array(4);
  readonly #slot: ReadonlyMap<string, number>;
  readonly #bind = new Map<string, Affine>();
  readonly #unbind = new Map<string, Affine>();
  readonly #webBind = new Map<string, Affine>();
  /** Size of the figure, and of what it holds. Fur grows with the figure. */
  size = 1;
  held = 0;
  #root: Affine = IDENTITY;

  constructor(joints: readonly Joint[]) {
    this.bones = new Float32Array(joints.length * 12);
    this.#slot = new Map(joints.map(({ name }, i) => [name, i]));
    for (const { name, bind } of joints) {
      this.#bind.set(name, bind);
      this.#unbind.set(name, inverse(bind));
    }
    for (const [k, s] of SIDES) {
      const skin: Skin = {
        shoulder: [0.235 * s, 0.03, 0.70], elbow: this.#at(`armF.${k}`), wrist: this.#at(`hand.${k}`), hip: [0.27 * s, 0.02, 0.13], flank: [0.30 * s, 0.02, 0.42],
        ankle: add(this.#at(`foot.${k}`), [0, 0, -0.008]), under: [0, 0.01, -0.03], concave: 0.05, billow: [0, 0.02, 0],
      };
      for (const n of WEB) this.#webBind.set(`${n}${k}`, inverse(patchFrame(skin, WEB_AT[n][0], WEB_AT[n][1], this.#at(`web${n}.${k}`))));
    }
  }

  solve(values: ArrayLike<number>): void {
    const p = (name: Param): number => values[INDEX[name]]!;
    const size = p("size"), wide = 1 + p("squash") * 0.55;
    this.size = size;
    this.held = p("ps");
    this.#root = rootOf(values);
    this.#put("root", IDENTITY);
    this.#put("pelvis", IDENTITY);
    const spine = spineOf(values);
    this.#put("chest", spine);
    this.#head(p);
    this.#tail(p);
    for (const [k, s] of SIDES) this.#limbs(p, k, s, spine);
    this.#face(p);

    this.prop.set(after(this.#root, turn(p("pt"), p("pa"), p("pw"), [0, 0, 0], [p("px"), p("py"), p("pz")], this.held)));
    this.#shade(1, apply(this.#root, [0, 0.02, 0.38]), 0.33 * size);
    // The shadow shrinks and fades as Tip leaves the ground.
    const lift = Math.max(0, apply(this.#root, [0, 0, 0])[2]);
    const near = Math.max(0, 1 - lift / 0.32);
    this.ground.set([p("x") + 0.06, 0.02, 0.62 * size * (0.8 + 0.2 * near) * wide, near * near * Math.max(0, 1 - Math.abs(p("turn")) / 40)]);
  }

  #at(name: string): V3 {
    const m = this.#bind.get(name);
    if (!m) throw new Error(`the model has no joint "${name}"`);
    return [m[3]!, m[7]!, m[11]!];
  }

  /** Stores the matrix that moves the skin of a joint from the bind pose to where it is now. */
  #put(name: string, skin: Affine): void {
    const slot = this.#slot.get(name);
    if (slot === undefined) throw new Error(`the model has no joint "${name}"`);
    this.bones.set(after(this.#root, skin), slot * 12);
  }

  #shade(i: number, at: V3, radius: number): void {
    this.shaders.set([at[0], at[1], at[2], radius], i * 4);
  }

  #head(p: (name: Param) => number): void {
    const gx = clamp(p("gazeX"), -1.3, 1.3), gy = clamp(p("gazeY"), -1.3, 1.3);
    const at: V3 = [p("hx") + gx * 0.02, p("hy"), p("hz")];
    const head = after(turn(p("nod") - gy * 9, p("tilt") + gx * 1.5, p("look") + gx * 17, [0, 0, 0], at), [1, 0, 0, -HEAD[0], 0, 1, 0, -HEAD[1], 0, 0, 1, -HEAD[2]]);
    this.#put("head", head);
    const jaw = this.#at("jaw");
    this.#put("jaw", after(head, turn(clamp(p("open"), 0, 1.2) * 5 + clamp(p("oh"), 0, 1) * 3, 0, 0, jaw)));
    this.#put("tuft", after(head, turn(p("perk") * -9 + gy * 3, gx * -4 + p("tilt") * -0.25, 0, this.#at("tuft"))));
    const perk = p("perk");
    for (const [k, s] of SIDES) {
      const ear = p(`ear${k}`), root = this.#at(`ear.${k}`);
      const grow = 1 + perk * 0.14;
      const lean = turn(ear * 0.25, s * ear, s * perk * -10, root, [s * Math.max(0, ear) * 0.0005, 0, -Math.max(0, ear) * 0.0012]);
      this.#put(`ear.${k}`, after(head, after(lean, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, grow, root[2] * (1 - grow)])));
      // Eye parts live in the eye's own unit sphere: the bind matrix takes them to the head.
      const eye = after(head, this.#bind.get(`lid.${k}`)!);
      this.#put(`lid.${k}`, eye);
      this.#put(`eye.${k}`, after(eye, turn(gy * -11, 0, gx * 13)));
    }
    this.#shade(0, apply(this.#root, add(at, [0, 0.02, 0.05])), 0.53 * p("size"));
  }

  #tail(p: (name: Param) => number): void {
    const points: V3[] = [TAIL_ROOT, [p("t1x"), p("t1y"), p("t1z")], [p("t2x"), p("t2y"), p("t2z")], [p("t3x"), p("t3y"), p("t3z")], [p("t4x"), p("t4y"), p("t4z")]];
    const curve = Array.from({ length: TAIL_SAMPLES + 1 }, (_, i) => along(points, i / TAIL_SAMPLES));
    const run = [0];
    for (let i = 1; i <= TAIL_SAMPLES; i++) run.push(run[i - 1]! + length(sub(curve[i]!, curve[i - 1]!)));
    const whole = run[TAIL_SAMPLES]!;
    const last = [...this.#slot.keys()].filter((name) => name.startsWith("tail.")).length - 1;
    const first = this.#bind.get("tail.0")!;
    const stretch = whole / length(sub(this.#at(`tail.${last}`), this.#at("tail.0")));
    // The bind pose holds the tail straight. This frame has z along it and -y out of its flat side.
    const straight = unit(sub(this.#at("tail.1"), [first[3]!, first[7]!, first[11]!]));
    const side: V3 = [1, 0, 0];
    const flat: V3 = [p("tnx"), p("tny"), p("tnz")];
    const pointAt = (s: number): V3 => {
      const goal = clamp(s, 0, 1) * whole;
      let i = 1;
      while (i < TAIL_SAMPLES && run[i]! < goal) i++;
      return lerp(curve[i - 1]!, curve[i]!, clamp((goal - run[i - 1]!) / Math.max(1e-6, run[i]! - run[i - 1]!), 0, 1));
    };
    const free = p("tfree"), roll = p("troll") * RAD;
    let own = side, turned = 0;
    for (let i = 0; i <= last; i++) {
      const s = i / last;
      const z = unit(sub(pointAt(s + 0.06), pointAt(s - 0.06)));
      const facing = unit(lerp(TAIL_FLAT, flat, smooth(0, 0.45, s)));
      // A free tail goes on from his back without a turn of its own, however it bends, and then rolls.
      own = unit(add(own, z, -dot(own, z)), side);
      let x = unit(cross(z, facing), side);
      if (free) {
        const by = Math.atan2(dot(cross(own, x), z), dot(own, x));
        turned = by + 2 * Math.PI * Math.round((turned - by) / 2 / Math.PI);
        const now = turned * (1 - free) + roll * smooth(0, 0.6, s) * free;
        x = add(lerp([0, 0, 0], own, Math.cos(now)), cross(z, own), Math.sin(now));
      }
      const wide = 1 + (p("tw") - 1) * smooth(0.1, 0.5, s);
      // Air gets into the fur of a free tail, and from its side it is as full as from its flat.
      const y = lerp([0, 0, 0], cross(z, x), 1 + 0.45 * free * smooth(0.1, 0.5, s));
      const now = frame([x[0] * wide, x[1] * wide, x[2] * wide], y, [z[0] * stretch, z[1] * stretch, z[2] * stretch], pointAt(s));
      this.#put(`tail.${i}`, after(now, inverse(frame(side, cross(straight, side), straight, this.#at(`tail.${i}`)))));
    }
  }

  #limbs(p: (name: Param) => number, k: "L" | "R", s: 1 | -1, spine: Affine): void {
    const elbow: V3 = [p(`ex${k}`), p(`ey${k}`), p(`ez${k}`)], wrist: V3 = [p(`wx${k}`), p(`wy${k}`), p(`wz${k}`)];
    const fingers: V3 = [p(`fx${k}`), p(`fy${k}`), p(`fz${k}`)], palm: V3 = [p(`nx${k}`), p(`ny${k}`), p(`nz${k}`)];
    const [sh, el, wr] = [this.#at(`armU.${k}`), this.#at(`armF.${k}`), this.#at(`hand.${k}`)];
    const shoulder = apply(spine, sh);
    this.#put(`armU.${k}`, bone(sh, el, shoulder, elbow));
    this.#put(`armF.${k}`, bone(el, wr, elbow, wrist));
    const grip = after(hand(wrist, fingers, palm), this.#unbind.get(`hand.${k}`)!);
    this.#put(`hand.${k}`, grip);
    // The cuff sits between forearm and mitt, so a bent wrist stays covered.
    const forearm = unit(sub(wrist, elbow));
    this.#put(`cuff.${k}`, after(hand(wrist, add([forearm[0] * 0.8, forearm[1] * 0.8, forearm[2] * 0.8], unit(fingers)), palm), this.#unbind.get(`cuff.${k}`)!));
    const swing = (name: string, m: Affine): Affine => after(this.#bind.get(name)!, after(m, this.#unbind.get(name)!));
    const curl = turn(p(`curl${k}`) * 0.5, 0, 0);
    const knuckles = after(grip, swing(`fingers1.${k}`, curl));
    this.#put(`fingers1.${k}`, knuckles);
    this.#put(`fingers2.${k}`, after(knuckles, swing(`fingers2.${k}`, curl)));
    this.#put(`thumb.${k}`, after(grip, swing(`thumb.${k}`, turn(0, s * p(`thumb${k}`), 0))));
    const middle = apply(hand(wrist, fingers, palm), [0, 0, 0.28]);
    this.#shade(s > 0 ? 2 : 3, apply(this.#root, middle), 0.19 * p("size"));

    const ankle: V3 = [p(`kx${k}`), p(`ky${k}`), p(`kz${k}`)];
    const hip = this.#at(`leg.${k}`), foot = this.#at(`foot.${k}`);
    this.#put(`leg.${k}`, bone(hip, add(foot, [0, 0, -0.008]), hip, ankle));
    this.#put(`foot.${k}`, after(turn(p(`rx${k}`), p(`ry${k}`), p(`rz${k}`), [0, 0, 0], add(ankle, [0, 0, 0.008])), this.#unbind.get(`foot.${k}`)!));

    // With wrist and ankle close together the skin folds away along the flank.
    const armpit = apply(spine, [0.235 * s, 0.03, 0.70]), folds = 1 - smooth(0.50, 0.74, length(sub(wrist, armpit)));
    // In the bounds of a climb, when his tail swings free, it also does so over a folded arm, whose elbow would pull it into a point.
    const open = smooth(0.50, 0.86, length(sub(wrist, ankle))) * (1 - folds * p("tfree")), root: V3 = [0.27 * s, 0.02, 0.13], flank: V3 = [0.30 * s, 0.02, 0.42];
    const skin: Skin = {
      shoulder: armpit, elbow: lerp(lerp(armpit, elbow, 0.6), elbow, open), wrist: lerp(add(lerp(armpit, elbow, 0.92), [0, 0.02, -0.05]), wrist, open), hip: root, flank,
      ankle: lerp(lerp(root, ankle, 0.25), ankle, open), under: [0, 0.01, -0.03], concave: 0.42 - (0.34 + 0.06 * p("sail")) * open, billow: [0, (0.05 + 0.20 * p("sail")) * open, 0],
    };
    for (const n of WEB) this.#put(`web${n}.${k}`, after(patchFrame(skin, WEB_AT[n][0], WEB_AT[n][1]), this.#webBind.get(`${n}${k}`)!));
  }

  #face(p: (name: Param) => number): void {
    const set = (key: Key, left: number, right = left): void => { this.keys.set([left, right], KEYS.indexOf(key) * 2); };
    const top = clamp(p("lidTop"), 0, 1), low = clamp(p("lidLow"), 0, 1);
    const [shutL, shutR] = [Math.max(top, clamp(p("wink"), 0, 1)), top];
    // The lid passes half way first: a straight blend would cut through the eye. Smiling eyes win over shut ones.
    const half = (n: number): number => (n < 0.4 ? n / 0.4 : (1 - n) / 0.6) * (1 - low);
    const shut = (n: number): number => Math.max(0, (n - 0.4) / 0.6) * (1 - low);
    set("half", half(shutL), half(shutR));
    set("blink", shut(shutL), shut(shutR));
    set("happy", low);
    set("wide", clamp(p("eye"), 0, 1.2) * (1 - Math.max(shutL, low)), clamp(p("eye"), 0, 1.2) * (1 - Math.max(shutR, low)));
    set("browUp", p("browL") / 1.5, p("browR") / 1.5);
    set("worry", p("worryL"), p("worryR"));
    const open = clamp(p("open"), 0, 1.15), oh = clamp(p("oh"), 0, 1);
    set("open", open);
    set("oh", oh);
    set("sad", clamp(p("sad"), 0, 1));
    set("grin", clamp(p("grin"), 0, 1) * (1 - Math.min(1, open)));
  }
}
