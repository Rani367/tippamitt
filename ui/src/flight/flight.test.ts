import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { STANCES } from "../onboarding/stances.ts";
import { axesOf, placeOf, project, SEATS, sub, type V3, view } from "../shared/forest/index.ts";
import type { Light } from "../shared/tip/light.ts";
import { Tip } from "../shared/tip/index.ts";
import { geometry } from "../shared/tip/body.ts";
import { readModel } from "../shared/tip/model.ts";
import { Outline } from "../shared/tip/outline.ts";
import { LIMBS, strain, touchOf, trunkOf } from "../shared/tip/limbs.ts";
import { INDEX, PARAMS } from "../shared/tip/pose.ts";
import { type Affine, apply, Skeleton } from "../shared/tip/skeleton.ts";
import { WAIST } from "../shared/space.ts";
import { Flight, FLIGHT, LANDS, OFF, OVER, type Seen, type Start, type Way } from "./flight.ts";

const dark = { at: [0, -1, 0] as V3, colour: [0, 0, 0] as V3 }, light: Light = { key: dark, rim: dark, lamp: dark, fill: dark, sun: dark, under: [0, 0, 0], over: [0, 0, 0] };
interface Place { name: string; w: number; h: number; way: Way }
const place = (name: string, [width, height]: [number, number], [x, y, w, h]: [number, number, number, number], hasNotch = true): Place => ({ name, w, h, way: { width, height, window: { x, y, width: w }, notch: { x: width / 2, width: hasNotch ? 185 : 150, height: hasNotch ? 32 : 0 } } });
const USUAL = place("in the middle", [1512, 982], [216, 131, 1080, 720]);
const PLACES: Place[] = [
  USUAL, place("full screen", [1512, 982], [0, 0, 1512, 982]), place("small, far down on a large display without a notch", [2560, 1440], [60, 800, 860, 600], false), place("half off the right edge", [1512, 982], [900, 300, 1080, 720]),
  place("half off the left edge", [1440, 900], [-300, 120, 900, 640], false), place("right below the menu bar", [1512, 982], [300, 32, 860, 600]), place("right under the notch", [1512, 982], [130, 200, 860, 600]),
];

/** The usual window in the middle of other displays of Macs. */
const OTHERS = ([[1440, 900], [1470, 956], [1728, 1117], [1920, 1080], [2560, 1440]] as const).map(([width, height]) => place(`${width} points wide`, [width, height], [(width - 1080) / 2, (height - 720) / 2, 1080, 720]));

const file = readFileSync("src/shared/tip/tip.glb"), model = readModel(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer);
const SHAPES = { joints: model.joints, solid: geometry(model.solid), fur: geometry(model.fur) };

/** Tip as he sits at the last stop, and all that the tour says of him. */
function sits({ w, h }: Place): { start: Start; tip: Tip } {
  const tip = new Tip(document.createElement("div"), { size: 96, reducedMotion: false }), seen = view(6, w / h), { at, turn } = SEATS[6]!, spot = project(seen, at), d = sub(at, seen.eye), far = d[1];
  tip.setStance(STANCES[5]!.pose!);
  tip.settle();
  return { tip, start: { x: spot.x * h, y: spot.y * h, unit: spot.unit * h, far, beside: [d[0] / far, d[2] / far], turn, light, state: tip.state } };
}

/** A place on the display, and how far away it is. */
interface Spot { x: number; y: number; deep: number }
interface Picture { t: number; seen: Seen; pose: Float64Array; mitts: Spot[]; feet: Spot[]; head: Spot; face: Spot; strains: number[]; lip: number; hole: { width: number; height: number } }
/** Where something that is so far beside the middle of him is drawn. */
function onDisplay({ x, y, unit, far, beside }: Seen, [right, into, up]: V3): Spot {
  const [bx, bz] = beside.map((n) => n * far) as [number, number], k = far / (far + into);
  return { x: x + ((bx + right) * k - bx) * unit, y: y - ((bz + up) * k - bz) * unit, deep: far + into };
}
/** Plays it, one picture after the other, `rate` a second or as long as each one takes. */
function fly(at: Place, rate: number | (() => number) = 120, first = 0): Picture[] {
  const { start, tip } = sits(at), flight = new Flight(start, at.way), pictures: Picture[] = [];
  let pose = new Float64Array(PARAMS.length);
  const led: Parameters<Flight["to"]>[1] = { lead: (...step) => tip.lead(...step), show: (share, hold) => tip.show(share, (now) => { hold(now); pose = now.slice(); }) };
  for (let t = first; ; t += typeof rate === "number" ? 1 / rate : rate()) {
    flight.to(t, led);
    const { seen, body } = flight, trunk = trunkOf(pose, placeOf(body) as Affine), touches = LIMBS.map((limb) => touchOf(pose, limb));
    const spot = (p: V3): Spot => onDisplay(seen, sub(p, body.at));
    const n = (name: (typeof PARAMS)[number]): number => pose[PARAMS.indexOf(name)]!, look = (n("look") + 17 * n("gazeX")) * Math.PI / 180, on = (limb: number): Spot => spot(apply(trunk.out, touches[limb]!.at));
    pictures.push({ t, seen, pose, mitts: [on(0), on(1)], feet: [on(2), on(3)], head: spot(apply(trunk.out, [n("hx"), n("hy"), n("hz")])), face: spot(apply(trunk.out, [n("hx") + 0.45 * Math.sin(look), n("hy") - 0.45 * Math.cos(look), n("hz")])), strains: LIMBS.map((limb) => strain(limb, trunk, touches[limb]!)), lip: flight.hole.height, hole: flight.hole });
    if (flight.over) break;
  }
  tip.destroy();
  return pictures;
}
const near = (pictures: Picture[], t: number): Picture => pictures.reduce((a, b) => (Math.abs(b.t - t) < Math.abs(a.t - t) ? b : a));
/** Between two turns, in degrees. */
const angle = (a: Seen, b: Seen): number => 2 * Math.acos(Math.min(1, Math.abs(a.turn.reduce((sum, n, i) => sum + n * b.turn[i]!, 0)))) * 180 / Math.PI;

describe("the hand-over from the window to the display", () => {
  it("begins exactly where he sits: place, size, turn, view and pose", () => {
    for (const at of PLACES) {
      const { start, tip } = sits(at), [{ seen, pose }] = fly(at) as [Picture];
      expect([seen.x, seen.y, seen.unit, seen.far]).toEqual([start.x + at.way.window.x, start.y + at.way.window.y, start.unit, start.far].map((n) => expect.closeTo(n, 6)));
      expect(seen.beside).toEqual(start.beside.map((n) => expect.closeTo(n, 9)));
      expect(angle(seen, { ...seen, turn: start.turn })).toBeLessThan(1e-3);
      expect(seen.home).toBe(0);
      expect(Math.max(...pose.map((n, i) => Math.abs(n - start.state.value[i]!)))).toBeLessThan(1e-9);
      tip.destroy();
    }
  });
  it("shows the same picture at the same moment to whoever begins later", () => {
    const tour = fly(USUAL), layer = fly(USUAL, 120, 7 / 120);
    for (const [i, late] of layer.entries()) {
      const same = tour[i + 7]!;
      if (!same) break;
      expect(late.t).toBeCloseTo(same.t, 9);
      expect(Math.hypot(late.seen.x - same.seen.x, late.seen.y - same.seen.y)).toBeLessThan(1e-6);
      expect(Math.max(...late.pose.map((n, k) => Math.abs(n - same.pose[k]!)))).toBeLessThan(1e-6);
    }
  });
  it("stays on his feet until he pushes off, so that nobody can miss the moment", () => {
    for (const { t, seen } of fly(USUAL)) if (t < OFF - 0.08) expect(Math.hypot(seen.x - fly0.x, seen.y - fly0.y)).toBeLessThan(0.01);
  });
});
const fly0 = fly(USUAL)[0]!.seen;

describe("the leap", () => {
  it("comes from his legs: his feet stay on the rim while he rises, until they are long", () => {
    for (const at of PLACES) {
      const all = fly(at), foot = near(all, 0.7).feet[0]!, unit = all[0]!.seen.unit, stays = all.filter(({ t, feet }) => t > 0.65 && Math.hypot(feet[0]!.x - foot.x, feet[0]!.y - foot.y) < 0.02 * unit), last = stays.at(-1)!;
      expect(last.t, at.name).toBeGreaterThan(OFF + 0.03);
      expect(all[0]!.seen.y - last.seen.y).toBeGreaterThan(0.12 * unit);
      expect(last.strains[2]!).toBeGreaterThan(0.75);
    }
  });
});

describe("the flight", () => {
  it("is the same at every pace of the pictures", () => {
    const whole = fly(USUAL, 240);
    let seed = 7;
    const uneven = (): number => { seed = (seed * 16807) % 2147483647; return 0.004 + 0.05 * (seed / 2147483647) ** 3; };
    for (const rate of [30, 60, 75, 120, uneven]) for (const { t, seen, pose } of fly(USUAL, rate)) {
      // Two pictures of the finest one enclose each moment.
      const i = Math.min(whole.length - 2, Math.floor(t * 240)), [a, b] = [whole[i]!, whole[i + 1]!], k = Math.min(1, t * 240 - i), mix = (p: number, q: number): number => p + (q - p) * k;
      expect(Math.hypot(seen.x - mix(a.seen.x, b.seen.x), seen.y - mix(a.seen.y, b.seen.y))).toBeLessThan(0.15);
      expect(angle(seen, k < 0.5 ? a.seen : b.seen)).toBeLessThan(2);
      expect(Math.max(...pose.map((n, j) => Math.abs(n - mix(a.pose[j]!, b.pose[j]!))))).toBeLessThan(0.6);
    }
  });
  it("takes no longer to work out after the Mac has slept in the middle of it", () => {
    const { start, tip } = sits(USUAL), flight = new Flight(start, USUAL.way);
    let steps = 0;
    const led: Parameters<Flight["to"]>[1] = { lead: (...step) => { steps++; tip.lead(...step); }, show: (...now) => tip.show(...now) };
    flight.to(1.5, led);
    flight.to(8 * 3600, led);
    expect(flight.over).toBe(true);
    expect(steps).toBeLessThanOrEqual(OVER * 120 + 1);
    tip.destroy();
  });
  it("never jumps, neither in place, size and turn nor in speed", () => {
    for (const at of PLACES) {
      const all = fly(at), wide = at.way.width / 1512;
      let before = { x: 0, y: 0 };
      all.slice(1).forEach(({ t, seen }, i) => {
        const last = all[i]!.seen, step = { x: seen.x - last.x, y: seen.y - last.y };
        // 120 pictures a second: at most 18 points from one to the next on a usual display, and the speed changes softly,
        // a little less so when his mitts catch the lip.
        const catches = Math.abs(t - LANDS) < 0.02 ? 1.6 : 1;
        expect(Math.hypot(step.x, step.y), `${at.name}, ${t}`).toBeLessThan(18 * wide);
        expect(Math.hypot(step.x - before.x, step.y - before.y), `${at.name}, ${t}`).toBeLessThan(2.2 * wide * catches);
        expect(Math.abs(Math.log(seen.unit / last.unit))).toBeLessThan(0.035);
        expect(angle(seen, last), `${at.name}, ${t}`).toBeLessThan(9);
        before = step;
      });
    }
  });
  it("rises all the way, and never falls", () => {
    for (const at of PLACES) {
      const way = fly(at).filter(({ t }) => t > OFF && t < LANDS);
      way.slice(1).forEach(({ t, seen }, i) => expect(seen.y, `${at.name}, ${t}`).toBeLessThan(way[i]!.seen.y + 0.02));
    }
  });
  it("is large when he is near, small at home, and always on the display once he has reached it", () => {
    for (const at of PLACES) {
      const all = fly(at), start = all[0]!.seen, sizes = all.map(({ seen }) => seen.unit / start.unit), most = Math.max(...sizes);
      expect(most, at.name).toBeGreaterThan(1.4);
      expect(most).toBeLessThan(1.9);
      expect(near(all, LANDS).seen.unit).toBeCloseTo(84 / 2.2, 1);
      for (const { t, seen } of all) if (t > OFF + 0.6 && t < LANDS) {
        expect(seen.x - 0.6 * seen.unit, `${at.name}, ${t}`).toBeGreaterThan(0);
        expect(seen.x + 0.6 * seen.unit, `${at.name}, ${t}`).toBeLessThan(at.way.width);
        expect(seen.y - 0.6 * seen.unit, `${at.name}, ${t}`).toBeGreaterThan(0);
      }
    }
  });
  it("keeps all of him on the display while he is at his nearest, mitts and all", () => {
    const skeleton = new Skeleton(SHAPES.joints), { position, joint, weight } = SHAPES.solid.attributes, p = position!, points: { at: V3; bones: [number, number][] }[] = [];
    for (let i = 0; i < p.count; i += 7) points.push({ at: [p.getX(i), p.getY(i), p.getZ(i)], bones: [0, 1, 2, 3].map((n) => [joint!.getComponent(i, n) * 12, weight!.getComponent(i, n)]) });
    for (const at of [...PLACES, ...OTHERS]) for (const { t, seen, pose } of fly(at, 60)) if (t > OFF + 0.45 && t < OFF + 1) {
      skeleton.solve(pose);
      const [x, y, z] = axesOf(seen.turn), m = skeleton.bones;
      let [left, right] = [Infinity, -Infinity];
      for (const { at: [a, b, c], bones } of points) {
        const own = [0, 4, 8].map((row) => bones.reduce((sum, [bone, w]) => sum + w * (m[bone + row]! * a + m[bone + row + 1]! * b + m[bone + row + 2]! * c + m[bone + row + 3]!), 0)) as [number, number, number];
        own[2] -= WAIST;
        const now = onDisplay(seen, [0, 1, 2].map((k) => x[k]! * own[0] + y[k]! * own[1] + z[k]! * own[2]) as unknown as V3);
        [left, right] = [Math.min(left, now.x), Math.max(right, now.x)];
      }
      expect(left, `${at.name}, ${t}`).toBeGreaterThan(6);
      expect(right, `${at.name}, ${t}`).toBeLessThan(at.way.width - 6);
    }
  });
  it("shows him from the front, from the side and from behind", () => {
    const backs = fly(USUAL).filter(({ t }) => t > OFF && t < LANDS).map(({ seen }) => axesOf(seen.turn)[1][1]);
    expect(Math.max(...backs)).toBeGreaterThan(0.75);
    expect(backs.some((n) => Math.abs(n) < 0.1)).toBe(true);
    expect(Math.min(...backs)).toBeLessThan(-0.85);
  });
  it("carries his head and his chest over the edge of the window while he is large", () => {
    for (const at of PLACES) {
      const { way: { window, width } } = at, edges = [[1, window.x + window.width], [-1, window.x]] as const, all = fly(at), start = all[0]!.seen;
      const open = edges.filter(([side, edge]) => (side > 0 ? width - edge : edge) > 1.8 * start.unit && (edge - start.x) * side > 0);
      if (!open.length) continue;
      const large = all.filter(({ seen }) => seen.unit > 1.25 * start.unit), out = (picture: Picture): boolean => open.some(([side, edge]) => [0.15, 0.55].every((up) => (picture.seen.x + axesOf(picture.seen.turn)[2][0] * up * picture.seen.unit - edge) * side > 0));
      const outside = large.filter(out);
      expect(outside.length / 120, at.name).toBeGreaterThan(0.15);
    }
  });
  it("keeps his speed through the bend, with nothing before his face", () => {
    const all = fly(USUAL).filter(({ t }) => t > OFF + 0.2 && t < OFF + 1.4), backs = all.map(({ seen }) => axesOf(seen.turn)[1][1]);
    all.slice(1).forEach(({ t, seen, mitts, face }, i) => {
      const last = all[i]!.seen, back = backs[i + 1]!;
      // While he turns from his front to his back, in points a second.
      if (Math.abs(back) < 0.8) expect(Math.hypot(seen.x - last.x, seen.y - last.y) * 120, `${t}`).toBeGreaterThan(500);
      if (back > 0) for (const mitt of mitts) if (mitt.deep < face.deep) expect(Math.hypot(mitt.x - face.x, mitt.y - face.y) / seen.unit, `${t}`).toBeGreaterThan(0.42);
    });
    // And the turn does not take long.
    expect(backs.filter((back) => Math.abs(back) < 0.5).length / 120).toBeLessThan(0.2);
  });
  it("is thrown up by the gust", () => {
    const all = fly(USUAL), rises = (from: number, to: number): number => (near(all, OFF + from).seen.y - near(all, OFF + to).seen.y) / (to - from);
    expect(rises(0.75, 0.95)).toBeGreaterThan(5 * rises(0.4, 0.6));
  });
  it("never holds a pose like a picture that is moved", () => {
    const all = fly(USUAL), at = (t: number, name: (typeof PARAMS)[number]): number => near(all, t).pose[PARAMS.indexOf(name)]!;
    for (let t = OFF + 0.2; t < LANDS - 0.2; t += 0.05) {
      const moved = (["wxL", "wyL", "wzL", "wxR", "wyR", "wzR", "kxL", "kyL", "kzL", "kxR", "kyR", "kzR"] as const).map((name) => Math.abs(at(t + 0.2, name) - at(t, name)));
      expect(Math.max(...moved), `${t}`).toBeGreaterThan(0.06);
    }
  });
  it("opens the skin wide, from mitt to mitt more than twice his body", () => {
    const wide = near(fly(USUAL), OFF + 0.38), n = (name: (typeof PARAMS)[number]): number => wide.pose[PARAMS.indexOf(name)]!;
    expect(Math.hypot(n("wxL") - n("wxR"), n("wzL") - n("wzR"))).toBeGreaterThan(2.2);
    expect(n("kxL") - n("kxR")).toBeGreaterThan(1.7);
    expect(n("sail")).toBeGreaterThan(0.5);
  });
});

describe("the landing", () => {
  it("is a bar after he has pushed off", () => {
    expect(LANDS - OFF).toBeCloseTo(FLIGHT, 9);
  });
  it("is a reach: his mitts come from below and past his ears, never across his head, and softly", () => {
    for (const at of PLACES) {
      const all = fly(at).filter(({ t }) => t > LANDS - 0.3 && t < LANDS + 0.36), own = ({ pose }: Picture, limb: 0 | 1): V3 => touchOf(pose, limb).at;
      all.forEach((picture, i) => {
        const { t, seen, mitts, head, lip } = picture;
        for (const limb of [0, 1] as const) {
          const mitt = mitts[limb]!, where = `${at.name}, ${t}`;
          expect(Math.hypot(mitt.x - head.x, mitt.y - head.y) / seen.unit, where).toBeGreaterThan(0.8);
          if (t < LANDS - 0.02) expect(mitt.y, where).toBeGreaterThan(lip);
          // In his own units from one step to the next.
          if (i && t > LANDS - 0.15) expect(Math.hypot(...sub(own(picture, limb), own(all[i - 1]!, limb))), where).toBeLessThan(0.1);
        }
      });
      // One mitt is ahead of the other, and then they are side by side.
      const apart = (t: number): number => { const { seen, mitts: [a, b] } = near(all, t); return Math.abs(a!.y - b!.y) / seen.unit; };
      expect(apart(LANDS - 0.26), at.name).toBeGreaterThan(0.8);
      expect(apart(LANDS), at.name).toBeLessThan(0.1);
    }
  });
  it("has both mitts at the lip on the beat, not before, and they hold it while it gives way", () => {
    for (const at of PLACES) {
      // His arms are as long there as they were when he was a sail, and no longer.
      const all = fly(at), sails = Math.max(...all.filter(({ t }) => t > OFF + 0.1 && t < OFF + 1.4).flatMap(({ strains }) => strains.slice(0, 2)));
      const off = ({ mitts, lip }: Picture): number => Math.max(...mitts.map(({ y }) => Math.abs(y - lip)));
      expect(off(near(all, LANDS - 0.12)), at.name).toBeGreaterThan(8);
      for (const picture of all) if (picture.t >= LANDS && picture.t < LANDS + 0.38) {
        expect(off(picture), `${at.name}, ${picture.t}`).toBeLessThan(5);
        for (const mitt of [0, 1]) expect(picture.strains[mitt]!).toBeLessThan(sails);
      }
    }
  });
  it("lets him look back at whoever has watched him, with nothing before his face", () => {
    for (const at of PLACES) for (const { t, seen, mitts, head, face } of fly(at)) if (t > LANDS + 0.24 && t < LANDS + 0.38) {
      // Of the 0.45 units from the middle of his head to his face most are towards us.
      expect(head.deep - face.deep, `${at.name}, ${t}`).toBeGreaterThan(0.33);
      for (const mitt of mitts) expect(Math.hypot(mitt.x - face.x, mitt.y - face.y) / seen.unit, `${at.name}, ${t}`).toBeGreaterThan(0.6);
    }
  });
  it("takes him up mitts first, with arms that do not fold", () => {
    for (const at of PLACES) for (const { t, mitts, head, pose } of fly(at)) if (t > LANDS + 0.36 && t < LANDS + 0.7) for (const [limb, side] of [[0, "L"], [1, "R"]] as const) {
      const n = (name: "ez" | "wz"): number => pose[INDEX[`${name}${side}`]]!;
      expect(mitts[limb]!.y, `${at.name}, ${t}`).toBeLessThan(head.y);
      expect(n("wz") - n("ez"), `${at.name}, ${t}`).toBeGreaterThan(0.2);
    }
  });
  it("has lost him in the dark before the notch begins, so that nothing of him is ever cut off", () => {
    const outline = new Outline(SHAPES), skeleton = new Skeleton(SHAPES.joints);
    for (const at of PLACES) for (const { t, seen, pose } of fly(at)) if (t > LANDS) {
      // The dark is whole before the notch begins, or he does not reach up to it, or the hollow is almost closed again and he is in with all that he has.
      if (seen.y - (seen.dark.lip + seen.dark.deep) * seen.unit >= at.way.notch.height - 1e-6) continue;
      skeleton.solve(pose);
      const { top, height } = outline.around({ skeleton }, seen);
      if (seen.y + top > at.way.notch.height) continue;
      expect(seen.y + top + height, `${at.name}, ${t}`).toBeLessThan(at.way.notch.height);
    }
  });
  it("gives way, opens for him, and closes with a little bounce", () => {
    const all = fly(USUAL), { notch } = USUAL.way, deep = (t: number): number => near(all, t).hole.height - notch.height;
    expect(deep(OFF)).toBe(0);
    expect(deep(LANDS + 0.1)).toBeGreaterThan(12);
    expect(Math.max(...all.map(({ hole }) => hole.width))).toBeGreaterThan(notch.width + 40);
    const closed = all.filter(({ t }) => t > LANDS + 0.7).map(({ hole }) => hole.height - notch.height), first = closed.findIndex((n) => n < 0.6);
    expect(first).toBeGreaterThan(0);
    expect(Math.max(...closed.slice(first))).toBeGreaterThan(2);
  });
  it("leaves nothing behind: he is above the display, and the notch is as it was", () => {
    for (const at of PLACES) {
      const last = fly(at).at(-1)!, { notch } = at.way;
      expect(last.t).toBeGreaterThanOrEqual(OVER);
      expect(last.seen.y).toBeLessThan(-2 * last.seen.unit);
      expect(last.hole.width - notch.width).toBeLessThan(1);
      expect(last.hole.height - notch.height).toBeLessThan(1);
    }
  });
});
