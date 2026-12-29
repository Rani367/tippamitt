import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AskMe, UiEvent } from "./bridge.ts";
import { MockAgent } from "./bridge-mock.ts";
import { decodeSignal } from "./bridge-tauri.ts";
import { firstChange, isFromRight, NARROW, VoiceText, weightFor, WIDE, widthFor, wordsOf } from "./voice-text.ts";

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
  it("cuts what has no spaces into words, and keeps punctuation with the word before", () => {
    expect(wordsOf(" move  the desk")).toEqual(["move ", "the ", "desk "]);
    expect(wordsOf("העבר את הפגישה.")).toEqual(["העבר ", "את ", "הפגישה. "]);
    const words = wordsOf("サムにメールを送って、会議を動かしてください。");
    expect(words.length).toBeGreaterThan(5);
    expect(words.join("")).toBe("サムにメールを送って、会議を動かしてください。");
    expect(words.some((w) => /^[、。]/.test(w))).toBe(false);
    expect(wordsOf("打开设置").length).toBeGreaterThan(1);
  });
  it("lets a loud word get heavier where it cannot get wider", () => {
    expect([weightFor(NARROW), weightFor(WIDE)]).toEqual([400, 900]);
    const line = document.createElement("p");
    const live = new VoiceText(line, { reducedMotion: false });
    live.setSignal({ level: 1, speaking: true });
    live.setText("open", "");
    expect(line.querySelector<HTMLElement>(".voice-word")!.style.fontWeight).toBe("");
    live.setText("פתח", "");
    expect(line.querySelector<HTMLElement>(".voice-word")!.style.fontWeight).toBe("900");
    expect(line.querySelector<HTMLElement>(".voice-text-flow")!.dir).toBe("rtl");
    live.destroy();
  });
  it("begins at the side of the first letter", () => {
    expect(["Open פתקים", "“פתח Notes”", "123", ""].map(isFromRight)).toEqual([false, true, false, false]);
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
    const agent = new MockAgent("screen");
    const seen = run(agent);
    agent.start();
    await vi.advanceTimersByTimeAsync(600_000);
    expect(seen.at(-1)?.type).toBe("approval_needed");
    agent.handle({ type: "approve", id: "send-2" });
    await vi.advanceTimersByTimeAsync(4000);
    expect(seen.find((e) => e.type === "finished")).toMatchObject({ verified: false });
  });

  it("goes ahead by itself with what the person asked for, after two seconds", async () => {
    const agent = new MockAgent("reply");
    const seen = run(agent);
    agent.start();
    while (seen.at(-1)?.type !== "heads_up") await vi.advanceTimersByTimeAsync(100);
    expect(seen.some((e) => e.type === "approval_needed")).toBe(false);
    await vi.advanceTimersByTimeAsync(2100);
    expect(seen.find((e) => e.type === "heads_up_over")).toMatchObject({ went_ahead: true });
    await vi.advanceTimersByTimeAsync(4000);
    expect(seen.some((e) => e.type === "finished")).toBe(true);
  });

  it("does not go ahead when stopped in time", async () => {
    const agent = new MockAgent("reply");
    const seen = run(agent);
    agent.start();
    while (seen.at(-1)?.type !== "heads_up") await vi.advanceTimersByTimeAsync(100);
    agent.handle({ type: "stop" });
    await vi.advanceTimersByTimeAsync(20_000);
    expect(seen.find((e) => e.type === "heads_up_over")).toMatchObject({ went_ahead: false });
    expect(seen.some((e) => e.type === "finished")).toBe(false);
  });

  it("follows the setting", async () => {
    const final = async (scene: "reply" | "screen", rule: AskMe): Promise<string | undefined> => {
      const agent = new MockAgent(scene, 1, () => rule);
      const seen = run(agent);
      agent.start();
      await vi.advanceTimersByTimeAsync(60_000);
      agent.stop();
      return seen.find((e) => e.type === "heads_up" || e.type === "approval_needed")?.type;
    };
    expect([await final("reply", "never"), await final("screen", "never")]).toEqual([undefined, "heads_up"]);
    expect([await final("reply", "surprises"), await final("screen", "surprises")]).toEqual(["heads_up", "approval_needed"]);
    expect([await final("reply", "always"), await final("screen", "always")]).toEqual(["approval_needed", "approval_needed"]);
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
