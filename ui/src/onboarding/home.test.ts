import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FLIGHT, OFF, OVER, type Start, type Way } from "../flight/flight.ts";
import { bridge, type FlightNews } from "../shared/index.ts";
import { PARAMS } from "../shared/tip/pose.ts";
import { goHome, inSight, type Tree } from "./home.ts";
import { type Moment, onMoment } from "./moments.ts";

const dark = { at: [0, -1, 0], colour: [0, 0, 0] } as const, none = PARAMS.map(() => 0);
const start: Start = { x: 700, y: 400, unit: 92, far: 13, beside: [0, 0], turn: [0, 0, 0, 1], light: { key: dark, rim: dark, lamp: dark, fill: dark, sun: dark, under: [0, 0, 0], over: [0, 0, 0] }, state: { value: none, velocity: none } };
const way: Way = { width: 1512, height: 982, window: { x: 216, y: 131, width: 1080 }, notch: { x: 756, width: 185, height: 32 } };

/** The shell, the tree and everybody who listens, with a clock that is turned by hand. `seen`: when the layer shows him, in milliseconds. */
function leaving({ way: given = way as Way | null | Promise<never>, seen = 30 as number | null, leaps = 1100 } = {}) {
  const log: string[] = [], began = Date.now(), note = (what: string): void => void log.push(`${what} ${Date.now() - began}`), listeners = new Set<(news: FlightNews) => void>();
  vi.spyOn(bridge, "fly").mockImplementation(async () => {
    if (seen !== null) setTimeout(() => { for (const listener of listeners) listener({ type: "seen" }); }, seen);
    return given;
  });
  vi.spyOn(bridge, "endFlight").mockImplementation(async (fades) => note(fades ? "layer fades" : "layer gone"));
  vi.spyOn(bridge, "onFlight").mockImplementation((handler) => { listeners.add(handler); return () => void listeners.delete(handler); });
  const stop = onMoment((moment: Moment) => note(moment.type)), skip = new AbortController();
  const tree: Tree = {
    start: () => start, leads: (flight) => note(flight ? "led" : "free"), hides: () => note("hidden"), fades: () => note("fades"), stirs: () => note("leaves"),
    leaps: async (signal) => { note("leaps"); await new Promise<void>((done) => { setTimeout(done, leaps); signal.addEventListener("abort", () => done()); }); },
  };
  let left: number | null = null;
  void goHome(tree, skip.signal).then((n) => { left = n; note("window goes on"); });
  return { log, skip, listeners, stop, left: () => left, at: (what: string): number => Number(log.find((line) => line.startsWith(`${what} `))?.split(" ").at(-1) ?? NaN) };
}

describe("Tip leaves the tour", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

  it("flies: hidden here once he is seen there, the music on its beat, and the window goes on when he is in", async () => {
    const { log, at, left, stop } = leaving();
    await vi.advanceTimersByTimeAsync(10_000);
    stop();
    expect(log.map((line) => line.replace(/ \d+$/, ""))).toEqual(["led", "hidden", "leap", "leaves", "window goes on"]);
    expect(at("hidden")).toBe(30);
    // The first beat is 0.16 s into the piece, and a hundredth goes by before it is heard.
    expect(at("leap") + 170).toBeCloseTo(50 + OFF * 1000, 0);
    expect(at("window goes on")).toBeCloseTo(50 + OVER * 1000, 0);
    expect(at("window goes on") + left()!).toBeCloseTo(50 + OVER * 1000 + 150, 0);
  });
  it("leaves by himself at once where there is no layer, and is home on the same beat", async () => {
    const { log, at, left, stop } = leaving({ way: null });
    await vi.advanceTimersByTimeAsync(10_000);
    stop();
    expect(log.map((line) => line.replace(/ \d+$/, ""))).toEqual(["leap", "layer gone", "free", "leaps", "window goes on"]);
    expect(at("leaps")).toBeLessThan(5);
    expect(at("window goes on")).toBe(1100);
    expect(1100 + left()!).toBeCloseTo((0.17 + FLIGHT + 0.15) * 1000, 0);
  });
  it("does not wait for a shell that does not answer", async () => {
    const { at, stop } = leaving({ way: new Promise<never>(() => {}) });
    await vi.advanceTimersByTimeAsync(10_000);
    stop();
    expect(at("layer gone")).toBeLessThanOrEqual(120);
    expect(at("leaps")).toBeLessThanOrEqual(120);
  });
  it("takes the way that needs none if nobody has seen him before he pushes off, and never two at once", async () => {
    const { log, at, stop, listeners } = leaving({ seen: 1000 });
    await vi.advanceTimersByTimeAsync(10_000);
    stop();
    expect(log.map((line) => line.replace(/ \d+$/, ""))).toEqual(["led", "leap", "layer gone", "free", "leaps", "window goes on"]);
    expect(at("leaps")).toBeLessThan(OFF * 1000);
    expect(listeners.size).toBe(0);
  });
  it("does not wait any longer when the layer is gone too early, but never leaves before he has pushed off", async () => {
    const { at, left, listeners, stop } = leaving();
    await vi.advanceTimersByTimeAsync(1_500);
    for (const listener of listeners) listener({ type: "over" });
    await vi.advanceTimersByTimeAsync(1);
    stop();
    expect(at("window goes on")).toBe(1_500);
    expect(left()).toBe(150);
    expect(listeners.size).toBe(0);
  });
  it("is home at once when somebody presses Escape, whenever that is, and nothing stays on the display", async () => {
    for (const [ms, options] of [[0, {}], [10, {}], [500, {}], [1500, {}], [3000, {}], [3700, {}], [10, { way: null }], [600, { way: null }], [950, { seen: null }], [40, { way: new Promise<never>(() => {}) }]] as const) {
      const { log, skip, left, listeners, stop } = leaving(options);
      await vi.advanceTimersByTimeAsync(ms);
      skip.abort();
      await vi.advanceTimersByTimeAsync(1);
      expect(left(), `${ms}`).toBe(0);
      expect(log.filter((line) => /^(fades|layer fades)/.test(line)), `${ms}`).toHaveLength(2);
      expect(log.filter((line) => line.startsWith("cut"))).toHaveLength(1);
      expect(listeners.size).toBe(0);
      const before = log.length;
      await vi.advanceTimersByTimeAsync(10_000);
      expect(log).toHaveLength(before);
      stop();
      vi.restoreAllMocks();
    }
  });
});

describe("a window that counts as hidden", () => {
  let hidden = true;
  beforeEach(() => { vi.useFakeTimers(); hidden = true; vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden); });
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
  const asks = (): (() => boolean) => { let goes = false; void inSight(new AbortController().signal).then(() => { goes = true; }); return () => goes; };

  it("gets a moment to be seen again, and no more", async () => {
    const back = asks();
    await vi.advanceTimersByTimeAsync(100);
    expect(back()).toBe(false);
    hidden = false;
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(0);
    expect(back()).toBe(true);
    hidden = true;
    const never = asks();
    await vi.advanceTimersByTimeAsync(390);
    expect(never()).toBe(false);
    await vi.advanceTimersByTimeAsync(20);
    expect(never()).toBe(true);
  });
  it("is not waited for when it is seen", async () => {
    hidden = false;
    const goes = asks();
    await vi.advanceTimersByTimeAsync(0);
    expect(goes()).toBe(true);
  });
});
