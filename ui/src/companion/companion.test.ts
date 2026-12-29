import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bridge, UiCommand } from "../shared/bridge.ts";
import { MockAgent, mockBridge, type TaskScene } from "../shared/bridge-mock.ts";
import { Companion } from "./companion.ts";
import { ARMING_MS } from "./state.ts";

let companion: Companion;
let sent: UiCommand[];
const sizes: [number, number][] = [];

type Held = Parameters<MockAgent["hold"]>[0] | "heads_up";

function open(phase: Held, scene: TaskScene, more: Partial<Bridge> = {}): MockAgent {
  const agent = new MockAgent(scene);
  if (phase === "heads_up") agent.holdHeadsUp(scene);
  else agent.hold(phase, scene);
  sent = [];
  const bridge: Bridge = {
    ...mockBridge,
    onEvent: (handler) => agent.events.on(handler),
    onSignal: (handler) => agent.signal.on(handler),
    send: async (command) => void sent.push(command),
    resizeCompanion: async (w, h) => void sizes.push([w, h]),
    ...more,
  };
  companion = new Companion(document.body, bridge, { notch: { width: 185, height: 32 }, reducedMotion: true });
  return agent;
}
const buttons = (): HTMLButtonElement[] => [...companion.element.querySelectorAll<HTMLButtonElement>(".view:not([inert]) button:not([hidden])")];
const named = (name: string): HTMLButtonElement => buttons().find((b) => b.textContent === name)!;
const flush = async (): Promise<void> => { await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); };

beforeEach(() => vi.useFakeTimers({ toFake: ["performance", "setTimeout", "clearTimeout"] }));
afterEach(() => { companion.destroy(); vi.useRealTimers(); });

/** A bridge whose answers never arrive. */
function lose(scene: TaskScene, phase: Parameters<MockAgent["hold"]>[0]): void {
  const agent = new MockAgent(scene);
  agent.hold(phase, scene);
  const bridge: Bridge = { ...mockBridge, onEvent: (h) => agent.events.on(h), onSignal: (h) => agent.signal.on(h), send: () => Promise.reject("The engine has stopped."), resizeCompanion: async () => {} };
  companion = new Companion(document.body, bridge, { notch: null, reducedMotion: true });
}

describe("a small display", () => {
  it("knows how much room there is, so that the answers never lie below the edge", async () => {
    open("asking", "long");
    await flush();
    expect(companion.element.style.getPropertyValue("--room")).toBe(`${screen.height - 32 - 30}px`);
  });
});

describe("lost commands", () => {
  it("keeps the question open and lets the person answer again", async () => {
    lose("reply", "asking");
    await flush();
    vi.advanceTimersByTime(ARMING_MS + 1);
    named("Send").click();
    await flush();
    expect(companion.element.querySelector(".lost")?.textContent).toMatch(/answer again/);
    expect(named("Send").hasAttribute("aria-disabled")).toBe(false);
  });

  it("says so when anything else is lost", async () => {
    lose("move", "driving");
    await flush();
    named("Stop").click();
    await flush();
    await flush();
    expect(companion.element.querySelector(".view:not([inert]) h1")?.textContent).toBe("That did not reach Tip");
    expect(companion.element.textContent).toContain("The engine has stopped.");
  });
});

describe("listening", () => {
  it("can be stopped with a button", async () => {
    open("listening", "move");
    await flush();
    named("Stop").click();
    expect(sent).toEqual([{ type: "stop" }]);
  });
});

describe("a heads-up", () => {
  const shown = (): string | null | undefined => companion.element.querySelector(".view:not([inert]) h1")?.textContent;

  it("says what is about to happen, with nothing to answer but Stop", async () => {
    open("heads_up", "reply");
    await flush();
    expect(companion.element.dataset.view).toBe("heads-up");
    expect(shown()).toBe("Sending to Sam");
    expect(buttons().map((b) => b.textContent)).toEqual(["Stop"]);
    expect(companion.element.querySelector('.companion > [role="alert"]')?.textContent).toContain("Sending to Sam in Mail");
    named("Stop").click();
    expect(sent).toEqual([{ type: "stop" }]);
  });

  it("stops on Escape", async () => {
    open("heads_up", "reply");
    await flush();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(sent).toEqual([{ type: "stop" }]);
  });

  it("gives way to the work once it goes ahead", async () => {
    const agent = open("heads_up", "reply");
    await flush();
    agent.events.emit({ type: "heads_up_over", id: "h-send-1", went_ahead: true });
    await flush();
    expect(companion.element.dataset.view).toBe("driving");
    expect(shown()).toBe("Sending to Sam");
  });
});

describe("approval", () => {
  it("starts on the safe choice", async () => {
    open("asking", "reply");
    await flush();
    expect(document.activeElement?.textContent).toBe("Don’t send");
  });

  it("ignores a press that was meant for something else, then takes exactly one", async () => {
    open("asking", "reply");
    await flush();
    named("Send").click();
    expect(sent).toEqual([]);
    vi.advanceTimersByTime(ARMING_MS + 1);
    named("Send").click();
    named("Send").click();
    named("Don’t send").click();
    expect(sent).toEqual([{ type: "approve", id: "send-1" }]);
  });

  it("does not let a held key press a button", async () => {
    open("asking", "reply");
    await flush();
    vi.advanceTimersByTime(ARMING_MS + 1);
    const held = new KeyboardEvent("keydown", { key: "Enter", repeat: true, bubbles: true, cancelable: true });
    named("Send").dispatchEvent(held);
    expect(held.defaultPrevented).toBe(true);
  });

  it("declines on Escape", async () => {
    open("asking", "reply");
    await flush();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(sent).toEqual([{ type: "decline", id: "send-1" }]);
  });

  it("says when the words came from the screen, on the card and to VoiceOver", async () => {
    open("asking", "screen");
    await flush();
    expect(companion.element.querySelector(".from-screen")?.textContent).toContain("not from you");
    expect(companion.element.querySelector('.companion > [role="alert"]')?.textContent).toContain("came from the screen");
  });
});

describe("when Tip cannot go on alone", () => {
  const title = (): string | null | undefined => companion.element.querySelector(".view:not([inert]) h1")?.textContent;

  it("hands over what only the person may do, and goes on when they say so", async () => {
    open("yielded", "password");
    await flush();
    expect(title()).toBe("Your turn");
    expect(companion.element.textContent).toContain("Type it in");
    named("I’ve done it").click();
    expect(sent).toEqual([{ type: "resume" }]);
  });

  it("offers the macOS prompt for the one app that is held back", async () => {
    const allowed: string[] = [];
    open("stuck", "stuck", { allowApp: async (id) => void allowed.push(id) });
    await flush();
    expect(title()).toBe("macOS keeps me out of Figma");
    named("Allow Figma").click();
    named("Try again").click();
    expect(allowed).toEqual(["com.figma.Desktop"]);
    expect(sent).toEqual([{ type: "resume" }]);
  });

  it("opens the right page of System Settings for a missing permission", async () => {
    const opened: string[] = [];
    const agent = open("resting", "move", { openPermissionSettings: async (kind) => void opened.push(kind) });
    await flush();
    agent.events.emit({ type: "phase", phase: "stuck", epoch: 9 });
    agent.events.emit({ type: "problem", title: "I could not hear you", fix: "Microphone access is off.", permission: "microphone" });
    await flush();
    named("Open System Settings").click();
    expect(opened).toEqual(["microphone"]);
  });

  it("closes on Escape and tells Rust that it was read", async () => {
    open("stuck", "stuck");
    await flush();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(companion.element.dataset.view).toBe("hidden");
    expect(sent).toEqual([{ type: "dismiss" }]);
  });
});

describe("other states", () => {
  it("always offers Stop while it works", async () => {
    for (const phase of ["thinking", "driving"] as const) {
      open(phase, "move");
      await flush();
      named("Stop").click();
      expect(sent).toEqual([{ type: "stop" }]);
      if (phase === "thinking") companion.destroy();
    }
  });

  it("sends typed text with Return, but not while an input method is composing", async () => {
    open("listening", "move");
    await flush();
    const input = companion.element.querySelector("textarea")!;
    input.value = "Open Notes";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", isComposing: true, bubbles: true, cancelable: true }));
    expect(sent).toEqual([]);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    expect(sent).toEqual([{ type: "submit", text: "Open Notes" }]);
  });

  it("says that the microphone is still open after a request, for as long as it is", async () => {
    const agent = open("done", "move");
    await flush();
    const ears = () => companion.element.querySelector<HTMLElement>(".view-done .ears")!.hidden;
    expect(ears()).toBe(true);
    agent.events.emit({ type: "microphone", open: true });
    await flush();
    expect(ears()).toBe(false);
    agent.events.emit({ type: "microphone", open: false });
    await flush();
    expect(ears()).toBe(true);
  });

  it("shows nothing at rest and asks for the size of the notch", async () => {
    open("resting", "move");
    await flush();
    expect(companion.element.dataset.view).toBe("hidden");
    expect(sizes.at(-1)).toEqual([185, 32]);
  });
});
