import { add, clamp, dot, mix, RAD, sub, unit, type V3 } from "../space.ts";
import type { Trunk } from "./limbs.ts";
import { INDEX } from "./pose.ts";
import { type Affine, apply, TAIL_ROOT } from "./skeleton.ts";

/*
 * Tip's tail while he climbs or flies: four points on a string that hangs on him. Each one wants to lie to the one before it as in
 * the shape he gives his tail, and has its own weight, so that every move of his runs down to the tip a little later.
 */

/** How fast each part comes back into shape, in radians a second, the tip last, and how much of its swing it loses meanwhile. */
const STIFF = [24, 19, 15.5, 13] as const, CALM = 0.42;
/** On his way to a seat and on it he carries it himself: so much firmer, hardly any swing, and this share of his own turns at once. */
const FIRM = { stiff: 1.7, calm: 0.85, turns: 0.8 }, LOOSE = { stiff: 1, calm: CALM, turns: 0 };
/** The air holds it back: so much of its speed, each second. */
const AIR = 2.6;
/** No part moves faster than this beside him, in units a second, and how far one part bends from the one before it, as a cosine, if its shape does not bend further. */
const FASTEST = 9, BENDS = Math.cos(48 * RAD);
/** Its length and its roll change to those of a new shape by so much each second. */
const GROWS = 9, ROLLS = 7;
/** From its middle to its fur, and how deep it may sink into the wood on a seat. */
const THICK = 0.2, SINKS = 0.1;

const long = (v: V3): number => Math.hypot(v[0], v[1], v[2]);
/** Turns a direction towards another one until the cosine between both is no less than `least`. */
function near(way: V3, to: V3, least: number): V3 {
  const c = dot(way, to);
  if (c >= least) return way;
  const beside = unit(add(way, to, -c));
  return add([to[0] * least, to[1] * least, to[2] * least], beside, Math.sqrt(1 - least * least));
}

const POINTS = (["t1", "t2", "t3", "t4"] as const).map((part) => [INDEX[`${part}x`], INDEX[`${part}y`], INDEX[`${part}z`]] as const);
/** How deep a point is in what he keeps out of, less than nothing outside of it, and the way straight out. */
export type Wood = (at: V3) => { deep: number; out: V3 };
const AIR_ONLY: Wood = () => ({ deep: -Infinity, out: [0, 0, 0] });

/** The four points of the tail of a pose. */
const pointsOf = (pose: ArrayLike<number>): V3[] => POINTS.map(([x, y, z]) => [pose[x]!, pose[y]!, pose[z]!]);
/** How far each point of a tail that lies there is from the wood, and no further than its fur needs. */
export const liesOff = (wood: Wood, pose: ArrayLike<number>, out: Affine): number[] => pointsOf(pose).map((p) => Math.min(THICK, -wood(apply(out, p)).deep));

export class Tail {
  /** In the world, its root first. */
  #at: V3[];
  /** The same on himself. */
  #own: V3[];
  #speed: V3[];
  #longs: number[];
  /** How deep each part is in the wood. */
  #deep = [Infinity, Infinity, Infinity, Infinity];
  #free = 0;
  #roll = 0;

  /** It begins as it is in a pose. `out`: from him into the world. */
  constructor(pose: ArrayLike<number>, out: Affine) {
    const own = (this.#own = [TAIL_ROOT, ...pointsOf(pose)]);
    this.#at = own.map((p) => apply(out, p));
    this.#speed = own.map((): V3 => [0, 0, 0]);
    this.#longs = own.slice(1).map((p, i) => long(sub(p, own[i]!)));
  }

  /** Where its parts are in the world. */
  get at(): readonly V3[] { return this.#at; }

  /** One step of so many seconds from where it was to how it lies in the pose `like`. `pose` then has it where it is. `wood`: what it keeps out of, if there is anything. `lies`: on his way to a seat and on it he carries it, and there each part may come as near to the wood as it lies in the end, or null. */
  step(dt: number, pose: Float64Array, { out: from, home }: Trunk, like: ArrayLike<number>, wood: Wood = AIR_ONLY, lies: readonly number[] | null = null): void {
    const { stiff, calm, turns } = lies ? FIRM : LOOSE;
    const at = this.#at, speed = this.#speed, own = [TAIL_ROOT, ...pointsOf(like)], root = apply(from, TAIL_ROOT);
    speed[0] = sub(root, at[0]!).map((n) => n / dt) as unknown as V3;
    at[0] = root;
    let before = unit(sub(apply(from, own[1]!), root)), bent = before;
    for (let i = 1; i < own.length; i++) {
      const wish = sub(apply(from, own[i]!), apply(from, own[i - 1]!)), was = add(at[i]!, sub(apply(from, this.#own[i]!), at[i]!), turns), k = STIFF[i - 1]! * stiff, v = speed[i]!, along = speed[i - 1]!;
      const last = (this.#longs[i - 1] = mix(this.#longs[i - 1]!, long(sub(own[i]!, own[i - 1]!)), GROWS * dt));
      const pull = sub(add(at[i - 1]!, wish), was);
      let faster = v.map((n, c) => n + (k * k * pull[c]! - 2 * calm * k * (n - along[c]!) - AIR * n) * dt) as unknown as V3;
      const beside = sub(faster, speed[0]), over = long(beside) / FASTEST;
      if (over > 1) faster = add(speed[0], beside, 1 / over);
      // As long as it is, not folded, and out of the wood, but no faster than it moves.
      const way = near(unit(sub(add(was, faster, dt), at[i - 1]!)), before, Math.min(BENDS, dot(bent, unit(wish))));
      bent = unit(wish);
      const next = add(at[i - 1]!, way, last), { deep, out } = wood(next);
      // Whatever has come out of the wood does not sink back into it, also where it lies in it a little in the end.
      const push = clamp(deep + (lies ? Math.max(lies[i - 1]!, Math.min(-SINKS, -this.#deep[i - 1]!)) : THICK), 0, FASTEST * dt);
      at[i] = add(next, out, push);
      this.#deep[i - 1] = deep - push;
      before = unit(sub(at[i]!, at[i - 1]!));
      speed[i] = sub(at[i]!, was).map((n) => n / dt) as unknown as V3;
    }
    this.#own = at.map((p) => apply(home, p));
    POINTS.forEach((slots, i) => this.#own[i + 1]!.forEach((n, k) => { pose[slots[k]!] = n; }));
    pose[INDEX.tfree] = this.#free = mix(this.#free, like[INDEX.tfree]!, ROLLS * dt);
    pose[INDEX.troll] = this.#roll = mix(this.#roll, like[INDEX.troll]!, ROLLS * dt);
  }
}
