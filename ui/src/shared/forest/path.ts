import { add, clamp, cross, LAST, mix, NUMBERS, RAD, smooth, sub, trunkAt, UP, unit, type V3, view } from "./numbers.ts";

/*
 * Tip's way up the tree. One number says how far he is, like the camera's: whole numbers are his seats, and in
 * between he runs up the bark. He always comes onto a bough from beside it and never through it, and past a seat where
 * he does not stop he stays on the bark, on the side where he goes on.
 */

/** Heading of the climbing pose itself: it already turns his back to the camera. */
const CLIMBING = 194;
/** From the bark to the middle of a climbing Tip. */
const CLEAR = 0.44;
/** When he leaves a seat for the trunk and when he leaves the trunk for the next one, as parts of the way between them. */
const OFF = 0.16, ON = 0.80;
/** This close to a seat he is on it. */
export const SEATED = 0.03;

/**
 * For each stretch: where he goes beside the straight way, in degrees around the trunk, at its beginning and at its
 * end, and whole turns. Plus is to our right when he is in front. The second stretch leads once behind the trunk.
 */
const WAYS: readonly { from: number; to: number; turns: number }[] = [
  { from: 26, to: 6, turns: 0 },
  { from: 46, to: -46, turns: 1 },
  { from: 44, to: 56, turns: 0 },
  { from: 62, to: 60, turns: 0 },
  { from: -50, to: -46, turns: 0 },
  { from: 50, to: -12, turns: 0 },
];

/** Beside a seat where he only comes by, on the side where he goes on, but not so far that he leaves a narrow window. */
const past = (seat: number): number => clamp(WAYS[seat]?.from ?? 0, -PASS, PASS);
const PASS = 44;

const degrees = (n: number): number => n / RAD;
/** The same direction, as near as possible to another angle. */
const near = (angle: number, to: number): number => angle + 360 * Math.round((to - angle) / 360);

/** Where a seat is around the trunk. */
const around = (stop: number): number => {
  const { seat } = NUMBERS.stops[stop]!, { x, y } = trunkAt(seat[2]);
  return degrees(Math.atan2(seat[1] - y, seat[0] - x));
};
/** How Tip is turned on his seat: to the camera, a little to its left. */
function heading(stop: number): number {
  const { seat, turn } = NUMBERS.stops[stop]!, d = sub(view(stop, 1.5).eye, seat);
  return degrees(Math.atan2(d[1], d[0])) + 90 - turn;
}
/** His seats, with angles that carry on from one to the next. */
const SEATS = NUMBERS.stops.map(({ seat }, i) => ({ seat, angle: around(i), yaw: heading(i) }));
const LEGS = WAYS.map(({ from, to, turns }, i) => {
  const a = SEATS[i]!, b = SEATS[i + 1]!, last = near(b.angle, a.angle) + 360 * turns;
  return { a, b, angles: [a.angle, a.angle + from, last + to, last] as const };
});

/** Tip in the world. */
export interface Way {
  /** Where his feet are. */
  at: V3;
  /** Turn about his own upright, in degrees, and which way up is for him. */
  yaw: number; up: V3;
  /** 1 while he holds on to the bark, 0 on a seat. */
  grip: number;
  /** The height at which he holds on, or would without the hop. It only ever goes one way. */
  held: number;
}

/** A place on the bark: angle and height. `low` and `high`: how much he uses the seats at its two ends, 0 to 1. */
function bark(i: number, u: number, low: number, high: number): { angle: number; z: number } {
  const leg = LEGS[i]!, [from, q, on, to] = leg.angles, z0 = leg.a.seat[2], z1 = leg.b.seat[2], by = to + past(i + 1);
  const p = mix(from + past(i), from, low), r = mix(by, on, high), s = mix(by, to, high);
  const angle = p + (q - p) * smooth(0, 0.34, u) + (r - q) * smooth(0.12, 0.84, u) + (s - r) * smooth(0.78, 0.96, u);
  return { angle, z: mix(z0 + 0.20 - 0.10 * low, z1 + 0.20 + 0.10 * high, smooth(0.02, 0.90, u) * 0.4 + clamp((u - 0.04) / 0.82, 0, 1) * 0.6) };
}

/**
 * How far a hop between a seat and the bark is, 0 on the seat. His spring comes to rest ever more slowly, so equal
 * steps of the hop are equal shares of what is left of the way. They take equal times, and he falls instead of sinking.
 */
const hopAt = (left: number, reach: number): number => clamp(Math.log(Math.max(left, SEATED) / SEATED) / Math.log(reach / SEATED), 0, 1);

/** `rests`: for each seat 1 where he sits down and 0 where he only comes by. In between is for a change of mind on the way. */
export function wayAt(place: number, rests?: ArrayLike<number>): Way {
  const s = clamp(place, 0, LAST), i = Math.min(Math.floor(s), LAST - 1), u = s - i, leg = LEGS[i]!, low = rests?.[i] ?? 1, high = rests?.[i + 1] ?? 1;
  const air = Math.min(mix(1, hopAt(u, OFF), low), mix(1, hopAt(1 - u, 1 - ON), high)), grip = smooth(0, 1, air), { angle, z } = bark(i, u, low, high), t = trunkAt(z), seat = u < 0.5 ? leg.a : leg.b;
  const dir: V3 = [Math.cos(angle * RAD), Math.sin(angle * RAD), 0], along: V3 = [-dir[1], dir[0], 0];
  // The rim of a hollow stands out from the trunk.
  const rim = 0.26 * Math.max(...[1, LAST].map((stop) => 1 - smooth(1.4, 2.4, Math.abs(z - NUMBERS.stops[stop]!.z - 1.0))));
  const held = add([t.x, t.y, z], dir, t.radius + CLEAR + rim);
  // He hops: off the seat and onto it, never through the edge of either, and away from the bark, so that his tail has room.
  const arc = air * (1 - air), hop = 1.4 * arc, out = 1.7 * arc;
  const at: V3 = [mix(seat.seat[0], held[0], grip) + dir[0] * out, mix(seat.seat[1], held[1], grip) + dir[1] * out, mix(seat.seat[2], held[2], grip) + hop];
  // Up is where the bark leads, and he leans into the way he runs.
  const e = 0.01, before = bark(i, Math.max(0, u - e), low, high), after = bark(i, Math.min(1, u + e), low, high);
  const run = Math.atan2((after.angle - before.angle) * RAD * (t.radius + CLEAR), Math.max(0.06, after.z - before.z)) * 0.6 * grip;
  const [below, above] = [trunkAt(z - 0.5), trunkAt(z + 0.5)], grain = unit([above.x - below.x, above.y - below.y, 1]);
  const up = unit(add([mix(0, grain[0], grip) * Math.cos(run), mix(0, grain[1], grip) * Math.cos(run), Math.cos(run)], along, Math.sin(run)));
  const climbing = angle - 90 - CLIMBING, sitting = near(seat.yaw, climbing);
  return { at, yaw: mix(sitting, climbing, grip), up, grip, held: z };
}

/** Three rows of four numbers that put Tip there. */
export function placeOf({ at, yaw, up }: Pick<Way, "at" | "yaw" | "up">, size = 1): number[] {
  // The shortest turn from upright to `up`, after the turn about himself.
  const w = cross(UP, up), c = up[2], h = 1 / (1 + Math.max(-0.99, c));
  const turned = (v: V3): V3 => add(add([v[0] * c, v[1] * c, v[2] * c], cross(w, v)), w, (w[0] * v[0] + w[1] * v[1] + w[2] * v[2]) * h);
  const [cy, sy] = [Math.cos(yaw * RAD), Math.sin(yaw * RAD)], x = turned([cy, sy, 0]), y = turned([-sy, cy, 0]);
  return [0, 1, 2].flatMap((r) => [x[r]! * size, y[r]! * size, up[r]! * size, at[r]!]);
}
