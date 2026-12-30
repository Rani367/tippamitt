import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bridge, Phase, UiEvent } from "../shared/bridge.ts";
import { mockBridge } from "../shared/bridge-mock.ts";
import { Tip } from "../shared/tip/index.ts";
import { Cadence } from "./cadence.ts";
import { Companion } from "./companion.ts";
import { Hollow } from "./hollow.ts";
import { Perch } from "./perch.ts";

const FRAME = 1000 / 120;
const NOTCH = { w: 185, h: 32 };
const LISTENING = { w: 520, h: 173 };

/** Frames that come when the test says so. */
let waiting = new Map<number, FrameRequestCallback>();
let clock = 0;
let ids = 0;
const frame = (after = FRAME): void => {
  clock += after;
  const now = [...waiting.values()];
  waiting = new Map();
  for (const callback of now) callback(clock);
};
beforeEach(() => {
  waiting = new Map();
  clock = 1000;
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { waiting.set(++ids, callback); return ids; });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => void waiting.delete(id));
});
afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); });

const path = (): SVGPathElement => document.createElementNS("http://www.w3.org/2000/svg", "path");

interface Moment { w: number; h: number; y: number; rise: number; gone: number }
function scene(): { hollow: Hollow; perch: Perch; now: () => Moment; run: (ms: number) => Moment[] } {
  const hollow = new Hollow([path()], NOTCH);
  const perch = new Perch(NOTCH.h);
  perch.ready = true;
  hollow.rider = perch;
  const now = (): Moment => ({ ...hollow.size, y: perch.y, rise: perch.rise, gone: perch.gone });
  const run = (ms: number): Moment[] => Array.from({ length: Math.round(ms / FRAME) }, () => { frame(); return now(); });
  return { hollow, perch, now, run };
}

/** A step much larger than the ones around it is a jump. */
function jumps(moments: Moment[], key: keyof Moment, limit: number): number[] {
  const steps = moments.slice(1).map((m, i) => m[key] - moments[i]![key]);
  return steps.filter((step, i) => Math.abs(step) - Math.max(Math.abs(steps[i - 1] ?? 0), Math.abs(steps[i + 1] ?? 0)) > limit);
}

describe("even steps", () => {
  it("does not follow the noise in the times of frames", () => {
    const cadence = new Cadence();
    cadence.start();
    // As WebKit reported them on a display with 120 Hz.
    const gaps = [0, 4, 3, 10, 6, 8, 10, 8, 10, 7, 8, 8, 9, 8, 13, 4, 8, 9, 8, 9, 7, 10, 8, 8];
    let now = 5000, sum = 0;
    const steps = gaps.map((gap) => { now += gap; const step = cadence.step(now) * 1000; sum += step; return step; });
    for (const step of steps) expect(Math.abs(step - FRAME)).toBeLessThan(1.2);
    expect(Math.abs(sum - (now - 5000 + FRAME))).toBeLessThan(12);
  });

  it("makes up for frames that were missed, and learns a slower display", () => {
    const cadence = new Cadence();
    cadence.start();
    cadence.step(5000);
    cadence.step(5008);
    expect(cadence.step(5033) * 1000).toBeGreaterThan(22);
    let now = 5033, sum = 0;
    for (let i = 0; i < 120; i++) { now += 1000 / 60; sum += cadence.step(now); }
    expect(sum).toBeGreaterThan(1.95);
    expect(sum).toBeLessThan(2.05);
  });
});

describe("the entrance", () => {
  it("opens the hollow, lets Tip look over the rim for a moment, and leans him out, all within 450 ms", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "out";
    hollow.to(LISTENING, false);
    const all = run(450);
    // Nothing of him before there is a hollow to come out of.
    expect(all.find((m) => m.rise > -2.2)!.h).toBeGreaterThan(50);
    expect(all.filter((m) => m.rise > -1.2 && m.rise < -0.9).length * FRAME).toBeGreaterThan(45);
    expect(jumps(all, "rise", 0.12)).toEqual([]);
    const last = all.at(-1)!;
    expect(Math.abs(last.w - LISTENING.w)).toBeLessThan(1);
    expect(Math.abs(last.h - LISTENING.h)).toBeLessThan(1);
    expect(Math.abs(last.rise)).toBeLessThan(0.03);
  });

  it("starts with the first frame that the page gets, and never jumps because the page was hidden", () => {
    vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    const { hollow, now } = scene();
    hollow.to(LISTENING, false);
    expect(now().w).toBe(NOTCH.w);
    frame();
    expect(now().w).toBeLessThan(200);
  });

  it("keeps him inside until he can be drawn as he will look from then on", () => {
    const { hollow, perch, now, run } = scene();
    perch.ready = false;
    perch.mode = "out";
    hollow.to(LISTENING, false);
    run(900);
    expect(perch.hidden).toBe(true);
    perch.ready = true;
    hollow.wake();
    run(500);
    expect(Math.abs(now().rise)).toBeLessThan(0.02);
  });
});

describe("leaving", () => {
  it("goes in before the hollow closes, within 450 ms", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "out";
    hollow.to(LISTENING, false);
    run(700);
    perch.mode = "in";
    hollow.close(false);
    const all = run(450);
    const smaller = all.findIndex((m) => m.h < LISTENING.h - 2);
    expect(all[smaller]!.rise).toBeLessThan(-0.5);
    expect(perch.hidden).toBe(true);
    expect(Math.abs(all.at(-1)!.w - NOTCH.w)).toBeLessThan(3);
  });

  it("goes in behind the sheet that he sits on, not somewhere below it", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "out";
    perch.ledge = 152;
    hollow.to({ w: 460, h: 400 }, false);
    run(900);
    perch.mode = "in";
    hollow.close(false);
    const seen = run(450).filter((m) => m.rise > -2.3);
    expect(seen.length).toBeGreaterThan(5);
    expect(Math.max(...seen.map((m) => m.y))).toBeLessThan(153);
    run(500);
    expect(perch.y).toBeCloseTo(NOTCH.h, 1);
  });

  it("is not seen at all when the hollow opens for work that has started", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "away";
    hollow.to({ w: 400, h: 154 }, false);
    run(20);
    expect(perch.hidden).toBe(true);
    run(400);
    expect(perch.hidden).toBe(true);
  });
});

describe("interruptions", () => {
  const goals = { in: NOTCH, out: LISTENING, away: { w: 400, h: 154 }, card: { w: 460, h: 400 } };

  it("never jump, whatever comes when", () => {
    // Always the same numbers, so that a failure can be repeated.
    let seed = 7;
    const random = (): number => (seed = (seed * 48271) % 2147483647) / 2147483647;
    const names = Object.keys(goals) as (keyof typeof goals)[];
    const { hollow, perch, run } = scene();
    const all: Moment[] = [];
    for (let i = 0; i < 400; i++) {
      const name = names[Math.floor(random() * names.length)]!;
      perch.mode = name === "card" ? "out" : name;
      perch.ledge = name === "card" ? 152 : null;
      if (name === "in") hollow.close(false);
      else hollow.to(goals[name], false);
      all.push(...run(20 + random() * 260));
    }
    expect(jumps(all, "w", 12)).toEqual([]);
    expect(jumps(all, "h", 16)).toEqual([]);
    // What cannot be seen may change at once: a Tip who is away may as well be inside.
    const seen = all.map((m) => (m.rise < -2.3 || m.gone > 0.95 ? null : m));
    for (let i = 1; i < seen.length; i++) {
      const [a, b] = [seen[i - 1], seen[i]];
      if (!a || !b) continue;
      expect(Math.abs(b.y - a.y)).toBeLessThan(40);
      expect(Math.abs(b.rise - a.rise)).toBeLessThan(0.45);
      expect(Math.abs(b.gone - a.gone)).toBeLessThan(0.16);
    }
  });

  it("slides from a sheet back to the lip instead of dropping there", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "out";
    perch.ledge = 152;
    hollow.to(goals.card, false);
    run(900);
    perch.ledge = null;
    hollow.to(LISTENING, false);
    const all = run(500);
    // The lip was 250 points further down.
    expect(Math.max(...all.map((m) => m.y))).toBeLessThan(180);
    expect(jumps(all, "y", 4)).toEqual([]);
  });
});

describe("one size and another", () => {
  it("becomes smaller and larger on his seat without a jump, also when he is interrupted", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "out";
    hollow.to(LISTENING, false);
    run(900);
    const sizes: number[] = [];
    for (const [size, h, ms] of [[0.64, 62, 90], [1, 119, 60], [0.64, 62, 700], [0.95, 141, 700]] as const) {
      perch.size = size;
      hollow.to({ w: 300 + 200 * size, h }, false);
      for (let i = 0; i < ms / FRAME; i++) { run(FRAME); sizes.push(perch.scale); }
    }
    const steps = sizes.slice(1).map((s, i) => Math.abs(s - sizes[i]!));
    expect(Math.max(...steps)).toBeLessThan(0.04);
    expect(perch.scale).toBeCloseTo(0.95, 2);
    expect(perch.y).toBeCloseTo(141, 0);
  });

  it("is not seen growing when he comes out", () => {
    const { hollow, perch, run } = scene();
    perch.mode = "out";
    perch.size = 0.64;
    hollow.to({ w: 297, h: 62 }, false);
    run(60);
    expect(perch.scale).toBe(0.64);
  });
});

describe("the panel", () => {
  let say: (event: UiEvent) => void;
  let sizes: [number, number][];
  let companion: Companion;
  const phase = (name: Phase, epoch = 1): void => say({ type: "phase", phase: name, epoch });
  const settle = async (): Promise<void> => { for (let i = 0; i < 6; i++) await Promise.resolve(); };

  beforeEach(async () => {
    sizes = [];
    const bridge: Bridge = { ...mockBridge, onEvent: (handler) => { say = handler; return () => {}; }, onSignal: () => () => {}, resizeCompanion: async (w, h) => void sizes.push([w, h]) };
    companion = new Companion(document.body, bridge, { notch: { width: 185, height: 32 }, reducedMotion: false });
    await settle();
  });
  afterEach(() => companion.destroy());

  it("hears that the hollow has closed only when it really has", async () => {
    phase("listening");
    await settle();
    for (let i = 0; i < 80; i++) frame();
    const open = sizes.length;
    phase("resting");
    await settle();
    for (let i = 0; i < 12; i++) frame();
    expect(sizes.length).toBe(open);
    for (let i = 0; i < 160; i++) frame();
    expect(sizes.at(-1)).toEqual([185, 32]);
  });

  it("keeps the words inside the hollow while it moves", async () => {
    phase("listening");
    await settle();
    for (let i = 0; i < 5; i++) frame();
    const room = companion.element.querySelector<HTMLElement>(".room")!;
    expect(room.querySelector(".view")).not.toBeNull();
    expect(room.style.clipPath).toContain("path(");
    for (let i = 0; i < 200; i++) frame();
    expect(room.style.clipPath).toBe("");
  });

  it("moves words and field in one piece with its edges, and never the way out", async () => {
    phase("thinking");
    await settle();
    for (let i = 0; i < 120; i++) frame();
    const at = (selector: string): number => parseFloat(/translate[X]?\((?:calc\()?(-?[\d.]+)px/.exec(companion.element.querySelector<HTMLElement>(selector)!.style.transform)![1]!);
    const seen: number[][] = [];
    const before = at(".exit");
    phase("listening", 2);
    await settle();
    for (let i = 0; i < 90; i++) { frame(); seen.push([at(".view:not([inert])"), at(".bar"), at(".exit")]); }
    for (const [words, field, exit] of seen) {
      expect(field).toBe(words);
      expect(exit).toBe(before);
    }
    const steps = seen.slice(1).map((now, i) => Math.abs(now[0]! - seen[i]![0]!));
    expect(Math.max(...steps)).toBeLessThan(8);
    expect(seen.at(-1)![0]).toBeCloseTo(-220, 0);
  });

  it("moves to another notch without starting over", async () => {
    const before = companion.element;
    companion.setNotch(null);
    expect(before.isConnected).toBe(true);
    expect(before.style.getPropertyValue("--notch")).toBe("0px");
    phase("listening");
    await settle();
    expect(companion.element.dataset.view).toBe("listening");
  });

  it("sets each pose once, so that a clap is not cut off in the next frame", async () => {
    const poses = vi.spyOn(Tip.prototype, "setPhase");
    phase("done");
    say({ type: "finished", summary: "Done", verified: true, seconds: 3, steps: 2 });
    await settle();
    for (let i = 0; i < 100; i++) frame();
    expect(poses.mock.calls.filter(([name]) => name === "done")).toHaveLength(1);
  });

  it("waves when he looks out for the first time, claps for nothing, and has the field below his words", async () => {
    const poses = vi.spyOn(Tip.prototype, "setPhase"), plays = vi.spyOn(Tip.prototype, "play");
    phase("done");
    say({ type: "hello" });
    say({ type: "finished", summary: "I’m home", verified: true, seconds: 0, steps: 0 });
    await settle();
    for (let i = 0; i < 100; i++) frame();
    expect(plays.mock.calls).toEqual([["wave", { side: "left" }]]);
    expect(poses.mock.calls.some(([name]) => name === "done")).toBe(false);
    expect(companion.element.querySelector(".view-done")!.textContent).toContain("I’m home");
    expect(companion.element.querySelector(".bar textarea")).not.toBeNull();
    // The next result is one like any other.
    phase("resting");
    phase("done");
    say({ type: "finished", summary: "Done", verified: true, seconds: 3, steps: 2 });
    await settle();
    for (let i = 0; i < 100; i++) frame();
    expect(plays.mock.calls.filter(([name]) => name === "wave")).toHaveLength(1);
  });
});
