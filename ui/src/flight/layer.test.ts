import { readFileSync } from "node:fs";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Leap } from "../shared/bridge.ts";
import { readModel } from "../shared/tip/model.ts";
import { PARAMS } from "../shared/tip/pose.ts";
import { LATEST, OVER, type Way } from "./flight.ts";
import { Layer } from "./layer.ts";

const file = readFileSync("src/shared/tip/tip.glb"), { joints } = readModel(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer);
const stage = { ready: true, joints }, drawn = vi.fn();
vi.mock("../shared/tip/figure.ts", async (original) => ({ ...await original<object>(), openStage: async () => stage }));
vi.mock("../shared/tip/airborne.ts", () => ({ Airborne: class { prepare = async (): Promise<void> => {}; around = () => ({ left: -100, top: -100, width: 200, height: 200 }); draw = drawn; } }));
vi.mock("./leaves.ts", () => ({ Leaves: class { pictures = []; prepare = async (): Promise<void> => {}; draw = (): void => {}; } }));

const dark = { at: [0, -1, 0], colour: [0, 0, 0] } as const, none = PARAMS.map(() => 0);
const way: Way = { width: 1512, height: 982, window: { x: 216, y: 131, width: 1080 }, notch: { x: 756, width: 185, height: 32 } };
const leap = (): Leap => ({ began: Date.now(), start: { x: 700, y: 400, unit: 92, far: 13, beside: [0, 0], turn: [0, 0, 0, 1], light: { key: dark, rim: dark, lamp: dark, fill: dark, sun: dark, under: [0, 0, 0], over: [0, 0, 0] }, state: { value: none, velocity: none } } });

let told: string[], frames: FrameRequestCallback[], layer: Layer;
const root = (): HTMLElement => document.querySelector(".flight")!;
const picture = (ms = 16): void => {
  vi.setSystemTime(Date.now() + ms);
  for (const callback of frames.splice(0)) callback(Date.now());
};
const sized = (width: number, height: number): void => { vi.stubGlobal("innerWidth", width); vi.stubGlobal("innerHeight", height); };

beforeEach(async () => {
  vi.useFakeTimers();
  [told, frames, stage.ready] = [[], [], true];
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => frames.push(callback));
  sized(1512, 982);
  drawn.mockReset();
  layer = (await Layer.open(document.body, (state) => told.push(state)))!;
  layer.start(leap(), way);
});
afterEach(() => { document.body.replaceChildren(); vi.useRealTimers(); vi.unstubAllGlobals(); });

it("says that he is seen once two of his pictures have been on the display", () => {
  expect(root().hidden).toBe(true);
  picture();
  expect(root().hidden).toBe(false);
  picture();
  expect(told).toEqual([]);
  picture();
  expect(told).toEqual(["seen"]);
});
it("waits until the window is as large as the display, which would otherwise cut him off", () => {
  sized(800, 600);
  for (let i = 0; i < 5; i++) picture();
  expect(drawn).not.toHaveBeenCalled();
  expect(root().hidden).toBe(true);
  sized(1512, 982);
  for (let i = 0; i < 3; i++) picture();
  expect(told).toEqual(["seen"]);
});
it("tells nobody that he is seen while the graphics card is away, and goes", () => {
  stage.ready = false;
  for (let ms = 0; ms < LATEST * 1000; ms += 16) picture();
  expect(told).toEqual(["over"]);
  expect(root().hidden).toBe(true);
});
it("does not leave him standing in front of the desktop after an error", () => {
  for (let i = 0; i < 5; i++) picture();
  drawn.mockImplementation(() => { throw new Error("lost"); });
  expect(() => picture()).toThrow("lost");
  expect(told).toEqual(["seen", "over"]);
  expect(root().hidden).toBe(true);
  expect(() => picture()).not.toThrow();
});
it("is over at once after the Mac has slept in the middle of it", () => {
  for (let i = 0; i < 5; i++) picture();
  picture(OVER * 1000 + 8 * 3_600_000);
  expect(told).toEqual(["seen", "over"]);
  expect(root().hidden).toBe(true);
});
