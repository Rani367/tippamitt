import { add, axesOf, between, type Body, clamp, cross, dot, mix, placeOf, RAD, smooth, sub, type Turn, turnOf, unit, UP, type V3 } from "../shared/space.ts";
import type { Light } from "../shared/tip/light.ts";
import { bend, blendTouch, isHand, LIMBS, seenFrom, sideOf, strain, type Touch, touchOf, trunkOf } from "../shared/tip/limbs.ts";
import { arm, both, INDEX, leg, mirror, type Param, PARAMS, type Partly, tail } from "../shared/tip/pose.ts";
import type { Affine } from "../shared/tip/skeleton.ts";
import type { Sight } from "../shared/tip/outline.ts";
import { Springs } from "../shared/tip/spring.ts";
import { Tail } from "../shared/tip/tail.ts";
import type { Tip, TipState } from "../shared/tip/index.ts";

/*
 * The end of the tour: Tip leaps out of his tree, out of the window, and flies home into the notch. Everything here is
 * calculated from the moment he sets off, in even steps of its own. So two windows that know the same start show the same
 * picture at the same moment, and it is the same flight at every pace of the pictures.
 *
 * Space is that of the picture, in units of his: x to the right, y away from us, z up, and our eye in its origin. He
 * comes nearer and becomes large because he really does. His head points where he flies. He shows us his face while he comes
 * near, and in the bend he rolls towards his home, so that his belly is down when we see his side and we have his back when he lands.
 */

/** Seconds from the click: he pushes off, and touches the notch a bar of the music later. */
export const OFF = 0.98, FLIGHT = 1.875, LANDS = OFF + FLIGHT;
/** When the dark has closed behind him, and nothing is left on the screen. */
export const OVER = LANDS + 1.26;
/** Before that he has to be seen on the display, or he takes the way that needs none. */
export const LATEST = OFF - 0.12;

/** So long after he has pushed off a gust gets under his skin, and throws him up into the bend. */
const GUST = 0.64;

const STEP = 1 / 120;

/** How he stood when he was called, and where. Pixels are points of the display. */
export interface Start {
  /** The middle of his body, from the upper left corner of the window. */
  x: number; y: number;
  /** How he was seen there. */
  unit: number; far: number; beside: readonly [number, number]; turn: Turn;
  light: Light;
  state: TipState;
}
/** The display that he crosses: its size, where the window lies on it, and the notch, or the place where one would be. */
export interface Way { width: number; height: number; window: { x: number; y: number; width: number }; notch: { x: number; width: number; height: number } }

/** One picture: where the middle of him is on the display, and how he is seen. */
export interface Seen extends Sight { x: number; y: number }
/** How far the notch gives way, in points: its width and its depth. */
export interface Hole { width: number; height: number }

/** How many points one of his units has at home, as in the panel of every day: 84 points for a box of 2.2 units. */
const HOME_UNIT = 84 / 2.2;
/** How much nearer than in the tree he comes, and the largest share of the display that his span may have. */
const NEAREST = 1.8, SPAN = 3.0, WIDEST = 0.42;
/** In units: at his nearest the middle of him is so far outside of the window, and so far from the edge of the display at least. An edge with less room than the last one behind it is none for him. Where there is only a little more, he stays a little smaller. */
const BEYOND = 0.45, INSIDE = 1.23, ROOM = 1;

// ---- What he does with himself ------------------------------------------------------------------

/** In the tree his tail stands up behind him, where the rim of the hollow hides nothing of it: its four points, and the way its flat side faces. */
export const HOME_TAIL = [[0.30, 0.50, 0.32], [0.60, 0.56, 0.76], [0.66, 0.46, 1.24], [0.90, 0.66, 1.66], [-0.2, -1, 0.15]] as const;
const FREE: Partly = { tfree: 1, troll: 0 };
const UPRIGHT: Partly = tail(...HOME_TAIL);
/** Mitts let go of the air and come down a little. */
const EASY = both(arm("L", [0.60, -0.06, 0.58], [0.74, -0.22, 0.66], [0.45, -0.45, 0.70], [-0.35, -0.75, -0.2], 14, 10));
const LOOKS_UP: Partly = { ...UPRIGHT, squash: -0.05, bow: -6, hy: -0.06, hz: 1.30, open: 0.25, oh: 0.35, eye: 0.7, grin: 0.4, browL: 1.3, browR: 1.3, perk: 0.7, ...EASY };
const LOOKS_AT_US: Partly = { ...UPRIGHT, squash: 0.02, bow: 2, hz: 1.28, nod: 2, tilt: 8, look: 10, lidLow: 0.35, open: 0.95, grin: 1, eye: 0.2, browL: 1.2, browR: 0.9, perk: 0.35, ...EASY };
/** Low on the rim, his mitts thrown far back behind him, tail up: a spring. */
const GATHERED: Partly = {
  ...tail([0.10, 0.60, 0.34], [0.24, 0.88, 0.62], [0.34, 0.92, 0.98], [0.52, 0.98, 1.42], [-0.1, -1, 0.15]), squash: 0.24, y: -0.10, bow: 26, hy: -0.30, hz: 1.08, nod: -6, gazeY: 0.9, tilt: 0, open: 0, oh: 0, grin: 0.9, lidLow: 0, eye: 0.3, browL: -0.15, browR: -0.15, earL: 30, earR: 30, perk: -0.1,
  ...both(arm("L", [0.60, 0.26, 0.58], [0.74, 0.52, 0.30], [0.35, 0.55, -0.75], [-0.3, -0.8, -0.4], 26, 6)),
};
/** Everything stretches into the leap, mitts first and his feet last. */
const PUSHES: Partly = {
  ...FREE, squash: -0.15, y: 0, bow: -8, hy: -0.04, hz: 1.33, open: 0.5, grin: 0.8, eye: 0.5, browL: 0.7, browR: 0.7, earL: 20, earR: 20, curlL: 0, curlR: 0,
  ...both({ ...arm("L", [0.60, -0.14, 0.98], [0.90, -0.26, 1.26], [0.50, -0.22, 0.85], [-0.1, -1, 0.1], 0, 20), ...leg("L", [0.27, 0.06, -0.34], [62, 0, 12]) }),
};
const JOY: Partly = { open: 1.05, oh: 0, grin: 1, eye: 0.75, lidLow: 0, browL: 1.3, browR: 1.3, perk: 0.1, tilt: 0 };
/** As wide as he can be: the skin between wrists and ankles is one sail. */
const SAILS: Partly = {
  ...FREE, ...JOY, squash: -0.03, bow: -7, hx: 0, hy: -0.16, hz: 1.26, earL: 18, earR: 18, sail: 0.8,
  ...both({ ...arm("L", [0.70, 0.02, 0.83], [1.17, 0.02, 0.95], [0.80, 0.02, 0.55], [0, -1, -0.25], -8, 22), ...leg("L", [0.94, 0.02, -0.12], [40, 0, 66]) }),
};
/** On to the right, the upper mitt ahead and the lower one in the wind. Everything lopsided is drawn for this way, and mirrored for the other one. */
const GLIDES: Partly = {
  ...SAILS, sail: 0.6, bow: -3, lean: -6,
  ...arm("L", [0.72, 0.06, 0.70], [1.14, 0.10, 0.62], [0.86, 0.06, 0.12], [0, -1, -0.2], -4, 18), ...leg("L", [0.92, 0.06, -0.02], [44, 0, 74]),
  ...arm("R", [-0.66, -0.12, 0.98], [-1.00, -0.26, 1.28], [-0.58, -0.22, 0.85], [0, -1, -0.1], -6, 26), ...leg("R", [-0.72, 0.02, -0.24], [38, 0, -44]),
};
/** Just before the gust he draws everything in a little, and the skin goes slack. */
const DRAWS_IN: Partly = {
  ...SAILS, sail: 0, bow: 9, lean: 4, hz: 1.24, squash: 0.06, open: 0.75, earL: 10, earR: 10,
  ...arm("L", [0.66, -0.18, 0.72], [0.70, -0.40, 0.84], [0.18, -0.50, 0.84], [-0.2, -0.8, -0.4], 10, 16), ...leg("L", [0.70, -0.20, -0.02], [16, 0, 56]),
  ...arm("R", [-0.64, -0.22, 0.88], [-0.84, -0.52, 1.00], [-0.45, -0.60, 0.62], [0.1, -0.8, -0.5], 10, 22), ...leg("R", [-0.60, -0.18, -0.10], [16, 0, -40]),
};
/** The gust comes from below: arms and legs give way to it, and the skin is a full sail. The arm that was ahead is thrown up, not out, or it would leave the display. */
const LIFTED: Partly = {
  ...SAILS, bow: -20, lean: 0, hz: 1.22, hy: -0.20, sail: 1.9, open: 1.15, eye: 1, perk: 0.5, earL: 26, earR: 26,
  ...both({ ...arm("L", [0.66, 0.16, 0.98], [1.04, 0.36, 1.26], [0.42, 0.10, 0.90], [0, -1, 0.1], -10, 30), ...leg("L", [0.94, 0.24, -0.04], [62, 0, 70]) }),
  ...arm("L", [0.64, 0.08, 1.02], [0.90, 0.12, 1.36], [0.24, 0.02, 0.97], [0, -1, 0.1], -10, 30),
};
/** Round to his home on our left: the far mitt shows the way, the near one is back and low, so that nothing is before his face, and his legs trail. */
const BANKS: Partly = {
  ...SAILS, open: 0.8, bow: -4, lean: 0, sail: 1.1,
  ...arm("L", [0.62, 0.22, 0.56], [0.98, 0.50, 0.40], [0.62, 0.62, -0.35], [-0.2, -0.8, -0.5], -2, 14), ...leg("L", [0.52, 0.30, -0.26], [66, 0, 30]),
  ...arm("R", [-0.62, -0.30, 0.76], [-0.84, -0.64, 0.70], [-0.42, -0.86, 0.10], [0.1, -0.2, -1], -4, 24), ...leg("R", [-0.72, 0.06, -0.20], [46, 0, -44]),
};
/** From behind, fast: wide, arms a little back. */
const SWIFT: Partly = {
  ...SAILS, open: 0.7, sail: 0.7, bow: -4, hz: 1.30, earL: 6, earR: 6, perk: 0.3, ...both({ ...arm("L", [0.68, 0.02, 0.86], [1.10, 0.06, 1.00], [0.76, 0.02, 0.42], [0, -1, -0.2], -4, 18), ...leg("L", [0.80, 0.02, -0.18], [44, 0, 50]) }),
};
/** His home is near: long and narrow, the mitt on that side far ahead, the other one still a wing, his legs trailing. */
const STRETCHES: Partly = {
  ...SAILS, open: 0.6, squash: -0.10, bow: -2, lean: 5, sail: 0.7, hy: -0.10, hz: 1.24, earL: 24, earR: 24,
  ...arm("L", [0.58, -0.04, 1.06], [0.80, -0.08, 1.44], [0.30, -0.10, 1], [0, -1, 0.1], -4, 20), ...leg("L", [0.42, 0.12, -0.34], [70, 0, 22]),
  ...arm("R", [-0.70, 0.06, 0.72], [-1.12, 0.14, 0.70], [-0.82, 0.10, 0.10], [0, -1, -0.2], -4, 18), ...leg("R", [-0.66, 0.12, -0.24], [58, 0, -40]),
};
/** One stroke with the arm that is still a wing, down and back as if he swam, so that its mitt comes to the lip from below. */
const PULLS: Partly = {
  ...STRETCHES, squash: -0.13, lean: 9, ...leg("L", [0.36, 0.02, -0.30], [48, 0, 18]),
  ...arm("R", [-0.64, 0.10, 0.54], [-0.94, 0.24, 0.34], [-0.52, 0.22, -0.60], [0.3, -0.9, -0.3], 6, 10), ...leg("R", [-0.50, 0.20, -0.32], [76, 0, -26]),
};
/** Then he stands up against the air and brakes: chest back, legs swung forward, the skin full, and the other mitt comes up from below. */
const BRAKES: Partly = {
  ...SAILS, open: 0.9, eye: 1, squash: 0.02, bow: -14, hy: -0.06, hz: 1.20, sail: 1.7, tw: 1.25, earL: 0, earR: 0,
  ...both(arm("L", [0.64, -0.02, 0.92], [0.94, -0.10, 1.24], [0.35, -0.12, 1], [0, -1, 0.1], -6, 28)), ...leg("L", [0.66, -0.50, 0.16], [-30, 0, 40]), ...leg("R", [-0.60, -0.38, 0.06], [-14, 0, -36]),
};
/** By his mitts at the lip, his feet swinging on. */
const HANGS: Partly = {
  ...BRAKES, squash: -0.12, sail: 0.2, tw: 1, open: 0.9, eye: 0.6, bow: 4, hy: -0.10, hz: 1.10, curlL: 34, curlR: 34, thumbL: 8, thumbR: 8, ...both(leg("L", [0.34, -0.42, 0.10], [-18, 0, 18])),
};
/** Knees to his chest, and up into the dark, mitts first. */
const CLIMBS_IN: Partly = {
  ...HANGS, squash: -0.04, bow: 6, open: 0.3, sail: 0, ...both({ ...arm("L", [0.56, -0.06, 1.08], [0.60, -0.20, 1.46], [0.02, -0.10, 1], [0, -1, 0.1], 4, 14), ...leg("L", [0.28, -0.34, 0.20], [-10, 0, 12]) }),
};

/** When he strives for which of them, in seconds from the click. Whatever the air does to him it does to one limb after the other. */
type Beat = readonly [at: number, pose: Partly, isAir?: boolean];
const score = (flies: 1 | -1, homeward: 1 | -1): readonly Beat[] => {
  const on = (pose: Partly): Partly => (flies > 0 ? pose : mirror(pose)), back = (pose: Partly): Partly => (homeward < 0 ? pose : mirror(pose));
  return [
    [0, LOOKS_UP], [0.36, LOOKS_AT_US], [0.64, GATHERED], [OFF - 0.05, PUSHES], [OFF + 0.15, SAILS, true], [OFF + 0.30, on(GLIDES), true], [OFF + GUST - 0.20, on(DRAWS_IN), true],
    [OFF + GUST, on(LIFTED), true], [OFF + GUST + 0.26, back(BANKS), true], [OFF + 1.18, SWIFT, true], [LANDS - 0.62, back(STRETCHES)], [LANDS - 0.46, back(PULLS)], [LANDS - 0.28, back(BRAKES)], [LANDS - 0.10, HANGS], [LANDS + 0.36, CLIMBS_IN],
  ];
};
/** So much later than his trunk each limb feels the air, in seconds: his left and right arm, his left and right leg, on his way to the right. */
const FEELS = [0.05, 0.10, 0, 0.06] as const;
/** The numbers of a pose that belong to each of them, and all the others. */
const PARTS = [["e", "w", "f", "n", "curl", "thumb"], ["k", "r"]].flatMap((names) => (["L", "R"] as const).map((side) => PARAMS.filter((name) => names.some((n) => (n.length > 1 ? name === n + side : name.length === 3 && name[0] === n && name[2] === side)))));
const TRUNK = PARAMS.filter((name) => !PARTS.some((part) => part.includes(name)));

/** The tail of somebody who flies: it streams out behind him. */
const STREAMS: readonly V3[] = [[0, 0.46, -0.14], [0, 0.66, -0.54], [0, 0.70, -1.00], [0, 0.62, -1.44]];

/** Where his mitts take hold: to the side of the middle of the notch, in units. */
const GRIP = 0.80;
/** From the lip to the middle of him while he hangs, in units. */
const ARMS_LENGTH = 1.18;
/** His arms are so much longer while they carry him, as they are when he is a sail. */
const STRETCHED = 1.16;
/** So long before the beat he begins to reach. */
const REACHING = 0.20;
/** So long after it they let go. */
const LETS_GO = 0.44;

const INTO: V3 = [0, 1, 0];
const turnBy = (v: V3, axis: V3, angle: number): V3 => {
  const c = Math.cos(angle), s = Math.sin(angle), w = cross(axis, v), k = dot(axis, v) * (1 - c);
  return [v[0] * c + w[0] * s + axis[0] * k, v[1] * c + w[1] * s + axis[1] * k, v[2] * c + w[2] * s + axis[2] * k];
};
/** A soft way from `from` to `to`, cut off at `end`: there it is 1, and has not come to rest. */
const nearly = (from: number, to: number, s: number, end: number): number => smooth(from, to, s) / smooth(from, to, end);
/** From nothing to the pace of the clock within `long` seconds, around 0. */
const starts = (t: number, long: number): number => (t <= -long / 2 ? 0 : t >= long / 2 ? t : (t + long / 2) ** 2 / (2 * long));

/** The whole movement. `step` goes on in time, and everything else tells how things are then. */
export class Flight {
  readonly #start: Start;
  readonly #way: Way;
  /** Points for a unit at the distance of one unit. */
  readonly #sharp: number;
  /** The point of the display straight ahead of our eye. */
  readonly #ahead: readonly [number, number];
  /** To which side he flies first, and to which one home from there: 1 is right. */
  readonly #flies: 1 | -1;
  readonly #homeward: 1 | -1;
  /** Where he turns round, and how much nearer he is there. */
  readonly #bend: number;
  readonly #near: number;
  readonly #score: readonly Beat[];
  readonly #feet: Touch[] = [];
  /** His mitts on himself, and how far they have moved since the step before, until he reaches for his home. */
  readonly #mitts: (Touch & { faster: V3 })[] = [];
  #elapsed = 0;
  #steps = 0;
  #turn: Turn;
  #lag: Turn;
  #before: { body: Body; turn: Turn };
  #body: Body;
  #tail: Tail | null = null;
  #touches: (Touch | null)[] = [null, null, null, null];
  /** The notch gives way: how much wider and deeper than it is. */
  readonly #soft = new Springs([0, 0]);
  /** He swings on by his mitts, in degrees. */
  readonly #swing = new Springs([0]);

  constructor(start: Start, way: Way) {
    this.#start = start;
    this.#way = way;
    this.#sharp = start.unit * start.far;
    const x = start.x + way.window.x, y = start.y + way.window.y;
    this.#ahead = [x - this.#sharp * start.beside[0], y + this.#sharp * start.beside[1]];
    const near = Math.max(1, Math.min(NEAREST, (WIDEST * way.width) / SPAN / start.unit)), edge = this.#edge(x, start.unit * near), side = edge?.side ?? (Math.abs(way.notch.x - x) > 60 ? (way.notch.x < x ? -1 : 1) : x > way.width / 2 ? -1 : 1);
    this.#near = edge ? Math.min(near, Math.max(1.35, edge.room / (INSIDE + 0.09) / start.unit)) : near;
    // Over the nearer side of the window, out onto the desktop. Where no side has room behind it, to where the display has more.
    const inside = INSIDE * start.unit * this.#near;
    this.#bend = clamp(edge ? edge.at + side * BEYOND * start.unit * this.#near : x + side * 0.3 * way.width, inside, way.width - inside);
    this.#flies = this.#bend < x ? -1 : 1;
    this.#homeward = way.notch.x < this.#bend ? -1 : 1;
    this.#score = score(this.#flies, this.#homeward);
    this.#soft.tune(0, 300, 15);
    this.#soft.tune(1, 330, 14);
    this.#swing.tune(0, 130, 5);
    this.#body = { at: this.#point(0), turn: start.turn };
    this.#turn = this.#lag = start.turn;
    this.#before = { body: this.#body, turn: this.#lag };
  }

  get elapsed(): number { return this.#elapsed; }
  get over(): boolean { return this.#elapsed >= OVER; }

  /** The lower edge that he takes hold of, a little below the notch, which has come to meet him. Where there is none, the hollow comes further. */
  get #lip(): number { return this.#way.notch.height + this.#comes; }
  get #comes(): number { return this.#way.notch.height ? 18 : 24; }

  /** The nearer side of the window that has room for him behind it, on this display. */
  #edge(x: number, unit: number): { side: 1 | -1; at: number; room: number } | undefined {
    const { width, window } = this.#way, right = window.x + window.width;
    return ([{ side: 1, at: right, room: width - right }, { side: -1, at: window.x, room: window.x }] as const)
      .filter(({ side, at, room }) => room > ROOM * unit && (at - x) * side > 0).sort((a, b) => Math.abs(a.at - x) - Math.abs(b.at - x))[0];
  }

  /** Where he is on the display before he has landed, and how large, at any moment. */
  spot(t: number): { x: number; y: number; unit: number } {
    const start = this.#start, y0 = start.y + this.#way.window.y, x0 = start.x + this.#way.window.x, end = this.#lip + ARMS_LENGTH * HOME_UNIT;
    const s = clamp(starts(t - OFF, 0.14), 0, FLIGHT), out = 1 - (1 - clamp(starts(t - OFF - 0.05, 0.2) / 0.76, 0, 1)) ** 2, home = nearly(GUST + 0.06, FLIGHT + 0.12, s, FLIGHT);
    // He gives himself a push, first of all up, the gust throws him up into the bend, and he still has some way on him when he takes hold.
    const legs = clamp((0.85 * start.unit) / Math.max(1, y0 - end), 0, 0.35), air = 0.16 * (s / FLIGHT) + 0.56 * smooth(GUST - 0.04, GUST + 0.58, s) + 0.28 * nearly(1, FLIGHT + 0.15, s, FLIGHT);
    const rises = legs * (1 - (1 - clamp(s / 0.5, 0, 1)) ** 3) + (1 - legs) * air;
    const nearer = Math.log(this.#near) * smooth(0, GUST + 0.02, s), further = Math.log(HOME_UNIT / this.#near / start.unit) * nearly(GUST + 0.02, FLIGHT + 0.1, s, FLIGHT);
    return { x: x0 + (this.#bend - x0) * out + (this.#way.notch.x - this.#bend) * home, y: mix(y0, end, rises), unit: start.unit * Math.exp(nearer + further) };
  }

  /** The same in space. */
  #point(t: number): V3 {
    const { x, y, unit } = this.spot(t), far = this.#sharp / unit;
    return [(x - this.#ahead[0]) / unit, far, (this.#ahead[1] - y) / unit];
  }

  /** How he lies in the air at a moment: his head points where he flies, and he rolls round in the bend. */
  #lies(t: number): Turn {
    const e = 0.02, s = t - OFF, a = this.spot(t - e), b = this.spot(t + e), [right, up] = [(b.x - a.x) / 2 / e, (a.y - b.y) / 2 / e];
    // A glider holds its nose higher than its way, and he never quite lies down.
    const leans = Math.atan2(right, up + 0.62 * Math.hypot(right, up) + 60), comes = smooth(0.08, 0.35, s) * (1 - smooth(GUST - 0.04, GUST + 0.3, s)), goes = smooth(GUST + 0.3, GUST + 0.6, s);
    const head = unit([Math.sin(leans), 0.30 * goes - 0.42 * comes, Math.cos(leans)]), roll = 0.85 * Math.PI * smooth(GUST + 0.10, GUST + 0.80, s) - 0.30 * comes;
    const belly: V3 = [this.#homeward * Math.sin(roll), -Math.cos(roll), 0], back = unit(sub(add([0, 0, 0], head, dot(belly, head)), belly));
    return turnOf(cross(back, head), back, head);
  }

  /** Upright before the notch, his back to us, and still turned a little to where he was going. */
  get #stands(): Turn {
    const head = unit([0, 0.10, 1]), back = unit(add([this.#homeward * -0.45, -1, 0], head, 0.10));
    return turnOf(cross(back, head), back, head);
  }

  /** Goes on to a moment, in seconds from the click, and moves Tip along. If the Mac has slept meanwhile, it is only over. */
  to(seconds: number, tip: Pick<Tip, "lead" | "show">): void {
    this.#elapsed = Math.max(this.#elapsed, Math.min(seconds, OVER));
    const due = Math.max(1, Math.ceil(this.#elapsed / STEP - 1e-6));
    while (this.#steps < due) this.#step(tip);
    const share = this.#share, place = placeOf(this.body);
    tip.show(share, (pose) => this.#hold(pose, place));
  }

  get #share(): number { return clamp(1 - (this.#steps * STEP - this.#elapsed) / STEP, 0, 1); }

  /** Where he is now. */
  get body(): Body {
    const t = this.#share, { body } = this.#before;
    return { at: add(body.at, sub(this.#body.at, body.at), t), turn: between(body.turn, this.#body.turn, t) };
  }

  /** How the picture shows him. */
  get seen(): Seen {
    const { at, turn } = this.body, far = at[1], unit = this.#sharp / far, x = this.#ahead[0] + at[0] * unit, y = this.#ahead[1] - at[2] * unit;
    // Far beside the middle of the window he would be drawn out of shape. On his way our eye turns after him.
    const follows = 1 - smooth(OFF, OFF + 0.7, this.#elapsed);
    // As long as he hangs there his mitts are in front of the dark. It takes him when he goes up.
    const before = 0.28 * (1 - smooth(LANDS + 0.28, LANDS + 0.42, this.#elapsed));
    return { x, y, far, unit, turn, beside: [at[0] / far * follows, at[2] / far * follows], home: smooth(OFF + 0.1, OFF + 1.3, this.#elapsed), dark: { lip: (y - this.hole.height) / unit + before, beside: (this.#way.notch.x - x) / unit, deep: Math.max(0.25, (this.hole.height - this.#way.notch.height) / unit) } };
  }

  /** How large the hole is that he goes into. */
  get hole(): Hole {
    const { width, height } = this.#way.notch, [w, h] = [this.#soft.value[0]!, this.#soft.value[1]!];
    return { width: width + Math.abs(w), height: height + Math.abs(h) };
  }

  /** The notch as it is without him. */
  get home(): Way["notch"] { return this.#way.notch; }

  /** 0 in the window, 1 outside of it, where he throws a shadow on what is below him. */
  get outside(): number { return smooth(OFF - 0.02, OFF + 0.28, this.#elapsed) * (1 - smooth(LANDS + 0.05, LANDS + 0.35, this.#elapsed)); }

  // ---------------------------------------------------------------------------------------------

  #step(tip: Pick<Tip, "lead">): void {
    const t = ++this.#steps * STEP;
    this.#before = { body: this.#body, turn: this.#lag };
    this.#open(t);
    if (t > OFF - 0.08) {
      // The turn follows with some weight, so it is asked for a little earlier.
      const lies = between(this.#start.turn, this.#lies(clamp(t + 0.07, OFF + 0.05, LANDS - 0.05)), smooth(OFF - 0.08, OFF + 0.16, t)), aim = between(lies, this.#stands, smooth(LANDS - 0.65, LANDS - 0.12, t)), k = 1 - Math.exp(-24 * STEP);
      this.#turn = between(this.#turn, aim, k);
      this.#lag = between(this.#lag, this.#turn, k);
    }
    this.#body = this.#hangs({ at: this.#where(t), turn: this.#lag }, t);
    const pose = this.#aim(t), place = placeOf(this.#body) as Affine;
    tip.lead(STEP, pose, (now) => {
      this.#grip(now, place, t);
      this.#hold(now, place);
      if (t < OFF) return;
      const trunk = trunkOf(now, place), like = now.slice();
      for (const name in pose) like[INDEX[name as Param]] = pose[name as Param]!;
      this.#tail ??= new Tail(now, trunk.out);
      this.#tail.step(STEP, now, trunk, like);
    });
  }

  /** On his way, at the lip, and up into the dark. */
  #where(t: number): V3 {
    if (t <= LANDS) return this.#point(t);
    const s = t - LANDS, unit = HOME_UNIT, sinks = (this.#soft.value[1]! - this.#comes) * 0.8, up = 4.6 * unit * smooth(0.34, 0.92, s) ** 1.2, y = this.#lip + ARMS_LENGTH * unit + sinks * (1 - smooth(0.41, 0.66, s)) - up;
    return [(this.#way.notch.x - this.#ahead[0]) / unit, this.#sharp / unit, (this.#ahead[1] - y) / unit];
  }

  /** Swings him around the lip that he holds on to. */
  #hangs({ at, turn }: Body, t: number): Body {
    const angle = this.#swing.value[0]! * RAD * (1 - smooth(LANDS + 0.36, LANDS + 0.76, t));
    if (!angle) return { at, turn };
    const [x, y, z] = axesOf(turn).map((axis) => turnBy(axis, INTO, angle)) as [V3, V3, V3], down = turnBy([0, 0, -ARMS_LENGTH], INTO, angle);
    return { at: add(add(at, UP, ARMS_LENGTH), down), turn: turnOf(x, y, z) };
  }

  /** The notch comes a little towards him, gives way under his weight, opens for him and closes again. */
  #open(t: number): void {
    const s = t - LANDS, { target, velocity } = this.#soft, comes = this.#comes;
    if (Math.abs(s) < STEP / 2) { velocity[1]! += 260; this.#swing.velocity[0] = this.#homeward * 175; }
    this.#swing.step(STEP);
    if (s < -0.34) return;
    [target[0], target[1]] = s < 0 ? [14, comes] : s < 0.26 ? [58, 26] : s < 0.76 ? [74, 40] : [0, 0];
    this.#soft.step(STEP, 0.01);
  }

  /** Where he looks, as turns of his head. `most`: how far he bends it back, and `wide`: how far he turns it, in degrees. */
  #looks(way: V3, most = 60, wide = 80): Partly {
    const [x, y, z] = axesOf(this.#body.turn).map((axis) => dot(way, axis)) as [number, number, number], round = Math.atan2(x, -y) / RAD, up = clamp(Math.atan2(z, Math.hypot(x, y)) / RAD, -45, 60);
    // What is right behind him has no side, and he does not throw his head round for it.
    const turns = clamp(round, -wide, wide) * (1 - smooth(115, 165, Math.abs(round)));
    return { look: turns * 0.86, gazeX: clamp(turns / 60, -0.8, 0.8), nod: -Math.min(up, most) * 0.62, gazeY: clamp(up / 45, -0.8, 0.9), twist: turns * 0.12 };
  }

  /** Over his shoulder, at whoever has watched him. */
  #looksBack(much: number): Partly {
    const s = -this.#homeward * much;
    return { look: s * 118, twist: s * 24, tilt: s * 10, nod: -4, gazeX: s * 0.75, gazeY: 0, lidLow: 0.3 * much };
  }

  /** What he strives for. */
  #aim(t: number): Partly {
    const pose = this.#poses(t), { at } = this.#body, s = t - OFF, us: V3 = [-at[0], -at[1], -at[2]];
    // To his home as we see it, and not as far into the picture as it is, or we would only see the back of his head.
    const { x, y } = this.spot(Math.min(t, LANDS)), across = this.#way.notch.x - x, over = Math.max(40, y - this.#lip), far = Math.hypot(across, over), home: V3 = [across / far, s < GUST + 0.45 ? -0.45 : 0.15, over / far];
    // Like a cat before the leap he finds his footing once more.
    if (s < 0) return { ...pose, ...(t < 0.36 || t >= OFF - 0.05 ? this.#looks(home) : {}), lean: 7 * Math.sin((t - 0.74) * 34) * smooth(0.72, 0.80, t) * (1 - smooth(OFF - 0.08, OFF - 0.03, t)) };
    const back = smooth(-0.05, 0.10, t - LANDS) * (1 - smooth(0.40, 0.52, t - LANDS));
    // He has eyes for us as long as he can, and then for his home. From behind his head is almost straight, with both ears to be seen.
    const turns = smooth(GUST + 0.12, GUST + 0.42, s), sees = unit(add(add([0, 0, 0], unit(us), 1 - turns), home, turns)), flutter = Math.sin(t * 58) * 0.10 * smooth(0.2, 0.4, s) * (1 - smooth(FLIGHT - 0.3, FLIGHT, s));
    // The tail steers: against the curve, and with its flat side to the air.
    const curve = this.#flies * -Math.sin(1.5 * Math.PI * clamp(s / FLIGHT, 0, 1)), wags = 0.10 * Math.sin(t * 11);
    const steers = STREAMS.map(([, y, z], i): V3 => [(curve * 0.12 + wags) * (i + 1) ** 1.2 * 0.5, y, z]) as [V3, V3, V3, V3];
    return { ...pose, ...tail(...steers, [-0.2, -1, 0.15]), ...this.#looks(sees, 24, mix(80, 16, smooth(GUST + 0.36, GUST + 0.62, s))), ...(back > 0 ? this.#looksBack(back) : {}), sail: (pose.sail ?? 0) + flutter };
  }

  /** What is to be done now, each limb in its own time. */
  #poses(t: number): Partly {
    const now = (late: number): Partly => this.#score.findLast(([at, , isAir]) => at + (isAir ? late : 0) <= t)?.[1] ?? {};
    const pose: Partly = {}, take = (from: Partly, names: readonly Param[]): void => { for (const name of names) if (from[name] !== undefined) pose[name] = from[name]; };
    take(now(0), TRUNK);
    // On his way to the left it is the other way round.
    PARTS.forEach((part, i) => take(now(FEELS[this.#flies > 0 ? i : i ^ 1]!), part));
    return pose;
  }

  /** Decides what his limbs hold on to. */
  #grip(pose: Float64Array, place: Affine, t: number): void {
    const trunk = trunkOf(pose, place);
    // His feet stay on the rim until his legs are long, and give him all they have.
    if (t < OFF + 0.13) for (const foot of [2, 3] as const) {
      if (t > 0.6) this.#feet[foot] ??= seenFrom(trunk.out, touchOf(pose, foot));
      const at = this.#feet[foot];
      this.#touches[foot] = at && strain(foot, trunk, seenFrom(trunk.home, at)) < 1.12 ? at : null;
    } else this.#touches[2] = this.#touches[3] = null;
    const s = t - LANDS, holds = s > -STEP / 2, side = dot(axesOf(this.#body.turn)[0], [1, 0, 0]) >= 0 ? 1 : -1;
    const middle: V3 = [(this.#way.notch.x - this.#ahead[0]) / HOME_UNIT, this.#sharp / HOME_UNIT, (this.#ahead[1] - this.hole.height) / HOME_UNIT - 0.02];
    // Before the beat a mitt goes to where it will be beside him then, up past his ear, and not across to where the lip is now.
    const early = sub(this.#body.at, this.#point(LANDS)), share = 1 + s / REACHING;
    for (const mitt of [0, 1] as const) {
      const out = sideOf(mitt) * side, on: Touch = { at: add(middle, [out, 0, 0], GRIP), along: unit([out * 0.10, 0.1, 1]), back: unit([0, -1, 0.1]) };
      this.#touches[mitt] = holds && s < LETS_GO ? on : null;
      if (holds) continue;
      if (share < 0) {
        const now = touchOf(pose, mitt), last = this.#mitts[mitt];
        this.#mitts[mitt] = { ...now, faster: last ? sub(now.at, last.at) : [0, 0, 0] };
        continue;
      }
      // On from the way it had, in one swing, and at rest on the beat.
      const from = this.#mitts[mitt]!, goal = seenFrom(trunk.home, { ...on, at: add(on.at, early) }), off = sub(from.at, goal.at);
      const left = add(add(off, off, 2 * share), from.faster, (share * REACHING) / STEP);
      bend(pose, mitt, trunk, { ...blendTouch(from, goal, smooth(0, 1, share)), at: add(goal.at, left, (1 - share) ** 2) }, STRETCHED);
    }
  }

  /** Bends arms and legs to what they hold on to. */
  #hold(pose: Float64Array, place: ArrayLike<number>): void {
    if (!this.#touches.some(Boolean)) return;
    const trunk = trunkOf(pose, place as Affine);
    for (const limb of LIMBS) {
      const touch = this.#touches[limb];
      if (touch) bend(pose, limb, trunk, seenFrom(trunk.home, touch), isHand(limb) ? STRETCHED : 1);
    }
  }
}
