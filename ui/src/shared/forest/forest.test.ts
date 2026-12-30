import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { barkOf } from "./bark.ts";
import { axesOf, between, bodyOn, clingAt, facing, forestStill, heightAfter, lineAt, NUMBERS, placeAt, placeOf, PLACES, project, RAD, SEATS, SMOOTH, STOPS, trunkAt, unproject, type V3, view, wayTo } from "./index.ts";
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

const pieces = (() => { const file = readFileSync("../assets/forest/export/forest.glb"); return readForest(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer); })();
const bark = barkOf(pieces);
/** From us to our right around the trunk, in degrees. */
const side = (angle: number): number => angle + 90;

describe("the bark", () => {
  it("is where the trunk is, with its rims, hollows and boughs", () => {
    // Plain bark in front, and the trunk itself where nothing is drawn.
    for (const z of [3, 5, 11, 18, 25, 29, 37]) expect(Math.abs(bark(-90, z) - trunkAt(z).radius)).toBeLessThan(0.12);
    expect(bark(90, 20)).toBeCloseTo(trunkAt(20).radius, 1);
    // The burrow, its lower rim, and the bough under a seat.
    expect(bark(-90, 7.8)).toBeLessThan(trunkAt(7.8).radius - 0.4);
    expect(bark(-90, 6.4)).toBeGreaterThan(trunkAt(6.4).radius + 0.15);
    expect(bark(-90 - 48, 12.9)).toBeGreaterThan(trunkAt(12.9).radius + 0.9);
    // Once around, and from row to row, without a seam.
    expect(bark(-180, 25)).toBeCloseTo(bark(180, 25), 6);
  });
});

describe("the way up", () => {
  it("rests on every seat, upright and with his face to the camera", () => {
    NUMBERS.stops.forEach(({ seat }, stop) => {
      const place = placeOf(SEATS[stop]!), [, back, up] = axesOf(SEATS[stop]!.turn), { eye } = view(stop, 1.5);
      expect(far([place[3]!, place[7]!, place[11]!], seat)).toBeLessThan(1e-6);
      expect(up[2]).toBeCloseTo(1);
      const to: V3 = [eye[0] - seat[0], eye[1] - seat[1], 0], long = Math.hypot(...to);
      expect(-(back[0] * to[0] + back[1] * to[1]) / long).toBeGreaterThan(0.95);
      expect(placeAt(SEATS[stop]!.at[2])).toBeCloseTo(stop);
    });
  });
  it("winds from flank to flank without a corner, where the camera sees it", () => {
    let low = Infinity, high = -Infinity, last = lineAt(1.9);
    for (let z = 1.9; z < 39; z += 0.02) {
      const now = lineAt(z);
      expect(Math.abs(now.angle - last.angle)).toBeLessThan(1.4);
      expect(Math.abs(now.slope - last.slope)).toBeLessThan(6);
      [low, high, last] = [Math.min(low, side(now.angle)), Math.max(high, side(now.angle)), now];
    }
    expect(low).toBeLessThan(-40);
    expect(low).toBeGreaterThan(-60);
    expect(high).toBeGreaterThan(50);
    expect(high).toBeLessThan(70);
    for (const z of [2, 9.3, 20, 38]) expect(heightAfter(wayTo(z))).toBeCloseTo(z, 3);
  });
  it("leads beside every bough and every hollow, also past a seat where he does not stop", () => {
    for (let z = 2; z < 38.5; z += 0.1) expect(Math.abs(bark(lineAt(z).angle, z) - trunkAt(z).radius)).toBeLessThan(0.35);
  });
  it("lays him on the bark, belly to the tree and along its lean, with his head up or down", () => {
    for (let z = 2; z < 38; z += 0.7) for (const down of [false, true]) {
      const { at, turn } = bodyOn(clingAt(bark, z, down)), [x, back, up] = axesOf(turn), t = trunkAt(z), out = Math.hypot(at[0] - t.x, at[1] - t.y);
      expect(back[0] * (at[0] - t.x) / out + back[1] * (at[1] - t.y) / out).toBeGreaterThan(0.95);
      expect(Math.sign(up[2])).toBe(down ? -1 : 1);
      expect(Math.abs(x[0] * up[0] + x[1] * up[1] + x[2] * up[2])).toBeLessThan(1e-9);
      expect(out - bark(Math.atan2(at[1] - t.y, at[0] - t.x) / RAD, z)).toBeGreaterThan(0.3);
    }
  });
  it("places Tip without stretching him, however he is turned", () => {
    const a = SEATS[2]!.turn, b = bodyOn(clingAt(SMOOTH, 20, true)).turn, c = facing([0, 1, 0], [0, 0, 1]);
    for (const turn of [a, b, c, between(a, b, 0.5), between(b, c, 0.3)]) {
      const m = placeOf({ at: [1, 2, 3], turn }, 0.5);
      for (const k of [0, 1, 2]) expect(Math.hypot(m[k]!, m[4 + k]!, m[8 + k]!)).toBeCloseTo(0.5);
    }
    expect(axesOf(c)[1][1]).toBeCloseTo(-1);
  });
});

describe("the files", () => {
  it("has a still for every stop and scheme", () => {
    for (const scheme of ["dusk", "morning"] as const) for (const place of PLACES) expect(forestStill(place, scheme)).not.toBe("");
  });
  it("holds ten whole acorns in the store", () => {
    const store = pieces.find((p) => p.name === "small 2")!.geometry, each = store.getAttribute("position").count / 10, { array } = store.index!;
    expect(each % 1).toBe(0);
    for (let i = 0; i < array.length; i += 3) expect(new Set([0, 1, 2].map((c) => Math.floor(array[i + c]! / each))).size).toBe(1);
  });
});
