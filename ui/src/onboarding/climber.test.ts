import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { barkOf } from "../shared/forest/bark.ts";
import { axesOf, LAST, NUMBERS, PLACES, project, RAD, SEATS, type V3, view } from "../shared/forest/index.ts";
import { trunkAt } from "../shared/forest/numbers.ts";
import { readForest } from "../shared/forest/read.ts";
import { Tip } from "../shared/tip/index.ts";
import { bend, elbowOf, HIP, isHand, jointOf, LIMBS, SHOULDER, strain, touchOf, trunkOf } from "../shared/tip/limbs.ts";
import { readModel } from "../shared/tip/model.ts";
import { INDEX, type Param, PARAMS, poseOf } from "../shared/tip/pose.ts";
import { apply, Skeleton } from "../shared/tip/skeleton.ts";
import type { Step } from "./climber.ts";
import { Travel } from "./travel.ts";

const read = (path: string): ArrayBuffer => { const file = readFileSync(path); return file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer; };
const pieces = readForest(read("../assets/forest/export/forest.glb")), bark = barkOf(pieces);
const far = (a: V3, b: V3): number => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
/** How high Tip is. */
const TALL = 2;

/** From a point to the bark below it, out from the middle of the trunk. */
const above = ([x, y, z]: V3): number => { const t = trunkAt(z); return Math.hypot(x - t.x, y - t.y) - bark(Math.atan2(y - t.y, x - t.x) / RAD, z); };

interface Picture { t: number; travel: Travel; pose: Float64Array; at: V3; up: V3; touches: V3[]; strains: number[]; holds: Travel["climber"]["holds"]; steps: Step[] }
/** Plays a climb picture by picture. `clicks`: new goals on the way, by seconds. */
function climb(from: number, to: number, see: (now: Picture) => void, { rate = 120, aspect = 1.5, clicks = {} as Record<number, number> } = {}): { travel: Travel; time: number; steps: [number, Step][] } {
  const travel = new Travel(from), tip = new Tip(document.createElement("div"), { size: 96, reducedMotion: false }), steps: [number, Step][] = [], later = Object.entries(clicks).map(([at, goal]) => [Number(at), goal] as const).sort((a, b) => a[0] - b[0]);
  Object.assign(travel, { bark, aspect });
  tip.settle();
  travel.to(to);
  let t = 0;
  for (; t < 20; ) {
    t += 1 / rate;
    while (later.length && later[0]![0] <= t) travel.to(later.shift()![1]);
    const moving = travel.step(1 / rate);
    if (moving.tip) {
      tip.lead(1 / rate, travel.aim(), (pose) => {
        travel.hold(pose);
        const now = travel.steps();
        for (const step of now) steps.push([t, step]);
        const trunk = trunkOf(pose, travel.place), own = LIMBS.map((limb) => touchOf(pose, limb));
        see({ t, travel, pose, at: travel.body.at, up: axesOf(travel.body.turn)[2], touches: own.map(({ at }) => apply(trunk.out, at)), strains: own.map((touch, i) => strain(LIMBS[i]!, trunk, touch)), holds: travel.climber.holds, steps: now });
      });
    } else if (!moving.camera && !later.length) break;
  }
  tip.destroy();
  return { travel, time: t, steps };
}
const NEIGHBOURS = PLACES.slice(1).flatMap((place, i) => [[PLACES[i]!, place], [place, PLACES[i]!]] as const);
const WAYS = PLACES.flatMap((from) => PLACES.filter((to) => to !== from).map((to) => [from, to] as const));
/** Clicks in the middle of everything: turning round, further on, back where he came from, twice at once. */
const MINDS: Record<number, number>[] = [{ 0.1: 0 }, { 0.2: 5, 0.3: 2 }, { 0.45: 0 }, { 0.8: 0 }, { 0.95: 5, 1.1: 2, 1.3: 6 }, { 1.4: 3, 1.42: 0 }, { 1.7: 0, 2.1: 4 }, { 2.05: 2 }, { 2.3: 6, 2.9: 0 }];

/** Every triangle of bark that crosses a height, cut there, for a look at the shapes themselves. */
function drawn(angle: number, z: number): number {
  const { x, y } = trunkAt(z), dx = Math.cos(angle * RAD), dy = Math.sin(angle * RAD);
  let out = 0;
  for (const { kind, low, high, geometry } of pieces) {
    if (kind !== "bark" || z < low || z > high) continue;
    const at = geometry.getAttribute("position"), corners = geometry.index!.array;
    for (let t = 0; t < corners.length; t += 3) {
      const tri = [0, 1, 2].map((k): V3 => { const i = corners[t + k]!; return [at.getX(i) - x, at.getY(i) - y, at.getZ(i) - z]; }), cut: [number, number][] = [];
      if (tri.every((p) => p[2] > 0) || tri.every((p) => p[2] <= 0)) continue;
      tri.forEach((p, k) => { const q = tri[(k + 1) % 3]!; if (p[2] > 0 !== q[2] > 0) { const s = p[2] / (p[2] - q[2]); cut.push([p[0] + (q[0] - p[0]) * s, p[1] + (q[1] - p[1]) * s]); } });
      const [[ax, ay], [bx, by]] = cut as [[number, number], [number, number]], a = dx * ay - dy * ax, b = dx * by - dy * bx;
      if (a > 0 === b > 0) continue;
      const s = a / (a - b);
      out = Math.max(out, (ax + (bx - ax) * s) * dx + (ay + (by - ay) * s) * dy);
    }
  }
  return out;
}
const onSeat = (at: V3): boolean => NUMBERS.stops.some(({ seat }) => far(seat, at) < 0.75);

describe("arms and legs", () => {
  const { joints } = readModel(read("src/shared/tip/tip.glb"));
  it("begin where those of the model begin", () => {
    for (const [name, at] of [["armU.L", SHOULDER], ["leg.L", HIP]] as const) {
      const { bind } = joints.find((joint) => joint.name === name)!;
      expect(far([bind[3]!, bind[7]!, bind[11]!], at)).toBeLessThan(0.01);
    }
  });
  it("touch what they are told to, and only point to what is too far", () => {
    const pose = Float64Array.from(PARAMS, (name) => poseOf("resting")[name]), trunk = trunkOf(pose, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0]);
    for (const limb of LIMBS) {
      const s = limb % 2 ? -1 : 1, near = { at: [0.5 * s, -0.5, limb < 2 ? 1.1 : 0.35] as V3, along: [0.2 * s, 0, 0.98] as V3, back: [0, 1, 0] as V3 };
      bend(pose, limb, trunk, near);
      expect(far(touchOf(pose, limb).at, near.at)).toBeLessThan(1e-3);
      expect(touchOf(pose, limb).back[1]).toBeCloseTo(1);
      bend(pose, limb, trunk, { ...near, at: [0.5 * s, -0.5, 9] });
      expect(strain(limb, trunk, touchOf(pose, limb))).toBeCloseTo(1);
    }
  });
});

describe("Tip on the bark", () => {
  it("holds on: what is planted does not move, lies on the bark, and pulls no limb longer than it is", () => {
    const grips = new Map<string, V3>();
    let slips = 0, pulls = 0;
    for (const [from, to] of WAYS) for (const clicks of [{}, ...(from === 2 ? MINDS : [])]) {
      const planted: { on: unknown; at: V3 }[] = [];
      climb(from, to, ({ holds, touches, strains }) => LIMBS.forEach((limb) => {
        const on = holds[limb];
        if (!on) return void delete planted[limb];
        if (planted[limb]?.on !== on) planted[limb] = { on, at: touches[limb]! };
        slips = Math.max(slips, far(planted[limb]!.at, touches[limb]!));
        pulls = Math.max(pulls, strains[limb]!);
        if (!onSeat(touches[limb]!)) grips.set(touches[limb]!.map((n) => n.toFixed(2)).join(), touches[limb]!);
      }), { clicks });
    }
    expect(slips).toBeLessThan(0.01 * TALL);
    expect(pulls).toBeLessThan(1.001);
    expect(grips.size).toBeGreaterThan(400);
    for (const [, [x, y, z]] of [...grips].filter((_, i) => i % 12 === 0)) {
      const t = trunkAt(z), angle = Math.atan2(y - t.y, x - t.x) / RAD, bark = drawn(angle, z);
      // The far side of the trunk is not drawn, because nobody ever sees it.
      if (bark === 0) expect(Math.abs(angle + 90)).toBeGreaterThan(55);
      else expect(Math.abs(Math.hypot(x - t.x, y - t.y) - bark)).toBeLessThan(0.02 * TALL);
    }
  });

  it("is in the air only for moments, and close to the bark, but never in it", () => {
    for (const [from, to] of WAYS) {
      const short = Math.abs(from - to) === 1;
      let pictures = 0, loose = 0, air = 0;
      climb(from, to, ({ travel, holds, pose, at }) => {
        if (SEATS.some((seat) => far(seat.at, at) < 1.3)) return;
        const own = (name: string): number => pose[INDEX[name as Param]]!, { out } = trunkOf(pose, travel.place);
        const free = holds.every((on) => !on);
        pictures++;
        if (free) loose++;
        air = free ? air + 1 : 0;
        expect(air).toBeLessThan((short ? 0.2 : 0.27) * 120);
        expect(above(at)).toBeGreaterThan(0.3);
        expect(Math.min(above(at), Math.hypot(at[0] - trunkAt(at[2]).x, at[1] - trunkAt(at[2]).y) - trunkAt(at[2]).radius)).toBeLessThan(1.1);
        // His face may brush the bark with its fur. His body stays out of it.
        expect(above(apply(out, [0, 0.02, 0.38])) - 0.33).toBeGreaterThan(0);
        expect(above(apply(out, [own("hx"), own("hy") + 0.02, own("hz") + 0.05])) - 0.53).toBeGreaterThan(-0.2);
      });
      expect(loose / pictures).toBeLessThan(short ? 0.33 : 0.48);
    }
  });

  it("takes about two and a half seconds to the next stop, and never long", () => {
    const landing = ([from, to]: readonly [number, number]): number => { const { steps } = climb(from, to, () => {}); return steps.at(-1)![0]; };
    // The first stretch is twice as high as the others.
    for (const way of NEIGHBOURS) { expect(landing(way)).toBeGreaterThan(2); expect(landing(way)).toBeLessThan(way.includes(0) ? 2.9 : 2.6); }
    expect(landing([0, LAST])).toBeLessThan(6);
    expect(landing([LAST, 0])).toBeLessThan(6);
  });

  it("tells of a grip, a leaf and the landing when they happen", () => {
    const leaves = pieces.filter(({ kind }) => kind === "leaf" || kind === "foliage").flatMap(({ kind, geometry }) => { const at = geometry.getAttribute(kind === "leaf" ? "translation" : "position"); return Array.from({ length: at.count }, (_, i): V3 => [at.getX(i), at.getY(i), at.getZ(i)]); });
    for (const [from, to] of NEIGHBOURS) {
      let before: unknown[] = [];
      const { steps } = climb(from, to, ({ steps: now, holds, touches, pose, travel }) => {
        const fresh = LIMBS.filter((limb) => holds[limb] && holds[limb] !== before[limb]);
        if (now.includes("reach")) expect(fresh.some((limb) => limb < 2)).toBe(true);
        if (now.includes("landed")) for (const limb of fresh) expect(onSeat(touches[limb]!)).toBe(true);
        if (now.includes("leaf")) {
          const tip = apply(trunkOf(pose, travel.place).out, [pose[INDEX.t4x]!, pose[INDEX.t4y]!, pose[INDEX.t4z]!]);
          expect(Math.min(...leaves.map((leaf) => Math.min(far(leaf, tip), far(leaf, touches[0]!), far(leaf, touches[1]!))))).toBeLessThan(0.45);
        }
        before = holds;
      });
      const names = steps.map(([, step]) => step);
      expect(names.filter((step) => step === "landed")).toEqual([names.at(-1)]);
      expect(names.filter((step) => step === "reach").length).toBeGreaterThan(6);
      expect(names.filter((step) => step === "leaf").length).toBe(from === 2 || from === 3 ? 1 : 0);
    }
  });

  it("shows his face once on every way up and on the longer ways down, and holds on meanwhile", () => {
    for (const [from, to] of WAYS) {
      let looks = 0, turned = 0, before = false;
      climb(from, to, ({ pose, travel, holds }) => {
        const now = !travel.there && Math.abs(pose[INDEX.look]!) > 85;
        if (now) { turned++; expect(holds.filter(Boolean).length).toBeGreaterThan(1); }
        if (now && !before) looks++;
        before = now;
      });
      const shows = to > from || Math.abs(SEATS[to]!.at[2] - SEATS[from]!.at[2]) > 9;
      expect(looks).toBe(shows ? 1 : 0);
      if (shows) expect(turned / 120).toBeGreaterThan(Math.abs(to - from) > 3 ? 0.5 : 0.12);
    }
  });

  it("keeps his arms out of his face while he shows it", () => {
    for (const [from, to] of WAYS) climb(from, to, ({ pose, travel }) => {
      if (travel.there || Math.abs(pose[INDEX.look]!) < 80) return;
      const head: V3 = [pose[INDEX.hx]!, pose[INDEX.hy]! + 0.02, pose[INDEX.hz]! + 0.05], look = pose[INDEX.look]! * RAD, face: V3 = [Math.sin(look), -Math.cos(look), 0];
      for (const limb of LIMBS.filter(isHand)) {
        const touch = touchOf(pose, limb), wrist = jointOf(limb, touch), elbow = elbowOf(pose, limb);
        for (const [x, y, z] of [touch.at, wrist, elbow.map((n, i) => (n + wrist[i]!) / 2) as unknown as V3]) {
          const way: V3 = [x - head[0], y - head[1], z - head[2]];
          if (way[0] * face[0] + way[1] * face[1] > 0) expect(Math.hypot(...way)).toBeGreaterThan(0.65);
        }
      }
    });
  });

  it("keeps a mitt that is free out of the trunk", () => {
    for (const [from, to] of WAYS) climb(from, to, ({ travel, touches, holds }) => {
      // The far side of a bough is no part of the trunk.
      for (const limb of LIMBS.filter(isHand)) if (!travel.there && !holds[limb]) { const [x, y, z] = touches[limb]!, t = trunkAt(z); expect(Math.hypot(x - t.x, y - t.y) - Math.min(t.radius, bark(Math.atan2(y - t.y, x - t.x) / RAD, z))).toBeGreaterThan(-0.01); }
    });
  });

  it("dives over forwards, head first, and never rolls back", () => {
    for (const [from, to] of WAYS) if (to < from) {
      let last = 1, leaps = false;
      climb(from, to, ({ travel, up, at }) => {
        const [, back] = axesOf(travel.body.turn), seat = SEATS[from]!;
        if (up[2] < -0.7) leaps = true;
        if (leaps) return;
        // On the way from upright to upside down his back turns up to the sky and not his belly.
        expect(up[2]).toBeLessThan(last + 0.01);
        if (up[2] < 0.7) expect(back[2]).toBeGreaterThan(0.3);
        if (up[2] < 0.7) expect(far(at, seat.at)).toBeGreaterThan(0.2);
        last = up[2];
      });
      expect(leaps).toBe(true);
    }
  });

  it("never folds his tail", () => {
    const { joints } = readModel(read("src/shared/tip/tip.glb")), skeleton = new Skeleton(joints), tail = joints.flatMap(({ name }, i) => (name.startsWith("tail.") ? [i] : []));
    for (const clicks of [{}, { 1.3: 2 }] as Record<number, number>[]) for (const [from, to] of WAYS) climb(from, to, ({ pose, travel }) => {
      if (travel.there) return;
      skeleton.solve(pose);
      const across = tail.map((i): V3 => { const x = [0, 4, 8].map((r) => skeleton.bones[i * 12 + r]!), l = Math.hypot(...x); return [x[0]! / l, x[1]! / l, x[2]! / l]; });
      for (let i = 1; i < across.length; i++) expect(across[i]![0] * across[i - 1]![0] + across[i]![1] * across[i - 1]![1] + across[i]![2] * across[i - 1]![2]).toBeGreaterThan(0.5);
    }, { rate: 60, clicks });
  });
});

describe("the way", () => {
  it("keeps Tip inside the window on every way, in every window", () => {
    for (const aspect of [860 / 600, 1080 / 720, 1720 / 1080]) for (const [from, to] of WAYS) {
      const { travel } = climb(from, to, ({ travel: { camera }, at, up }) => {
        const p = project(view(camera, aspect), at), high = 1.15 * p.unit;
        // With his head down his feet and tail are above him, and may leave the picture for a moment.
        expect(p.y - (up[2] > 0 ? high : 0.9 * p.unit)).toBeGreaterThan(0);
        expect(p.y + (up[2] > 0 ? 0.8 * p.unit : high)).toBeLessThan(1);
        expect(p.x - 0.75 * p.unit).toBeGreaterThan(0);
        expect(p.x + 0.75 * p.unit).toBeLessThan(aspect);
      }, { rate: 60, aspect });
      expect(travel.camera).toBe(to);
      expect(travel.body).toEqual(SEATS[to]);
    }
  });

  it("is drawn whole, with all of his tail", () => {
    for (const clicks of [{}, { 1.3: 2 }] as Record<number, number>[]) for (const [from, to] of WAYS) climb(from, to, ({ travel, pose }) => {
      const seen = view(travel.camera, 1.5), { x, y, side } = travel.frame(seen), { out } = trunkOf(pose, travel.place), own = (name: string): number => pose[INDEX[name as Param]]!;
      const points: V3[] = [[own("hx"), own("hy"), own("hz") + 0.62], [own("hx") + 0.7, own("hy"), own("hz")], [own("hx") - 0.7, own("hy"), own("hz")], ...["t2", "t3", "t4"].map((t): V3 => [own(`${t}x`), own(`${t}y`), own(`${t}z`)]), ...LIMBS.map((limb) => touchOf(pose, limb).at)];
      // Fur, fingers and the end of the tail go on a little from there.
      for (const point of points) { const p = project(seen, apply(out, point)); expect(Math.max(Math.abs(p.x - x), Math.abs(p.y - y)) + 0.25 * p.unit).toBeLessThan(side / 2); }
    }, { rate: 60, clicks });
  });

  it("keeps him inside when he changes his mind", () => {
    for (const [from, to, back] of [[0, 2, 0], [2, 3, 2], [6, 5, 6], [5, 4, 5], [2, 0, 2], [0, 6, 0]] as const) for (let click = 0.1; click < 2.8; click += 0.15) climb(from, to, ({ travel: { camera }, at, up }) => {
      const p = project(view(camera, 1.5), at);
      expect(p.y - 0.85 * p.unit).toBeGreaterThan(0);
      expect(p.y + (up[2] > 0 ? 0.75 : 1.05) * p.unit).toBeLessThan(1);
    }, { rate: 60, clicks: { [click]: back } });
  });

  it("is never hidden behind the trunk", () => {
    for (const [from, to] of WAYS) climb(from, to, ({ at }) => { const t = trunkAt(at[2]); expect(at[1] - t.y).toBeLessThan(0.2); }, { rate: 60 });
  });

  it("can change anywhere without a jump, and arrives", () => {
    for (const clicks of MINDS) for (const [from, to] of [[2, 4], [0, LAST], [5, 2]] as const) {
      let last: V3 | null = null;
      const { travel } = climb(from, to, ({ at }) => { if (last) expect(far(at, last)).toBeLessThan(0.25); last = at; }, { clicks });
      expect(travel.body).toEqual(SEATS[travel.goal]);
      expect(travel.camera).toBe(travel.goal);
      expect(travel.goal).toBe(Object.entries(clicks).sort((a, b) => Number(a[0]) - Number(b[0])).at(-1)![1]);
    }
  });

  it("turns round at once wherever he is, up and down", () => {
    for (const [from, to, back] of [[0, 5, 0], [6, 2, 6], [2, 3, 2], [6, 5, 6], [4, 3, 4]] as const) for (let click = 0.4; click < 3; click += 0.07) {
      let turned = Infinity, last = 0, there = false;
      climb(from, to, ({ t, at, travel }) => {
        if (t < click) there ||= travel.there;
        else if (Math.sign(at[2] - last) === Math.sign(back - to)) turned = Math.min(turned, t);
        last = at[2];
      }, { clicks: { [click]: back } });
      // Also in the first leap and in the last hop, where he needs something to push off from.
      if (!there) expect(turned - click).toBeLessThan(0.36);
    }
  });

  it("comes to rest in the pose of the stop, without a jerk", () => {
    for (const [from, to] of NEIGHBOURS) {
      let last: Float64Array | null = null;
      const { travel } = climb(from, to, ({ pose }) => { last = pose.slice(); });
      expect(travel.step(1 / 120)).toEqual({ tip: false, camera: false });
      // His feet are where they belong before he is let go.
      const left = touchOf(last!, 2).at;
      expect(Math.hypot(left[0] - 0.25, left[1] + 0.35)).toBeLessThan(0.12);
      expect(Math.abs(last![INDEX.squash]!)).toBeLessThan(0.2);
    }
  });
});
