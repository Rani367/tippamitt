import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { forestStill, LAST, NUMBERS, placeOf, PLACES, project, SEATED, STOPS, unproject, type V3, view, wayAt } from "./index.ts";
import { trunkAt } from "./numbers.ts";
import { readForest } from "./read.ts";

const WINDOWS = [[860, 600], [1080, 720], [1720, 1080], [1600, 700]] as const;
const far = (a: V3, b: V3): number => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);

describe("the camera", () => {
  it("keeps the trunk at its place in every window, also when the eye moves", () => {
    for (const [w, h] of WINDOWS) for (let stop = 0; stop < STOPS; stop++) {
      const v = view(stop, w / h), swayed = view(stop, w / h, [0.34, 0.16]);
      const at: V3 = [v.axis[0], v.axis[1], v.axis[2] + (v.stop.feet - 0.5) * v.tall];
      expect(project(v, at).x / v.aspect).toBeCloseTo(v.tree, 2);
      expect(Math.abs(project(swayed, at).x - project(v, at).x)).toBeLessThan(0.004);
    }
  });
  it("shows Tip's seat well inside the picture", () => {
    for (const [w, h] of WINDOWS) for (let stop = 0; stop < STOPS; stop++) {
      const v = view(stop, w / h), { x, y } = project(v, v.stop.seat);
      expect(x / v.aspect).toBeGreaterThan(0.45);
      expect(x / v.aspect).toBeLessThan(0.85);
      expect(y).toBeLessThan(0.9);
    }
  });
  it("finds the point behind a place in the picture", () => {
    const v = view(2.4, 1.5, [0.2, -0.1]), p: V3 = [-2, -1.5, 16];
    const { x, y } = project(v, p);
    expect(far(unproject(v, x, y, p), p)).toBeLessThan(1e-9);
  });
});

describe("the way up", () => {
  it("rests on every seat", () => {
    NUMBERS.stops.forEach(({ seat }, stop) => {
      const way = wayAt(stop);
      expect(far(way.at, seat)).toBeLessThan(1e-6);
      expect(way.grip).toBe(0);
      expect(way.up[2]).toBeCloseTo(1);
    });
  });
  it("has no jumps, and never goes through the trunk", () => {
    let last = wayAt(0);
    for (let s = 0.002; s <= LAST; s += 0.002) {
      const way = wayAt(s), t = trunkAt(way.at[2]), u = s % 1;
      expect(far(way.at, last.at)).toBeLessThan(0.12);
      // At a seat he may turn by whole turns, which nobody sees.
      const turn = Math.abs(way.yaw - last.yaw) % 360;
      expect(Math.min(turn, 360 - turn)).toBeLessThan(6);
      if (u > 0.2 && u < 0.8) expect(Math.hypot(way.at[0] - t.x, way.at[1] - t.y)).toBeGreaterThan(t.radius + 0.2);
      last = way;
    }
  });
  it("lands like a hop: down onto the seat at a good speed, and then still", () => {
    // The spring leaves the same share of the way after every moment, so this is one moment after the other.
    const seat = NUMBERS.stops[3]!.seat, left = Array.from({ length: 9 }, (_, i) => 0.2 * (SEATED / 0.2) ** (i / 8));
    const high = left.map((l) => wayAt(3 - l).at[2] - seat[2]), falls = high.slice(1).map((h, i) => high[i]! - h);
    expect(high.at(-1)).toBeCloseTo(0);
    expect(Math.min(...high.slice(3))).toBeGreaterThan(-1e-6);
    expect(falls.at(-1)).toBeGreaterThan(falls.at(-4)!);
    expect(far(wayAt(3 - SEATED / 2).at, seat)).toBeLessThan(1e-6);
  });
  it("leads behind the trunk once", () => {
    let behind = 0;
    for (let s = 1; s < 2; s += 0.01) if (wayAt(s).at[1] > trunkAt(wayAt(s).at[2]).y + 1.2) behind++;
    expect(behind).toBeGreaterThan(5);
  });
  it("goes past a seat on the bark, without a jump and beside the bough", () => {
    for (const seat of [1, 2, 3, 4, 5]) {
      const rests = Array.from({ length: STOPS }, (_, i) => (i === seat ? 0 : 1));
      let last = wayAt(seat - 0.3, rests);
      for (let s = seat - 0.3; s < seat + 0.3; s += 0.002) {
        const way = wayAt(s, rests), t = trunkAt(way.at[2]);
        expect(far(way.at, last.at)).toBeLessThan(0.12);
        expect(Math.hypot(way.at[0] - t.x, way.at[1] - t.y)).toBeGreaterThan(t.radius + 0.2);
        last = way;
      }
      expect(wayAt(seat, rests).grip).toBe(1);
      expect(far(wayAt(seat, rests).at, NUMBERS.stops[seat]!.seat)).toBeGreaterThan(0.8);
    }
  });
  it("places Tip without stretching him", () => {
    const m = placeOf(wayAt(1.4), 0.5);
    for (const c of [0, 1, 2]) expect(Math.hypot(m[c]!, m[4 + c]!, m[8 + c]!)).toBeCloseTo(0.5);
  });
});

describe("the files", () => {
  it("has a still for every stop and scheme", () => {
    for (const scheme of ["dusk", "morning"] as const) for (const place of PLACES) expect(forestStill(place, scheme)).not.toBe("");
  });
  it("holds ten whole acorns in the store", () => {
    const file = readFileSync("../assets/forest/export/forest.glb"), pieces = readForest(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer);
    const store = pieces.find((p) => p.name === "small 2")!.geometry, each = store.getAttribute("position").count / 10, { array } = store.index!;
    expect(each % 1).toBe(0);
    for (let i = 0; i < array.length; i += 3) expect(new Set([0, 1, 2].map((c) => Math.floor(array[i + c]! / each))).size).toBe(1);
  });
});
