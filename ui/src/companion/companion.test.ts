import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bridge, UiCommand } from "../shared/bridge.ts";
import { MockAgent, mockBridge, type TaskScene } from "../shared/bridge-mock.ts";
import { Companion } from "./companion.ts";
import { putWords } from "../shared/words.ts";
import { ARMING_MS, BETWEEN_STEPS_MS } from "./state.ts";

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
    send: async (command) => { if (command.type !== "field") sent.push(command); },
    resizeCompanion: async (w, h) => void sizes.push([w, h]),
    ...more,
  };
  companion = new Companion(document.body, bridge, { notch: { width: 185, height: 32 }, reducedMotion: true });
  return agent;
}
const buttons = (): HTMLButtonElement[] => [...companion.element.querySelectorAll<HTMLButtonElement>(":is(.view:not([inert]), .bar) .btn, .exit")].filter((b) => !b.closest("[hidden]"));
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

describe("what has to be read", () => {
  afterEach(() => { vi.restoreAllMocks(); document.documentElement.style.fontSize = ""; });
  /** From the top of the display. He is drawn at 84 points, and made smaller from his feet up. */
  const tipAt = (scale: number): { head: number; feet: number } => {
    const style = (part: string): string => companion.element.querySelector<HTMLElement>(part)!.style.transform;
    const feet = parseFloat(/, ([-\d.]+)px\)$/.exec(style(".seat"))![1]!) + 84 * scale;
    return { feet, head: feet - 84 * scale * parseFloat(/ scale\(([\d.]+)/.exec(style(".sprout"))![1]!) };
  };

  it("is never under Tip, who sits on the card with his head on the display, with any notch and text size", async () => {
    // As the page lays it out: the sheet begins below the title, or lower if he needs more room.
    vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
      const head = parseFloat(companion.element.style.getPropertyValue("--head"));
      return this.classList.contains("sheet") ? Math.max(56, head) : 0;
    });
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(300);
    for (const [size, scale] of [["", 1], ["24px", 1.5], ["32px", 2]] as const) {
      document.documentElement.style.fontSize = size;
      open("asking", "reply");
      await flush();
      for (const notch of [{ width: 185, height: 32 }, null]) {
        companion.setNotch(notch);
        const sheet = (notch?.height ?? 0) + companion.element.querySelector<HTMLElement>(".sheet")!.offsetTop;
        const { head, feet } = tipAt(scale);
        expect(head, `${size} ${notch?.height}`).toBeGreaterThan(0);
        expect(feet - sheet, "only his feet touch it").toBeLessThan(5);
      }
      if (scale < 2) companion.destroy();
    }
  });

  it("leaves him his ears in a strip that is lower than he is", async () => {
    document.documentElement.style.fontSize = "24px";
    open("thinking", "move");
    await flush();
    for (const notch of [{ width: 185, height: 32 }, null]) {
      companion.setNotch(notch);
      expect(tipAt(1.5).head).toBeGreaterThan(0);
    }
  });

  it("says that there is more of it, until its end was seen", async () => {
    let high = 400;
    vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(() => high);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(200);
    for (const [phase, scene, part] of [["asking", "long", ".details"], ["done", "answer", ".answer"]] as const) {
      high = 400;
      open(phase, scene);
      await flush();
      const hint = companion.element.querySelector<HTMLElement>(".rest")!, text = companion.element.querySelector<HTMLElement>(part)!;
      expect([hint.hidden, hint.classList.contains("is-read")], scene).toEqual([false, false]);
      text.scrollTop = 200;
      text.dispatchEvent(new Event("scroll"));
      expect(hint.classList.contains("is-read")).toBe(true);
      companion.destroy();
      high = 200;
      open(phase, scene);
      await flush();
      expect(companion.element.querySelector<HTMLElement>(".rest")!.hidden, "all of it is there").toBe(true);
      if (scene === "long") companion.destroy();
    }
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
    expect(named("Allow Figma").previousElementSibling?.textContent, "it stands beside what it is for").toBe("Let me in, and I’ll finish this.");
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

describe("a lesson", () => {
  const title = (): string | null | undefined => companion.element.querySelector(".view:not([inert]) h1")?.textContent;

  it("shows the step, and leaves the keyboard to the app the person works in", async () => {
    const outside = document.body.appendChild(document.createElement("button"));
    outside.focus();
    open("yielded", "lesson");
    await flush();
    expect([companion.element.dataset.view, title()]).toEqual(["lesson", "Click “Appearance”"]);
    expect(document.activeElement).toBe(outside);
    outside.remove();
    named("Next").click();
    named("Do it for me").click();
    named("Stop").click();
    expect(sent).toEqual([{ type: "resume" }, { type: "do_it_for_me" }, { type: "stop" }]);
  });

  it("explains itself twice, and gives the reason for a step when there is one", async () => {
    const agent = open("yielded", "lesson");
    const step = async (number: number, say = ""): Promise<string | null | undefined> => {
      agent.events.emit({ type: "phase", phase: "thinking", epoch: 9 });
      if (say) agent.events.emit({ type: "say", text: say });
      agent.events.emit({ type: "phase", phase: "yielded", epoch: 9 });
      agent.events.emit({ type: "your_turn", id: `s${number}`, number, text: "Click “Dark”" });
      await flush();
      return companion.element.querySelector(".view-lesson .quiet")?.textContent;
    };
    await flush();
    expect([await step(2), await step(3), await step(4, "Everything turns dark.")]).toEqual(["Step 2. I’ll go on when you’ve done it.", "Step 3", "Everything turns dark."]);
  });

  it("keeps the last step for a moment, then says that it is looking for the next", async () => {
    const agent = open("yielded", "lesson");
    await flush();
    agent.events.emit({ type: "phase", phase: "thinking", epoch: 9 });
    await flush();
    vi.advanceTimersByTime(BETWEEN_STEPS_MS - 100);
    agent.events.emit({ type: "say", text: "Now the colours." });
    await flush();
    expect(title()).toBe("Click “Appearance”");
    // Something new in between does not make it stay longer.
    vi.advanceTimersByTime(101);
    expect([companion.element.dataset.view, title()]).toEqual(["thinking", "Finding the next step"]);
  });
});

describe("watching the person", () => {
  it("shows the newest step, and Escape stays with the app that is being shown", async () => {
    const agent = open("yielded", "learn");
    await flush();
    expect(companion.element.querySelector(".view-learning .quiet")?.textContent).toBe("3. Type “Sam” into “To:”");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(sent).toEqual([]);
    named("That’s it").click();
    named("Forget it").click();
    expect(sent).toEqual([{ type: "resume" }, { type: "stop" }]);
    agent.events.emit({ type: "learning", steps: 0, last: "" });
    await flush();
    expect(buttons().map((b) => b.textContent)).toEqual(["Forget it"]);
  });
});

describe("something to remember", () => {
  it("comes in quietly under the result, and is kept with one press", async () => {
    const agent = open("done", "move");
    await flush();
    agent.events.emit({ type: "offer", id: "o1", text: "When I say Sam, I mean Sam Okafor" });
    await flush();
    expect([companion.element.dataset.view, companion.element.querySelector(".offer p")?.textContent]).toEqual(["done", "Remember “When I say Sam, I mean Sam Okafor”?"]);
    named("Remember").focus();
    named("Remember").click();
    expect(sent).toEqual([{ type: "remember", id: "o1" }]);
    expect(buttons().map((b) => b.textContent)).toEqual(["Close"]);
    expect(document.activeElement?.textContent).toBe("Close");
    agent.events.emit({ type: "drawing", on: true });
    await flush();
    expect(companion.element.querySelector(".offer p")?.textContent).toBe("I’ll remember that");
  });
});

describe("waiting for something", () => {
  it("can be given up from the notice, one thing at a time", async () => {
    open("done", "wait");
    await flush();
    expect(companion.element.querySelector(".view-waiting h1")?.textContent).toBe("I’ll click “Join” when it appears in Zoom");
    named("Stop waiting").click();
    expect(sent).toEqual([{ type: "stop_waiting", id: "w-1" }, { type: "dismiss" }]);
    expect(companion.element.dataset.view).toBe("hidden");
  });

  it("is listed while Tip listens, each with its own way out", async () => {
    const agent = open("listening", "wait");
    await flush();
    agent.events.emit({ type: "waits", items: [{ id: "a", words: "The download" }, { id: "b", words: "“Join” in Zoom" }] });
    await flush();
    const ends = buttons().filter((b) => b.textContent === "Stop waiting");
    expect(ends.map((b) => document.getElementById(b.getAttribute("aria-describedby")!)?.textContent)).toEqual(["The download", "“Join” in Zoom"]);
    ends[1]!.click();
    expect(sent).toEqual([{ type: "stop_waiting", id: "b" }]);
    agent.events.emit({ type: "waits", items: [] });
    await flush();
    expect(companion.element.querySelector<HTMLElement>(".waits")!.hidden).toBe(true);
  });

  it("shows its result also when another one is on screen", async () => {
    const agent = open("done", "move");
    await flush();
    agent.events.emit({ type: "happened", request: "Click Join when it appears" });
    agent.events.emit({ type: "finished", summary: "Clicked “Join” in Zoom", verified: true, seconds: 1, steps: 1 });
    await flush();
    expect(companion.element.querySelector(".view:not([inert]) h1 bdi")?.textContent).toBe("Clicked “Join” in Zoom");
  });
});

describe("other languages", () => {
  afterEach(() => putWords("en", {}));

  it("keep what comes from people and apps in its own order", async () => {
    putWords("he", {});
    for (const [phase, scene] of [["driving", "move"], ["done", "reply"], ["yielded", "password"], ["yielded", "lesson"], ["done", "wait"], ["asking", "question"], ["stuck", "stuck"]] as const) {
      open(phase, scene);
      await flush();
      expect(companion.element.querySelector(".view:not([inert]) :is(h1, p) bdi"), `${phase} ${scene}`).not.toBeNull();
      if (scene !== "stuck") companion.destroy();
    }
  });
});

describe("other states", () => {
  it("ends no wait when the notice about it is closed", async () => {
    const agent = open("thinking", "move");
    await flush();
    agent.events.emit({ type: "waits", items: [{ id: "w1", words: "I’ll tell you when the download is done" }] });
    agent.events.emit({ type: "phase", phase: "done", epoch: 9 });
    await flush();
    expect(companion.element.querySelector(".view-waiting h1")?.textContent).toBe("I’ll tell you when the download is done");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(sent).toEqual([{ type: "dismiss" }]);
  });

  it("always offers Stop while it works", async () => {
    for (const phase of ["thinking", "driving"] as const) {
      open(phase, "move");
      await flush();
      named("Stop").click();
      expect(sent).toEqual([{ type: "stop" }]);
      if (phase === "thinking") companion.destroy();
    }
  });

  it("says that the microphone is still open after a request, for as long as it is", async () => {
    const agent = open("done", "move");
    await flush();
    const hint = (): string => companion.element.querySelector("textarea")!.placeholder;
    expect(hint()).toBe("What’s next?");
    agent.events.emit({ type: "microphone", open: true });
    await flush();
    expect(hint()).toBe("I’m still listening.");
    agent.events.emit({ type: "microphone", open: false });
    await flush();
    expect(hint()).toBe("What’s next?");
    // Waiting for his name is not the same as listening.
    agent.events.emit({ type: "name_watch", on: true, off: null });
    agent.events.emit({ type: "microphone", open: true });
    await flush();
    expect(hint()).toBe("What’s next?");
  });

  it("says that a film keeps it closed, also while he works", async () => {
    const agent = open("done", "move");
    await flush();
    agent.events.emit({ type: "playing", on: true });
    await flush();
    expect(companion.element.querySelector("textarea")!.placeholder).toBe("I’m not listening while this plays.");
    companion.destroy();
    for (const phase of ["thinking", "driving"] as const) {
      const agent = open(phase, "move");
      const sign = (): HTMLElement => companion.element.querySelector<HTMLElement>(".now .mic-sign")!;
      await flush();
      expect(sign().hidden).toBe(true);
      agent.events.emit({ type: "microphone", open: true });
      await flush();
      expect([sign().hidden, sign().hasAttribute("data-on"), sign().getAttribute("aria-label")]).toEqual([false, true, "I’m still listening."]);
      agent.events.emit({ type: "microphone", open: false });
      agent.events.emit({ type: "playing", on: true });
      await flush();
      expect([sign().hidden, sign().hasAttribute("data-on"), sign().getAttribute("aria-label")]).toEqual([false, false, "I’m not listening while this plays."]);
      agent.events.emit({ type: "playing", on: false });
      await flush();
      expect(sign().hidden).toBe(true);
      if (phase === "thinking") companion.destroy();
    }
  });

  it("shows nothing at rest and asks for the size of the notch", async () => {
    open("resting", "move");
    await flush();
    expect(companion.element.dataset.view).toBe("hidden");
    expect(sizes.at(-1)).toEqual([185, 32]);
  });
});
