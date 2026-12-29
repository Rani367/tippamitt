import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { UiEvent } from "./bridge.ts";
import { MockAgent } from "./bridge-mock.ts";
import { decodeSignal } from "./bridge-tauri.ts";
import { firstChange, NARROW, WIDE, widthFor } from "./voice-text.ts";

describe("signal", () => {
  it("reads the raw message into the same buffer each time", () => {
    const signal = { level: 0, speaking: false, bands: new Float32Array(3) };
    const { bands } = signal;
    decodeSignal(Float32Array.from([0.5, 1, 0.25, 0.5, 0.75]).buffer, signal);
    expect(signal).toMatchObject({ level: 0.5, speaking: true });
    expect([...signal.bands]).toEqual([0.25, 0.5, 0.75]);
    expect(signal.bands).toBe(bands);
  });
});

describe("live words", () => {
  it("keeps every word inside the width axis", () => {
    expect(widthFor(-1)).toBe(NARROW);
    expect(widthFor(9)).toBe(WIDE);
    expect(widthFor(0.6)).toBeGreaterThan(widthFor(0.3));
  });
  it("finds the first revised word", () => {
    expect(firstChange(["move", "the", "desk"], ["move", "the", "design", "review"])).toBe(2);
    expect(firstChange([], ["a"])).toBe(0);
  });
});

describe("the scripted agent", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());
  const run = (agent: MockAgent): UiEvent[] => {
    const seen: UiEvent[] = [];
    agent.events.on((event) => seen.push(event));
    return seen;
  };

  it("waits for an answer for as long as it takes, then reports honestly", async () => {
    const agent = new MockAgent("reply");
    const seen = run(agent);
    agent.start();
    await vi.advanceTimersByTimeAsync(600_000);
    expect(seen.at(-1)?.type).toBe("approval_needed");
    agent.handle({ type: "approve", id: "send-1" });
    await vi.advanceTimersByTimeAsync(4000);
    expect(seen.find((e) => e.type === "finished")).toMatchObject({ verified: false });
  });

  it("keeps practice apart from tasks", async () => {
    const agent = new MockAgent("move");
    const seen = run(agent);
    agent.handle({ type: "practice", on: true });
    agent.handle({ type: "start_listening" });
    await vi.advanceTimersByTimeAsync(10_000);
    expect(seen.filter((e) => e.type === "practice").at(-1)).toMatchObject({ committed: "Hello Tip", done: true, listening: false });
    expect(seen.some((e) => e.type === "phase" && e.phase !== "resting")).toBe(false);
    expect(seen.at(-1)?.type).toBe("practice");
    expect(seen.filter((e) => e.type === "microphone").map((e) => e.open)).toEqual([true, false]);
  });

  it("does nothing more after Stop", async () => {
    const agent = new MockAgent("move");
    const seen = run(agent);
    agent.start();
    await vi.advanceTimersByTimeAsync(2000);
    agent.handle({ type: "stop" });
    const count = seen.length;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(seen.length).toBe(count);
    expect(seen.at(-1)).toMatchObject({ type: "phase", phase: "resting" });
  });
});
