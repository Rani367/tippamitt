import {
  add, axesOf, type Bark, between, type Body, bodyOn, clamp, type Cling, clingAt, deepIn, doorOf, dot, facing, grainAt, gripNear, heightAfter, type Hold, LAST, lineAt, LOOKOUTS, mix, placeOf, RAD, RIM, SEATS, SMOOTH, smooth, sub, trunkAt, UP, unit, type V3, WAIST, wayTo,
} from "../shared/forest/index.ts";
import { bend, besideHead, blendTouch, elbowOf, isHand, jointOf, type Limb, LIMBS, seenFrom, sideOf, strain, type Touch, touchOf, type Trunk, trunkOf, within } from "../shared/tip/limbs.ts";
import { arm, both, type Hand, INDEX, type Param, type Partly, tail } from "../shared/tip/pose.ts";
import { type Affine, apply, inverse, turn } from "../shared/tip/skeleton.ts";
import { Springs } from "../shared/tip/spring.ts";
import { liesOff, Tail, type Wood } from "../shared/tip/tail.ts";

/*
 * Tip on his way up or down the tree, as a flying squirrel does it: he gathers himself and throws both mitts forward, they
 * catch the bark, and his feet follow and push. Every mitt and foot that holds on stays where it is in the world until it
 * lets go, and his arms and legs are bent to reach it from wherever his body is. The steps come from the way that is
 * left: a long way has longer bounds, and never limbs that swim.
 */

/** He climbs in steps of so many seconds, however fast the pictures come and however unevenly. */
export const STEP = 1 / 120;

/** What can be heard of it. */
export type Step = "reach" | "leaf" | "landed";

/** Something that happens at a moment of a move, in seconds from its start. A limb that is pulled too far does it earlier. */
interface Cue { at: number; run: () => void; limb?: Limb }
interface Move {
  long: number;
  body: (t: number) => Body;
  /** On the bark: where. */
  cling?: (t: number) => Cling;
  cues: Cue[];
  then: () => Move | null;
  /** From the bark to the seat of this place. */
  hops?: number;
}
type Grip =
  /** The pose has the limb, and keeps out of the bark. */
  | { is: "free" }
  /** It takes hold where it is. */
  | { is: "placed" }
  | { is: "held"; on: Touch }
  /** Thrown from where it was on his body to a place in the world. `rest` is that place as he will have it before him once he is there. */
  | { is: "thrown"; from: Touch; elbow: V3; to: Touch; rest: Touch; since: number; long: number; told: Step | null };

/** How long a bound is, in units, on the way to the next stop, and how much longer it can become on the longest way. And how many seconds it takes: so much, and so much more for every unit. */
const STRIDE = { near: 1.15, more: 2.1, stop: 6.67 }, PACE = { least: 0.215, more: 0.02 };
/** No two bounds are the same: length, and degrees beside the line. The numbers go round. */
const UNEVEN = [1, 0.86, 1.13, 0.94, 1.08, 0.88, 1.17, 0.96] as const, WEAVE = [3, -5, 4, -2, 6, -4, 1] as const;
/** On the way up he looks at the person once, and on the way down if it is longer than this. On one that is much longer he waves. */
const LOOKS_BACK = 9, WAVES = 18;
/** How much longer a bound takes in which he turns round from head down to head up, or the other way. */
const TURN = 0.15;
/** How long he looks, in seconds. */
const LOOK = { short: 0.22, long: 0.28, waves: 0.62 };
/** Where he takes hold, seen from the middle of his body: to the side, and up. */
const MITT = [0.84, 0.56] as const, PAW = [0.32, -0.20] as const;
/** An arm is never more folded than this: from shoulder to wrist, as a share of its length. */
const FOLDED = 0.52;
/** Seats with leaves so near that his mitt brushes them when he throws it forward to set off. */
const LEAFY: readonly number[] = [2, 3];
/** Shorter ways down he goes backwards. */
const BACKWARDS = 2.2;

const CLIMBING: Partly = { bow: -5, lean: 0, twist: 0, hx: 0, hy: 0.09, hz: 1.27, nod: -24, tilt: 0, gazeX: 0, gazeY: 0.5, grin: 0.4, open: 0, browL: 0.6, browR: 0.6, eye: 0.15, lidLow: 0, curlL: 12, curlR: 12, thumbL: 16, thumbR: 16 };
const LOOKING_BACK: Partly = { nod: -4, gazeY: 0, grin: 0.8, browL: 1.1, browR: 1.1, lidLow: 0.15, perk: 0.3 };
/** Arms and skin spread, for the hop onto a bough. */
const SPREAD: Partly = { ...CLIMBING, ...both(arm("L", [0.56, -0.08, 0.84], [0.94, -0.16, 0.98], [0.66, -0.20, 0.72], [0, -1, -0.25], -4, 18)), hy: -0.10, nod: 4, gazeY: -0.5, open: 0.7, browL: 1, browR: 1, eye: 0.5 };
/** Mitts at his chest while he turns round in the air, so that they clear the trunk. */
const TUCKED: Partly = { ...CLIMBING, ...both(arm("L", [0.50, -0.14, 0.50], [0.27, -0.40, 0.62], [-0.20, -0.34, 0.92], [-0.90, 0.40, 0.1], 10, 6)), squash: -0.06, hy: 0, nod: -6, gazeY: 0, browL: 0.9, browR: 0.9, eye: 0.4 };
/** Mitts off his chest, before he winds up. */
const LIFTED: Partly = both(arm("L", [0.60, -0.10, 0.52], [0.62, -0.38, 0.56], [0.20, -0.40, 0.88], [-0.75, 0.10, -0.6], 10, 10));
/** Arms back, before a leap. */
const WOUND: Partly = both(arm("L", [0.60, 0.02, 0.62], [0.78, 0.02, 0.44], [0.55, -0.30, -0.60], [-0.35, -0.5, -0.7], 14, 10));
/** The tail of a Tip who holds on: it hangs down in a bow, with its tip curled up and to one side. In a bound it lifts off the bark and streams behind him. On his way to or from his feet it sweeps out to the side, and there it is up. */
const HANGS: readonly V3[] = [[-0.06, 0.42, -0.18], [-0.12, 0.60, -0.58], [0.08, 0.80, -0.97], [0.44, 1.02, -1.10]], LIFTS: readonly V3[] = [[0, 0.52, -0.12], [0, 0.82, -0.44], [0, 0.98, -0.88], [0, 0.94, -1.34]];
const FLAT: V3 = [-0.2, -1, 0.15];
/** From the first moment on it swings free, rolled as it lies when he sits. */
const FREE: Partly = { tfree: 1, troll: 45 };
const SWEPT: Partly = { ...FREE, ...tail([0.28, 0.42, -0.05], [0.64, 0.48, -0.12], [1.00, 0.47, -0.02], [1.33, 0.46, 0.20], FLAT) };
const RAISED: Partly = { ...FREE, ...tail([0.32, 0.56, 0.06], [0.64, 0.62, 0.44], [0.76, 0.54, 0.94], [1.00, 0.74, 1.34], FLAT) };
/** From here on he is on the right flank, in degrees from the side that faces us. */
const FLANK = 25;
/** How far his tail swings to the side and shows its edge, bound by bound. It never swings right across from one to the next. */
const SWINGS = [0.5, 0.9, 0.2, -0.5, -0.9, -0.3, 0.3, 0.7, 0, -0.7, -0.2] as const;

/** How his chest is bent while he holds on: upright, and down at the end of a bound. While he looks at the person, it is turned to the left or to the right. */
const [UPRIGHT, BENT, LEFT, RIGHT] = [[0, 0], [9, 0], [-5, 21], [-5, -21]].map(([bow, twist]) => turn(bow!, 0, twist!, [0, 0, 0.3])) as [Affine, Affine, Affine, Affine];
const IDLE = Object.freeze({ is: "free" }) as Grip;
const nearest = (angle: number, to: number): number => angle + 360 * Math.round((to - angle) / 360);

/** Bends the limbs of a pose to what they hold on to. */
export function plant(pose: Float64Array, place: Affine, holds: readonly (Touch | null)[]): void {
  const trunk = trunkOf(pose, place);
  for (const limb of LIMBS) if (holds[limb]) bend(pose, limb, trunk, seenFrom(trunk.home, holds[limb]));
}

export class Climber {
  /** What he can hold on to, and who looks at him. */
  bark: Bark = SMOOTH;
  eye: V3 = [0, -20, 0];
  /** His pose on the seat of a place. */
  readonly #sits: (place: number) => ArrayLike<number>;
  #goal: number;
  /** The seat he is on, or came from. */
  #seat: number;
  /** Where he is on the bark, or null on a seat, and how fast he goes on up from there. */
  #cling: Cling | null = null;
  #flow = 0;
  #body: Body;
  #speed: V3 = [0, 0, 0];
  #move: Move | null = null;
  #age = 0;
  #clock = 0;
  #count = 0;
  /** The height he is on his way to, and whether he has landed, or not yet left. */
  #next: number;
  #pace = 0;
  #sitting = true;
  #limbs: Grip[] = LIMBS.map(() => IDLE);
  /** Where his limbs and elbows were in the last picture, on himself. */
  #touches: Touch[] = [];
  #elbows: V3[] = [];
  /** What is left of his speed after a landing carries him on a little. */
  readonly #sway = new Springs([0, 0, 0]);
  #mood: Partly = {};
  /** The whole way of this climb, and whether he looks at the person, or has done so on it. */
  #whole = 0;
  #looks = false;
  #looked = false;
  #steps: Step[] = [];
  #tail: Tail | null = null;
  #sole = WAIST;
  /** The pose that he strove for last. */
  #aim: Partly = {};

  constructor(place: number, sits: (place: number) => ArrayLike<number>) {
    this.#goal = this.#seat = place;
    this.#sits = sits;
    this.#body = SEATS[place]!;
    this.#next = this.#body.at[2];
    for (const i of [0, 1, 2]) this.#sway.tune(i, 340, 21);
  }

  get goal(): number { return this.#goal; }
  get body(): Body { return this.#body; }
  /** The height that he is on his way to right now, and how fast he climbs, in units a second. */
  get next(): number { return this.#next; }
  get pace(): number { return this.#pace; }
  /** He sits where he wanted to go, or has just touched it. */
  get there(): boolean { return this.#sitting && this.#seat === this.#goal; }
  /** How far the lower one of his soles is below his middle. */
  get sole(): number { return this.#sole; }
  /** Where the parts of his tail are while it swings. */
  get tail(): readonly V3[] { return this.#tail?.at ?? []; }
  /** 1 on his way up and -1 on his way down. */
  get way(): number { return Math.sign(SEATS[this.#goal]!.at[2] - this.#body.at[2]) || 1; }
  /** Which mitts and feet hold on, and where. */
  get holds(): (Touch | null)[] { return this.#limbs.map((grip) => (grip.is === "held" ? grip.on : null)); }

  to(goal: number): void {
    if (goal === this.#goal) return;
    const { way } = this, move = this.#move, age = this.#age;
    this.#goal = goal;
    this.#looks = false;
    this.#whole = Math.abs(SEATS[goal]!.at[2] - this.#body.at[2]);
    if (this.#sitting) {
      this.#looked = false;
      // The same way looks the same every time, and every way different.
      if (!move) this.#count = goal * 3 + this.#seat;
      return this.#begin(goal === this.#seat ? this.#sit(0.24, false) : this.#ready(move ? 0.18 : 0.37));
    }
    if (move?.hops !== undefined) {
      // From the first half of a hop to a seat he goes back to the bark. Later he lands and is off again.
      if (goal === move.hops || age > move.long * 0.5) return;
      this.#seat = move.hops;
      this.#carry(move.body, age);
      return this.#begin(this.#leap(this.#door));
    }
    // On the bark he turns round at once, in the middle of a bound. In the first leap he first has to get hold of something.
    if (!move?.cling || this.way === way) return;
    const e = 0.004, now = move.cling(age), soon = move.cling(age + e);
    this.#cling = now;
    this.#flow = (soon.z - now.z) / e;
    this.#carry(move.body, age);
    this.#begin(this.#onwards());
  }

  /** Everything is where it was going. */
  settle(): void {
    this.#seat = this.#goal;
    this.#cling = this.#move = null;
    this.#body = SEATS[this.#goal]!;
    this.#next = this.#body.at[2];
    this.#speed = [0, 0, 0];
    this.#sitting = true;
    this.#limbs = LIMBS.map(() => IDLE);
    this.#sway.settle();
    this.#steps = [];
    this.#tail = null;
    this.#sole = WAIST;
  }

  /** Goes on by one step. Returns false once he sits still. */
  step(): boolean {
    const swings = this.#sway.step(STEP);
    if (!this.#move && !swings) {
      if (this.#tail) this.settle();
      return false;
    }
    this.#clock += STEP;
    this.#age += STEP;
    while (this.#move && this.#age >= this.#move.long) {
      const { long, then, body } = this.#move, left = this.#age - long;
      this.#run(long);
      this.#carry(body, long);
      this.#age = left;
      this.#begin(then(), left);
    }
    this.#run(this.#age);
    const { at, turn } = this.#move?.body(this.#age) ?? SEATS[this.#seat]!, before = this.#body.at, [x, y, z] = this.#sway.value;
    this.#body = { at: add(at, [x!, y!, z!]), turn };
    this.#speed = sub(this.#body.at, before).map((n) => n / STEP) as unknown as V3;
    return true;
  }

  /** What has happened since the last time. */
  steps(): Step[] {
    const all = this.#steps;
    this.#steps = [];
    return all;
  }

  /** The pose he strives for: everything that does not hold on. */
  aim(): Partly { return (this.#aim = this.#strives()); }

  #strives(): Partly {
    if (this.#sitting && this.#cling === null && this.#move === null) return {};
    const [x, y, z] = axesOf(this.#body.turn), seen = (v: V3): V3 => [dot(v, x), dot(v, y), dot(v, z)], v = seen(this.#speed), fast = Math.hypot(...v), mood = this.#mood;
    if (this.#sitting) return mood;
    // Everything on his head bends back.
    const lift = smooth(1, 6, fast), ears = 4 + Math.min(26, fast * 4), swing = SWINGS[this.#count % SWINGS.length]!, { at } = this.#body;
    // On the right flank of the trunk its tip points to the trunk, because there the picture ends. Near the ground he holds it up.
    const flank = lineAt(at[2]).angle + 90 > FLANK, tip = flank ? Math.sign(z[2]) : Math.sign(swing) || 1, up = 1 - smooth(1.6, 3.8, at[2]);
    const trail = HANGS.map((hangs, i): V3 => {
      const lifts = LIFTS[i]!, down = mix(hangs[2], lifts[2], lift);
      return [mix(hangs[0], lifts[0], lift) * tip + Math.abs(swing) * tip * 0.03 * (i + 1) ** 1.4, mix(hangs[1], lifts[1], lift) + up * 0.1 * i, down * (1 - 0.6 * up)];
    }) as [V3, V3, V3, V3];
    // It is seen from its flat side and from its edge in turn, wherever on the trunk he is.
    const eye = seen(sub(this.eye, this.#body.at)), pose: Partly = { ...tail(...trail, FLAT), tfree: 1, troll: swing * 50 + 0.7 * clamp(Math.atan2(eye[0], eye[1]) / RAD, -70, 70), ...mood, earL: ears, earR: ears, lean: clamp(v[0] * 2, -10, 10) };
    if (this.#looks) {
      const to = seen(unit(sub(this.eye, this.#body.at))), round = clamp(Math.atan2(to[0], -to[1]) / RAD, -105, 105);
      return { ...pose, ...LOOKING_BACK, look: round, twist: round * 0.2, tilt: Math.sign(round) * 7, gazeX: Math.sign(round) * 0.7 };
    }
    // His eyes are on the next hold, a little to the side of him, and on his way to a seat on the person.
    const side = this.#cling && this.#move?.hops === undefined ? clamp(seen(sub(bodyOn(clingAt(this.bark, this.#body.at[2] + this.way * 1.8, false)).at, this.#body.at))[0], -1, 1) : 0;
    return { look: side * 70, ...pose, tilt: side * 9 };
  }

  /** Bends the arms and legs of a pose to what they hold on to, or are on their way to. */
  hold(pose: Float64Array): void {
    const place = placeOf(this.#body), trunk = trunkOf(pose, place);
    for (const limb of LIMBS) {
      let grip = this.#limbs[limb]!;
      if (grip.is === "placed") grip = this.#limbs[limb] = { is: "held", on: seenFrom(trunk.out, touchOf(pose, limb)) };
      if (grip.is === "held" && strain(limb, trunk, seenFrom(trunk.home, grip.on)) > 1) {
        // Pulled too far. It lets go now, for where it would have gone next, and on the bark at least for a better place.
        const move = this.#move, cue = move?.cues.find((c) => c.limb === limb);
        if (cue) { move!.cues.splice(move!.cues.indexOf(cue), 1); cue.run(); }
        else if (move?.cling) {
          const there = this.#cling!, body = bodyOn(there), home = inverse(placeOf(body) as Affine);
          this.#reach(limb, this.#place(limb, there, body, home, 0), home, 0.09, null);
        } else this.#limbs[limb] = IDLE;
        grip = this.#limbs[limb]!;
      }
      if (grip.is === "thrown") grip = this.#throw(limb, grip, pose, trunk);
      if (grip.is === "held") bend(pose, limb, trunk, seenFrom(trunk.home, grip.on));
      if (grip.is === "free" && isHand(limb) && !this.#sitting) {
        const own = touchOf(pose, limb), clear = this.#clear(limb, besideHead(pose, limb, this.#clear(limb, within(limb, trunk, own, FOLDED), trunk, 0.14)), trunk);
        // His elbow gives way half as far, and only leans towards where it would be if he held on.
        bend(pose, limb, trunk, clear, 1, add(elbowOf(pose, limb), sub(clear.at, own.at), 0.5), 0.6);
      }
      this.#touches[limb] = touchOf(pose, limb);
      if (isHand(limb)) this.#elbows[limb] = elbowOf(pose, limb);
    }
    this.#sole = this.#body.at[2] - Math.min(...LIMBS.map((limb) => (isHand(limb) ? Infinity : apply(trunk.out, this.#touches[limb]!.at)[2])));
    this.#tail ??= new Tail(pose, trunk.out);
    // On a seat it lies as it always does there.
    const hops = this.#move?.hops, seat = hops ?? this.#seat, sits = this.#sits(seat), like = Float64Array.from(sits);
    for (const name in this.#aim) like[INDEX[name as Param]] = this.#aim[name as Param]!;
    const carries = this.#sitting || hops !== undefined || (seat === LAST && !this.#move?.cling);
    const wood: Wood = (at) => deepIn(this.bark, at);
    this.#tail.step(STEP, pose, trunk, like, wood, carries ? liesOff(wood, sits, placeOf(SEATS[seat]!)) : null);
  }

  // ---------------------------------------------------------------------------------------------

  /** One picture of a limb in the air. It is held as soon as it has arrived and is within reach. */
  #throw(limb: Limb, grip: Grip & { is: "thrown" }, pose: Float64Array, trunk: Trunk): Grip {
    const e = clamp((this.#clock - grip.since) / grip.long, 0, 1), goal = seenFrom(trunk.home, grip.to);
    if (e === 1 && strain(limb, trunk, goal) <= 1) {
      if (grip.told && !this.#steps.includes(grip.told)) this.#steps.push(grip.told);
      return this.#limbs[limb] = { is: "held", on: grip.to };
    }
    const hand = isHand(limb), over = Math.sin(Math.PI * e), now = blendTouch(blendTouch(grip.from, grip.rest, smooth(0, 1, e)), within(limb, trunk, goal), smooth(hand ? 0.1 : 0.5, 1, e));
    const through = { ...now, at: add(now.at, hand ? [sideOf(limb) * 0.22, 0.12, 0] : [sideOf(limb) * 0.08, 0.12, 0], over) };
    const clear = this.#clear(limb, hand ? within(limb, trunk, through, FOLDED * smooth(0, 0.2, e)) : through, trunk);
    bend(pose, limb, trunk, hand ? this.#clear(limb, besideHead(pose, limb, clear), trunk) : clear, 1, grip.elbow, hand ? 1 - smooth(0, 0.5, e) : 0);
    return grip;
  }

  /** The same touch, moved out if his palm or his wrist would be in the bark, or nearer to it than `room`. */
  #clear(limb: Limb, touch: Touch, { out, home }: Trunk, room = 0): Touch {
    let push: V3 = [0, 0, 0], most = 0;
    for (const point of [touch.at, jointOf(limb, touch)]) {
      const world = apply(out, point), wood = deepIn(this.bark, world), deep = wood.deep + room;
      if (deep > most) { most = deep; push = sub(apply(home, add(world, wood.out, deep)), point); }
    }
    return { ...touch, at: add(touch.at, push) };
  }

  #begin(move: Move | null, left = 0): void {
    this.#move = move;
    this.#age = left;
    if (move) this.#carry(move.body, 0, -1);
  }

  /** Runs every cue up to a moment of the move. */
  #run(until: number): void {
    const cues = this.#move?.cues;
    while (cues?.length && cues[0]!.at <= until) cues.shift()!.run();
  }

  /** Half of the speed that one move ends with and the next one does not take up goes into a swing. On a seat his knees take it. */
  #carry(body: (t: number) => Body, t: number, way = 1): void {
    if (this.#sitting) return;
    const e = 0.004, [a, b] = way > 0 ? [body(t - e), body(t)] : [body(0), body(e)], v = sub(b.at, a.at).map((n) => n / e) as unknown as V3;
    const { velocity } = this.#sway;
    for (const i of [0, 1, 2]) velocity[i]! += v[i]! * 0.5 * way;
  }

  /** Sets a limb free, or sends it to a place in the world. `rest`: where that will be on himself. */
  #send(limb: Limb, to: Touch, rest: Touch, long: number, told: Step | null): void {
    this.#limbs[limb] = { is: "thrown", from: this.#touches[limb]!, elbow: this.#elbows[limb] ?? [0, 0, 0], to, rest, since: this.#clock, long, told };
  }

  /** Where a limb takes hold when his body lies there, or null if there is nothing within reach. `low`: the mitt on the side where he shows his face, which takes hold lower, or it would cover his eye. */
  #place(limb: Limb, there: Cling, body: Body, home: Affine, more: number, low: Limb | null = null): Touch | null {
    const s = sideOf(limb), hand = isHand(limb), [x, , z] = axesOf(body.turn), [wide, high] = hand ? MITT : PAW, off = add(add([0, 0, 0], x, s * wide), z, high + (limb === low ? -0.3 : more)), spines = low === null ? [UPRIGHT, BENT] : [UPRIGHT, BENT, low === 0 ? LEFT : RIGHT];
    // Fingers point where he goes. Toes always point up, as those of a squirrel do that comes down head first.
    const along = add([0, 0, 0], hand || z[2] > 0 ? z : [-z[0], -z[1], -z[2]]), ahead = add(along, x, s * (hand ? 0.22 : 0.6));
    const touch = ({ at, out }: Hold): Touch => ({ at, along: unit(add(ahead, out, -dot(ahead, out))), back: out }), { side } = grainAt(there.angle, there.z);
    const reach = (hold: Hold): boolean => {
      const { x, y, radius } = trunkAt(hold.at[2]);
      if (Math.hypot(hold.at[0] - x, hold.at[1] - y) - radius > RIM) return false;
      const own = seenFrom(home, touch(hold));
      return spines.every((spine) => { const n = strain(limb, { out: home, home, spine }, own); return n < 0.9 && (!isHand(limb) || n > FOLDED); });
    };
    // Where the bark falls away he holds on nearer to himself.
    for (const near of [1, 0.7, 0.4]) {
      const hold = gripNear(this.bark, there.angle + dot(off, side) * near / this.bark(there.angle, there.z) / RAD, there.z + off[2] * near, reach);
      if (hold) return touch(hold);
    }
    return null;
  }

  /** Throws a limb at the place where it takes hold when his body is `home`, or lets it hang. */
  #reach(limb: Limb, to: Touch | null, home: Affine, long: number, told: Step | null): void {
    if (to) this.#send(limb, to, seenFrom(home, to), long, told);
    else this.#limbs[limb] = IDLE;
  }

  /** All four limbs take new hold where he will be: when each lets go and when it holds on again, as shares of the move, the leading one first. */
  #regrip(there: Cling, long: number, hands: readonly [number, number, number, number], feet: readonly [number, number, number, number], looks = false): Cue[] {
    const body = bodyOn(there), home = inverse(placeOf(body) as Affine), first = this.#count % 2 as 0 | 1;
    const low = looks ? this.#faces(body) : null;
    return [[first, hands[0], hands[1], 0.12], [1 - first, hands[2], hands[3], -0.06], [3 - first, feet[0], feet[1], 0.05], [2 + first, feet[2], feet[3], -0.05]].map(([n, off, on, more]) => {
      const limb = n as Limb, to = this.#place(limb, there, body, home, more!, low);
      return { at: off! * long, limb, run: () => this.#reach(limb, to, home, on! * long - this.#age, isHand(limb) ? "reach" : null) };
    }).sort((a, b) => a.at - b.at);
  }

  /** The mitt on the side where the person is. */
  #faces({ at, turn }: Body): 0 | 1 { return dot(sub(this.eye, at), axesOf(turn)[0]) > 0 ? 0 : 1; }

  #feel(at: number, mood: Partly): Cue { return { at, run: () => { this.#mood = mood; } }; }

  /** Where he comes onto the bark from his seat. */
  get #door(): Cling {
    const down = this.way < 0;
    return clingAt(this.bark, doorOf(this.#seat, down ? "below" : "above", down), down);
  }

  /** On his seat: he looks where he will go, turns to the trunk, and only then crouches. */
  #ready(long: number): Move {
    const { at, turn } = this.#body, seat = SEATS[this.#seat]!, down = this.way < 0, door = this.#door, to = bodyOn(door), there = sub(to.at, seat.at), half = between(seat.turn, facing(unit([there[0], there[1], 0]), UP), 0.42);
    this.#sitting = true;
    this.#next = seat.at[2] + this.way * 0.5;
    this.#pace = 0;
    const sees: Partly = { ...CLIMBING, ...FREE, hy: -0.03, nod: down ? 16 : -24, gazeY: down ? -1 : 1, look: 14, perk: 0.4 }, low: Partly = { ...sees, ...WOUND, bow: down ? 14 : 8, hz: 1.24 };
    const tall: Partly = { ...sees, squash: -0.07, hz: down ? 1.26 : 1.31, browL: 1.1, browR: 1.1, eye: 0.4 };
    this.#mood = tall;
    for (const foot of [2, 3]) if (this.#limbs[foot]!.is === "free") this.#limbs[foot] = { is: "placed" };
    return {
      long, body: (t) => ({ at: add(seat.at, sub(at, seat.at), 1 - smooth(0, long, t)), turn: between(turn, half, smooth(long * 0.15, long, t)) }),
      cues: [this.#feel(0.05, { ...tall, ...LIFTED }), this.#feel(long * 0.42, { ...low, squash: 0.06 }), this.#feel(long * 0.6, { ...low, squash: 0.14 })], then: () => this.#leap(door),
    };
  }

  /** From the seat onto the bark: both mitts first. */
  #leap(there: Cling): Move {
    const from = this.#body, to = bodyOn(there), way = sub(to.at, from.at), down = way[2] < 0, rim = this.#seat === LAST, brushes = this.#sitting && LEAFY.includes(this.#seat), long = 0.21 + 0.055 * Math.hypot(...way) + (rim ? 0.08 : 0);
    this.#sitting = false;
    this.#cling = there;
    this.#flow = 0;
    this.#next = there.z;
    this.#pace = this.#stride / (PACE.least + PACE.more * this.#stride);
    const cues = this.#regrip(there, long, [0, 0.70, 0.02, 0.82], [0.12, 0.96, 0.18, 1.04]);
    const flies: Partly = { ...CLIMBING, squash: -0.12, bow: down ? 8 : -10, nod: down ? 0 : -30 };
    this.#mood = { ...flies, ...(down ? RAISED : SWEPT) };
    return { long, body: this.#flight(from, to, long, rim ? 0.55 : 0.16, rim ? 0.8 : down ? 0.4 : 0.1, down), cues: [...cues, this.#feel(long * 0.3, { ...flies, ...SWEPT }), this.#feel(long * (down ? 0.6 : 0.4), flies), ...(brushes ? [{ at: 0, run: () => void this.#steps.push("leaf") }] : []), this.#feel(long * 0.8, { ...CLIMBING, squash: 0.07, bow: 6 })].sort((a, b) => a.at - b.at), then: () => this.#pause(down ? 0.04 : 0.06) };
  }

  /**
   * Through the air, and turned to where he flies on the way. He goes up and over at first and falls in the end, so that he
   * clears the edge of every bough. `out`: how far beside the straight way, away from the trunk. `dives`: over forwards, head first.
   */
  #flight(from: Body, to: Body, long: number, high: number, out: number, dives = false): (t: number) => Body {
    const way = sub(to.at, from.at), level = unit([way[0], way[1], 0]), middle = dives ? facing(unit(add(level, UP, -3)), level) : facing(level, unit(add(UP, level, clamp(-way[2] * 0.35, -0.5, 0.5)))), off = this.#cling ? grainAt(this.#cling.angle, this.#cling.z).out : level;
    return (t) => {
      const u = clamp(t / long, 0, 1), arc = 4 * u * (1 - u), s = smooth(0, 1, u), fall = way[2] < 0 ? u * u : u * (2 - u), over = way[2] < 0 ? u * (2 - u) : u;
      const at: V3 = [from.at[0] + way[0] * over + off[0] * out * arc, from.at[1] + way[1] * over + off[1] * out * arc, from.at[2] + way[2] * fall + high * arc];
      return { at, turn: between(between(from.turn, middle, s), between(middle, to.turn, s), s) };
    };
  }

  /** How long his bounds are on this way. */
  get #stride(): number { return STRIDE.near + STRIDE.more * (1 - Math.min(1, STRIDE.stop / this.#whole) ** 2); }

  /** On the bark: what comes next, from how far it still is. */
  #onwards(): Move {
    const here = this.#cling!, over = here.z - SEATS[this.#goal]!.at[2] + WAIST, door = doorOf(this.#goal, over > 1 ? "above" : "below"), ways = Math.sign(door - here.z), hangs = Math.cos(here.heading * RAD) < 0;
    if (Math.abs(wayTo(door) - wayTo(here.z)) < 0.35 && !hangs) return this.#off();
    // The nearest lookout on his way comes first, if he looks at all. With his head down his face is seen only from the side of the trunk.
    const looks = !this.#looked && (ways > 0 || this.#whole > LOOKS_BACK) ? LOOKOUTS.filter((z) => (z - here.z) * ways > 0.6 && (door - z) * ways > 0.6 && (ways > 0 || Math.abs(lineAt(z).angle + 90) > 40)).sort((a, b) => (a - b) * ways)[0] : undefined;
    const left = wayTo(looks ?? door) - wayTo(here.z), far = Math.abs(left);
    const bounds = Math.max(1, Math.round(far / this.#stride));
    // The bounds that are left share the way that is left.
    let shares = 0;
    for (let i = 0; i < bounds; i++) shares += UNEVEN[(this.#count + i) % UNEVEN.length]!;
    const long = far * UNEVEN[this.#count % UNEVEN.length]! / shares, ends = bounds === 1, last = ends && looks === undefined, z = ends ? looks ?? door : heightAfter(wayTo(here.z) + Math.sign(left) * long);
    const down = left < 0 && !last && (hangs || far > BACKWARDS), there = clingAt(this.bark, z, down);
    if (!ends) there.angle += WEAVE[this.#count % WEAVE.length]!;
    return this.#bound(here, there, long, last ? 0 : bounds, ends && !last);
  }

  /** One bound along the bark. `more`: how many come with it and after it, 0 for the last one. `looks`: at its end he looks at the person. */
  #bound(from: Cling, there: Cling, far: number, more: number, looks: boolean): Move {
    const turn = nearest(there.heading, from.heading) - from.heading, turns = Math.abs(turn) > 90, long = PACE.least + PACE.more * far + (turns ? TURN : 0), rests = looks || more % 3 === 0;
    const tucked = Math.cos(there.heading * RAD) * (there.z - from.z) < 0, before = this.#flow, flow = rests ? 0 : (there.z - from.z) * 0.3 / long;
    // Whatever is in front reaches first: his mitts, or his feet when he backs down a little.
    const early = turns ? [0.20, 0.68, 0.26, 0.80] as const : [0.08, 0.50, 0.16, 0.62] as const, late = [0.56, 0.90, 0.64, 0.98] as const, cues = tucked ? this.#regrip(there, long, late, early, looks) : this.#regrip(there, long, early, late, looks);
    this.#count++;
    this.#cling = there;
    this.#flow = flow;
    this.#next = there.z;
    this.#pace = Math.abs(there.z - from.z) / long;
    // Before he turns round he draws himself together, and turns with his whole weight.
    const gathers = turns ? 0.14 : 0;
    this.#mood = turns ? { ...CLIMBING, squash: 0.15, bow: 12, nod: -8 } : { ...CLIMBING, squash: 0.05, bow: 4 };
    cues.push(this.#feel(long * (gathers + 0.12), { ...CLIMBING, squash: -0.12, bow: -10, nod: -32 }), this.#feel(long * 0.66, { ...CLIMBING, squash: 0.06, bow: 9, nod: -20 }));
    if (looks) cues.push({ at: long * 0.62, run: () => { this.#looks = this.#looked = true; } });
    // On the way he keeps to the line, which leads around the boughs, and only shifts from one side of it to the other.
    const [p, q] = [from, there].map(({ angle, z }) => angle - lineAt(z).angle) as [number, number], swing = 0.04 + 0.04 * far + (turns ? 0.08 : 0);
    const cling = (t: number): Cling => {
      const u = clamp(t / long, 0, 1), w = smooth(0, 1, u), z = mix(from.z, there.z, w) + (before * (1 - u) ** 2 + flow * u * (u - 1)) * u * long;
      return { angle: lineAt(z).angle + mix(p, q, w), z, far: mix(from.far, there.far, w), heading: from.heading + turn * (turns ? mix(smooth(gathers, 1, u), clamp((u - gathers) / (1 - gathers), 0, 1), 0.5) : smooth(0.1, 0.95, u)) };
    };
    return {
      long, cling, body: (t) => bodyOn(cling(t), swing * Math.sin(Math.PI * clamp(t / long, 0, 1))), cues: cues.sort((a, b) => a.at - b.at), then: () => (looks ? this.#look() : rests && more ? this.#pause(0.05) : this.#onwards()),
    };
  }

  /** He holds on for a moment. */
  #pause(long: number): Move {
    const cling = this.#cling!, here = bodyOn(cling);
    this.#flow = 0;
    return { long, cling: () => cling, body: () => here, cues: [], then: () => this.#onwards() };
  }

  /** A look at the person, and on the longest ways one mitt off the bark to wave. */
  #look(): Move {
    if (this.#whole <= WAVES) {
      const long = this.#whole > LOOKS_BACK ? LOOK.long : LOOK.short;
      return { ...this.#pause(long), cues: [{ at: long - 0.04, run: () => { this.#looks = false; } }] };
    }
    const limb = this.#faces(this.#body), side: Hand = limb === 0 ? "L" : "R", s = sideOf(limb);
    const up = (tip: number): Partly => ({ ...CLIMBING, squash: 0.03, ...arm(side, [0.64 * s, -0.06, 0.90], [0.86 * s, -0.36, 1.20], [0.20 * s, tip, 1], [s, 0.1, 0], 0, 18) });
    return { ...this.#pause(LOOK.waves), cues: [{ at: 0, limb, run: () => { this.#limbs[limb] = IDLE; this.#mood = up(0.2); } }, this.#feel(0.17, up(-1.1)), this.#feel(0.30, up(0.3)), this.#feel(0.43, up(-0.9)), { at: LOOK.waves - 0.04, run: () => { this.#looks = false; } }] };
  }

  /** Off the bark and onto the seat, turning to the person on the way. */
  #off(): Move {
    const place = this.#goal, from = this.#body, seat = SEATS[place]!, way = sub(seat.at, from.at), long = 0.26 + 0.07 * Math.hypot(...way), level = unit([way[0], way[1], 0]);
    // On a bough he comes to rest a little before he has turned to the person. In a hollow there is no room for that.
    const late: Body = { at: seat.at, turn: between(seat.turn, facing(level, UP), dot(level, axesOf(from.turn)[1]) > 0 ? 0.22 : 0) };
    const body = this.#flight(from, late, long, way[2] < 0 ? 0.28 : 0.42, place === LAST ? 0.8 : 0.24), sits = this.#sits(place), ground = trunkOf(sits, placeOf(seat) as Affine).out;
    this.#next = seat.at[2];
    this.#flow = 0;
    this.#mood = { ...CLIMBING, squash: -0.12, bow: -8 };
    const free = (limb: Limb, at: number): Cue => ({ at: at * long, limb, run: () => { this.#limbs[limb] = IDLE; } });
    const step = (limb: Limb, off: number, on: number, told: Step | null): Cue => ({ at: off * long, limb, run: () => {
      const own = touchOf(sits, limb);
      this.#send(limb, seenFrom(ground, own), own, on * long - this.#age, told);
    } });
    return {
      long, body, hops: place, cues: [free(0, 0.05), free(1, 0.1), this.#feel(long * 0.05, { ...TUCKED, ...RAISED }), this.#feel(long * 0.5, { ...SPREAD, ...RAISED, squash: -0.08 }), step(2, 0.2, 0.95, "landed"), step(3, 0.24, 0.99, null)].sort((a, b) => a.at - b.at),
      then: () => { this.#seat = place; this.#cling = null; this.#sway.velocity.fill(0); return this.#goal === place ? this.#sit(0.30, true) : this.#ready(0.14); },
    };
  }

  /** He comes to rest on his seat. */
  #sit(long: number, lands: boolean): Move {
    const { at, turn } = this.#body, seat = SEATS[this.#seat]!;
    this.#sitting = true;
    this.#next = seat.at[2];
    this.#mood = lands ? { squash: 0.18 } : {};
    return {
      long, body: (t) => ({ at: add(seat.at, sub(at, seat.at), 1 - smooth(0, long * 0.4, t)), turn: between(turn, seat.turn, smooth(0, long, t)) }),
      cues: [this.#feel(0.1, {})], then: () => null,
    };
  }
}
