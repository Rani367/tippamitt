import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bridge, Phase, UiCommand } from "../shared/bridge.ts";
import { MockAgent, mockBridge, type TaskScene } from "../shared/bridge-mock.ts";
import { Companion } from "./companion.ts";

/** The hollow while he works: as small as it can be, and a field that is always within reach. */
let companion: Companion;
let agent: MockAgent;
let sent: UiCommand[];
let sizes: [number, number][];
let point: (isOver: boolean) => void;

const flush = async (): Promise<void> => { for (let i = 0; i < 4; i++) await Promise.resolve(); };
async function open(phase: Phase | "heads_up", scene: TaskScene = "move", notch: { width: number; height: number } | null = { width: 185, height: 32 }): Promise<void> {
  agent = new MockAgent(scene);
  if (phase === "heads_up") agent.holdHeadsUp(scene);
  else agent.hold(phase, scene);
  sent = [];
  sizes = [];
  const bridge: Bridge = {
    ...mockBridge, onEvent: (handler) => agent.events.on(handler), onSignal: (handler) => agent.signal.on(handler),
    onHover: (handler) => { point = handler; return () => {}; },
    send: async (command) => void sent.push(command), resizeCompanion: async (w, h) => void sizes.push([w, h]),
  };
  companion = new Companion(document.body, bridge, { notch, reducedMotion: true });
  await flush();
}
const isFolded = (): boolean => companion.element.hasAttribute("data-folded");
const width = (): number => sizes.at(-1)![0];
/** How wide the way out is on a real page. */
const STOP = 46;
const along = (part: HTMLElement): string => /^translateX\((.+)\)$/.exec(part.style.transform)![1]!;
/** The left edge of the way out, from the middle of the notch. It hangs on the notch, or by its right edge on the hollow. */
const stopsAt = (): number => { const at = along(exit()); return parseFloat(at.replace("calc(", "")) - (at.endsWith("- 100%)") ? STOP : 0); };
const lineAt = (): string => along(companion.element.querySelector<HTMLElement>(".view:not([inert])")!);
const input = (): HTMLTextAreaElement => companion.element.querySelector("textarea")!;
const exit = (): HTMLButtonElement => companion.element.querySelector<HTMLButtonElement>(".exit")!;
const tell = async (phase: Phase, epoch = 9): Promise<void> => { agent.events.emit({ type: "phase", phase, epoch }); await flush(); };

beforeEach(() => vi.useFakeTimers({ toFake: ["performance", "setTimeout", "clearTimeout"] }));
afterEach(() => { companion.destroy(); vi.useRealTimers(); vi.restoreAllMocks(); });

describe("the strip", () => {
  it("is little wider than the notch while he works and thinks, and holds the way out", async () => {
    for (const phase of ["thinking", "driving"] as const) {
      await open(phase);
      expect([isFolded(), exit().hidden, exit().textContent]).toEqual([true, false, "Stop"]);
      expect(width()).toBeLessThanOrEqual(320);
      companion.destroy();
      await open(phase, "move", null);
      expect(width()).toBeLessThanOrEqual(300);
      if (phase === "thinking") companion.destroy();
    }
  });

  it("is only for work: whoever is asked, told or heard finds the field at once", async () => {
    for (const [phase, scene, folds] of [["listening", "move", false], ["asking", "question", false], ["asking", "reply", false], ["done", "move", false], ["stuck", "stuck", false], ["yielded", "password", false], ["heads_up", "reply", true], ["yielded", "lesson", true], ["yielded", "learn", true]] as const) {
      await open(phase, scene);
      expect(isFolded(), `${phase} ${scene}`).toBe(folds);
      companion.destroy();
    }
    await open("driving");
  });

  it("grows when the pointer rests on it, not when it passes by, and shrinks by itself", async () => {
    await open("driving");
    point(true);
    vi.advanceTimersByTime(100);
    point(false);
    vi.advanceTimersByTime(2_000);
    expect(isFolded()).toBe(true);
    point(true);
    vi.advanceTimersByTime(200);
    expect(isFolded()).toBe(false);
    // A slip over the edge is no goodbye.
    point(false);
    vi.advanceTimersByTime(200);
    point(true);
    vi.advanceTimersByTime(2_000);
    expect(isFolded()).toBe(false);
    point(false);
    vi.advanceTimersByTime(600);
    expect(isFolded()).toBe(true);
    // Nobody moves the mouse any more, and the page below is needed.
    point(true);
    vi.advanceTimersByTime(9_000);
    expect(isFolded()).toBe(true);
  });

  it("shrinks under a forgotten pointer, also if that slipped over the edge before", async () => {
    await open("driving");
    point(true);
    vi.advanceTimersByTime(200);
    point(false);
    vi.advanceTimersByTime(200);
    point(true);
    vi.advanceTimersByTime(7_000);
    expect(isFolded()).toBe(false);
    vi.advanceTimersByTime(2_000);
    expect(isFolded()).toBe(true);
  });

  it("grows downwards only, so that Stop stays under a pointer that aims at it, and the line where it is read", async () => {
    vi.spyOn(HTMLButtonElement.prototype, "offsetWidth", "get").mockReturnValue(STOP);
    for (const notch of [{ width: 185, height: 32 }, null]) {
      for (const phase of ["driving", "thinking"] as const) {
        await open(phase, "move", notch);
        const small = [stopsAt(), lineAt(), width()];
        point(true);
        vi.advanceTimersByTime(200);
        expect([isFolded(), stopsAt(), lineAt(), width()], `${phase}, pointed at`).toEqual([false, ...small]);
        // Two seconds are all there is to stop it, so it must not have moved then either.
        agent.holdHeadsUp("reply");
        await flush();
        expect([companion.element.dataset.view, stopsAt(), width()]).toEqual(["heads-up", small[0], small[2]]);
        companion.destroy();
      }
    }
    await open("driving");
  });

  it("keeps the way out beside the notch, however wide the hollow is", async () => {
    vi.spyOn(HTMLButtonElement.prototype, "offsetWidth", "get").mockReturnValue(STOP);
    const places = new Set<number>();
    for (const [phase, scene] of [["listening", "move"], ["thinking", "move"], ["driving", "move"], ["asking", "question"], ["yielded", "lesson"], ["done", "move"], ["stuck", "stuck"]] as const) {
      await open(phase, scene);
      places.add(stopsAt());
      if (phase !== "stuck") companion.destroy();
    }
    expect([...places]).toEqual([185 / 2 + 6]);
  });

  it("grows when the keyboard comes to it, and shrinks when it goes", async () => {
    await open("driving");
    dispatchEvent(new Event("focus"));
    expect(isFolded()).toBe(false);
    dispatchEvent(new Event("blur"));
    expect(isFolded()).toBe(true);
  });

  it("takes a letter without a click, also the very first one", async () => {
    await open("thinking");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "n", bubbles: true, cancelable: true }));
    expect([input().value, document.activeElement === input(), isFolded()]).toEqual(["n", true, false]);
    expect(sent.at(-1)).toEqual({ type: "field", has_keyboard: true, has_words: true });
  });

  it("leads into the field with a click beside the button", async () => {
    await open("driving");
    exit().dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(isFolded()).toBe(true);
    companion.element.querySelector(".now")!.dispatchEvent(new Event("pointerdown", { bubbles: true, cancelable: true }));
    expect([isFolded(), document.activeElement === input()]).toEqual([false, true]);
  });

  it("shows the caret after a click on the line, also when the pointer has brought the field out before", async () => {
    await open("driving");
    point(true);
    vi.advanceTimersByTime(200);
    const press = (part: Element): boolean => part.dispatchEvent(new Event("pointerdown", { bubbles: true, cancelable: true }));
    expect(press(input()), "a click into the field sets the caret where it is").toBe(true);
    press(companion.element.querySelector(".mic")!);
    expect(document.activeElement === input()).toBe(false);
    press(companion.element.querySelector(".now")!);
    expect(document.activeElement === input()).toBe(true);
  });

  it("begins small, wherever the pointer and the keyboard were left", async () => {
    await open("listening");
    dispatchEvent(new Event("focus"));
    point(true);
    vi.advanceTimersByTime(500);
    await tell("thinking");
    expect(isFolded()).toBe(true);
  });

  it("stays as it is from one step to the next, and so does the way out", async () => {
    await open("thinking");
    point(true);
    vi.advanceTimersByTime(200);
    const before = exit();
    before.focus();
    await tell("driving");
    expect([isFolded(), exit() === before, document.activeElement === before]).toEqual([false, true, true]);
    before.click();
    expect(sent.at(-1)).toEqual({ type: "stop" });
    await tell("resting", 10);
    expect(before.hidden, "nothing is left beside the notch").toBe(true);
  });

  it("is read in order, and the field is in it even while nobody sees it", async () => {
    await open("driving");
    const order = [...companion.element.querySelectorAll(".view, .exit, textarea, .mic")].map((part) => part.classList[0]);
    expect(order).toEqual(["view", "exit", "piece-input", "mic"]);
    expect(companion.element.querySelector<HTMLElement>(".bar")!.hidden).toBe(false);
    expect(exit().getAttribute("aria-keyshortcuts")).toBe("Escape");
  });

  it("shows where macOS asks about the microphone, for as long as it does", async () => {
    await open("driving");
    companion.destroy();
    const bridge: Bridge = { ...mockBridge, onEvent: (handler) => agent.events.on(handler), onPermissions: (handler) => mockBridge.onPermissions((now) => handler({ ...now, microphone: "unknown" })), send: async () => {} };
    companion = new Companion(document.body, bridge, { notch: null, reducedMotion: true });
    await flush();
    expect(isFolded()).toBe(true);
    companion.element.querySelector<HTMLButtonElement>(".mic")!.click();
    expect([isFolded(), companion.element.querySelector(".bar-note")!.textContent!.length > 0]).toEqual([false, true]);
  });
});
