import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bridge, Permissions, PermissionState, Phase, Settings, UiCommand, UiEvent } from "../shared/bridge.ts";
import { MockAgent, mockBridge, type TaskScene } from "../shared/bridge-mock.ts";
import { Companion } from "./companion.ts";

/** The field below everything that Tip shows, and the microphone button in it. The panel has the keyboard. */
let companion: Companion;
let agent: MockAgent;
let sent: UiCommand[];
let turn: (microphone_off: boolean) => void;
let allow: (microphone: PermissionState) => void;

const flush = async (): Promise<void> => { for (let i = 0; i < 4; i++) await Promise.resolve(); };
interface Start { phase?: Phase; scene?: TaskScene; off?: boolean; access?: PermissionState }
async function open({ phase = "listening", scene = "move", off = false, access = "granted" }: Start = {}): Promise<void> {
  agent = new MockAgent(scene, 1, undefined, () => off || access !== "granted");
  if (phase !== "resting") agent.hold(phase, scene);
  sent = [];
  const bridge: Bridge = {
    ...mockBridge,
    onEvent: (handler) => agent.events.on(handler),
    onSignal: (handler) => agent.signal.on(handler),
    onSettings: (handler: (s: Settings) => void) => mockBridge.onSettings((now) => {
      turn = (microphone_off) => handler({ ...now, microphone_off });
      turn(off);
    }),
    onPermissions: (handler: (p: Permissions) => void) => mockBridge.onPermissions((now) => {
      allow = (microphone) => handler({ ...now, microphone });
      allow(access);
    }),
    send: async (command) => void sent.push(command),
    resizeCompanion: async () => {},
  };
  companion = new Companion(document.body, bridge, { notch: { width: 185, height: 32 }, reducedMotion: true });
  await flush();
  dispatchEvent(new Event("focus"));
  sent = sent.filter((c) => c.type !== "field");
}
const tell = async (...events: UiEvent[]): Promise<void> => { events.forEach((e) => agent.events.emit(e)); await flush(); };
const phase = (name: Phase, epoch = 9): UiEvent => ({ type: "phase", phase: name, epoch });
const microphone = (open: boolean): UiEvent => ({ type: "microphone", open });
const view = (): string => companion.element.dataset.view!;
const bar = (): HTMLElement => companion.element.querySelector<HTMLElement>(".bar")!;
const input = (): HTMLTextAreaElement => bar().querySelector("textarea")!;
const button = (): HTMLButtonElement => bar().querySelector<HTMLButtonElement>(".mic")!;
const name = (): string => button().getAttribute("aria-label")!;
const seen = (): string[] => [...companion.element.querySelectorAll<HTMLElement>(":is(.view:not([inert]), .bar) .btn")].filter((b) => !b.closest("[hidden]")).map((b) => b.textContent!);
const press = (words: string): void => [...companion.element.querySelectorAll<HTMLElement>(":is(.view:not([inert]), .bar) .btn")].find((b) => b.textContent === words)!.click();
const said = (): string => companion.element.querySelector('.companion > [role="status"]')!.textContent!;
const told = (): UiCommand[] => sent.filter((c) => c.type !== "field");
/** What Rust was told about the field, as "keyboard words". */
const field = (): string[] => sent.flatMap((c) => (c.type === "field" ? [`${c.has_keyboard} ${c.has_words}`] : []));
const write = (text: string): void => {
  input().value = text;
  input().dispatchEvent(new Event("input", { bubbles: true }));
};
const key = (pressed: string, more: KeyboardEventInit = {}, on: EventTarget = input()): KeyboardEvent => {
  const e = new KeyboardEvent("keydown", { key: pressed, bubbles: true, cancelable: true, ...more });
  on.dispatchEvent(e);
  return e;
};

const { animate } = Element.prototype;
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["performance", "setTimeout", "clearTimeout"] });
  // Closing and opening again within a moment cancels a movement, which this pretended browser takes for an error.
  Object.assign(Element.prototype, { animate: undefined });
});
afterEach(() => { companion.destroy(); Object.assign(Element.prototype, { animate }); vi.useRealTimers(); });

describe("the field", () => {
  it("is always there, in one place, with the microphone button beside it", async () => {
    for (const [shown, scene, label] of [
      ["listening", "move", "Or type it here"], ["thinking", "move", "Tell me what to change"], ["driving", "move", "Tell me what to change"],
      ["asking", "question", "Your answer"], ["asking", "reply", "Tell me what to change"], ["yielded", "takeover", "Tell me what to change"],
      ["yielded", "lesson", "Tell me what to change"], ["yielded", "learn", "Tell me more about it"], ["done", "move", "What’s next?"],
      ["done", "wait", "What’s next?"], ["stuck", "stuck", "What’s next?"],
    ] as const) {
      await open({ phase: shown, scene });
      expect(bar().hidden, `${shown} ${scene}`).toBe(false);
      expect(input().labels?.[0]?.textContent, `${shown} ${scene}`).toBe(label);
      expect(companion.element.querySelectorAll("textarea, .mic")).toHaveLength(2);
      expect(button().tabIndex).toBe(0);
      companion.destroy();
    }
    await open({ phase: "resting" });
    expect(bar().hidden).toBe(true);
  });

  it("takes the focus only where it is what comes next", async () => {
    for (const [shown, scene, takes] of [["listening", "move", true], ["asking", "question", true], ["driving", "move", false], ["done", "move", false], ["asking", "reply", false]] as const) {
      await open({ phase: shown, scene });
      expect(document.activeElement === input(), `${shown} ${scene}`).toBe(takes);
      companion.destroy();
    }
    await open({ off: true });
    expect(document.activeElement).toBe(input());
  });

  it("sends with Return, once", async () => {
    await open({ off: true });
    write("Open Notes");
    expect(seen()).toEqual(["Do it", "Close"]);
    expect(key("Enter").defaultPrevented).toBe(true);
    key("Enter", { repeat: true });
    expect(told()).toEqual([{ type: "submit", text: "Open Notes" }]);
    expect(input().value).toBe("");
  });

  it("does nothing with an empty Return", async () => {
    await open({ off: true });
    key("Enter");
    write("  \n ");
    key("Enter");
    expect(told()).toEqual([]);
  });

  it("leaves Shift and Return, and an input method, to themselves", async () => {
    await open();
    write("にほん");
    expect(key("Enter", { shiftKey: true }).defaultPrevented).toBe(false);
    key("Enter", { isComposing: true });
    // WebKit ends the composition first, and the key only tells by its number.
    key("Enter", { keyCode: 229 } as KeyboardEventInit);
    key("Escape", { isComposing: true });
    expect(told()).toEqual([]);
  });

  it("keeps several lines, and turns around with the first letter", async () => {
    await open();
    expect(input().dir).toBe("");
    write("קנה חלב\nולחם");
    expect(input().dir).toBe("auto");
    key("Enter");
    expect(sent.at(-1)).toEqual({ type: "submit", text: "קנה חלב\nולחם" });
  });

  it("sends him away with one Escape", async () => {
    await open({ off: true });
    write("Open No");
    key("Escape", {}, document);
    expect(sent.at(-1)).toEqual({ type: "stop" });
    await tell(phase("resting"));
    expect([view(), bar().hidden]).toEqual(["hidden", true]);
  });

  it("answers a question, and keeps it on screen until then", async () => {
    await open({ phase: "asking", scene: "question" });
    expect(seen()).toEqual(["Stop"]);
    write("Thursday");
    expect([view(), seen()]).toEqual(["question", ["Answer", "Stop"]]);
    key("Enter");
    expect(told()).toEqual([{ type: "answer", id: "q-1", text: "Thursday" }]);
  });

  it("keeps the words when Tip goes on to something else", async () => {
    await open({ phase: "done" });
    input().focus();
    write("And then");
    await tell(phase("stuck", 10), { type: "problem", title: "Hm", fix: "Try again", permission: null });
    expect([view(), input().value]).toEqual(["stuck", "And then"]);
    expect(document.activeElement).toBe(input());
  });
});

describe("a letter without a click", () => {
  it("arrives, whatever has the focus", async () => {
    for (const [shown, scene] of [["listening", "move"], ["done", "move"], ["yielded", "takeover"], ["asking", "reply"]] as const) {
      await open({ phase: shown, scene });
      (document.activeElement as HTMLElement).blur();
      expect(key("n", {}, document).defaultPrevented).toBe(true);
      key("o", {}, document);
      expect([input().value, document.activeElement === input()], `${shown} ${scene}`).toEqual(["no", true]);
      expect(field(), `${shown} ${scene}`).toContain("true true");
      companion.destroy();
    }
  });

  it("is no shortcut, and Space presses the button it is on", async () => {
    await open({ phase: "done" });
    key("v", { metaKey: true }, document);
    key("Tab", {}, document);
    key(" ", {}, companion.element.querySelector(".btn")!);
    expect(input().value).toBe("");
  });

  it("is kept when it came just before the field did", async () => {
    await open({ phase: "resting", off: true });
    key("w", {}, document);
    key("h", {}, document);
    vi.advanceTimersByTime(200);
    await tell(phase("listening"));
    expect([input().value, field()]).toEqual(["wh", ["true true"]]);
    // Those of long ago were for something else.
    key("Escape", {}, document);
    await tell(phase("resting", 10));
    key("x", {}, document);
    vi.advanceTimersByTime(2000);
    await tell(phase("listening", 11));
    expect(input().value).toBe("");
  });
});

describe("typing while he listens", () => {
  it("closes the microphone with the first letter, and he reads along", async () => {
    await open();
    expect([view(), name()]).toEqual(["listening", "Microphone, on"]);
    write("O");
    expect(field()).toEqual(["true true"]);
    expect([view(), name(), input().value]).toEqual(["writing", "Microphone, off", "O"]);
    expect(said()).toBe("The microphone is off.");
    expect(document.activeElement).toBe(input());
    write("Open");
    expect(field(), "once").toHaveLength(1);
  });

  it("listens again when the letters are gone, and not in the moment between two attempts", async () => {
    await open();
    write("O");
    await tell(microphone(false));
    write("");
    vi.advanceTimersByTime(300);
    write("T");
    vi.advanceTimersByTime(2000);
    expect(field()).toEqual(["true true"]);
    write("");
    vi.advanceTimersByTime(700);
    expect(field()).toEqual(["true true", "true false"]);
    expect(view()).toBe("listening");
  });

  it("listens again when they look elsewhere, and keeps the words for when they come back", async () => {
    await open();
    write("Send this to Sam: ");
    await tell(microphone(false));
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(500);
    dispatchEvent(new Event("focus"));
    vi.advanceTimersByTime(5000);
    expect(field()).toEqual(["true true"]);
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(1100);
    expect([field().at(-1), view(), input().value]).toEqual(["false true", "listening", "Send this to Sam: "]);
    dispatchEvent(new Event("focus"));
    expect([field().at(-1), view()]).toEqual(["true true", "writing"]);
  });

  it("stays off once something is sent", async () => {
    await open();
    write("Open Notes");
    key("Enter");
    expect(name()).toBe("Microphone, off");
    turn(true);
    await tell(phase("thinking"), phase("resting"));
    await tell(phase("listening", 10));
    expect([view(), name()]).toEqual(["writing", "Microphone, off"]);
  });

  it("leaves a result where it is, and he reads what comes next below it", async () => {
    await open({ phase: "done" });
    await tell(microphone(true));
    expect(name()).toBe("Microphone, on");
    input().focus();
    write("And");
    await tell(microphone(false));
    expect([view(), name(), seen()]).toEqual(["done", "Microphone, off", ["Do it", "Close"]]);
    write("");
    vi.advanceTimersByTime(700);
    expect(field().at(-1)).toBe("true false");
  });
});

describe("the microphone button", () => {
  it("says which it is and what a press does, and shows it without a colour", async () => {
    await open();
    expect([name(), button().title, button().hasAttribute("data-on")]).toEqual(["Microphone, on", "Turn it off, and type", true]);
    turn(true);
    expect([name(), button().title, button().hasAttribute("data-on")]).toEqual(["Microphone, off", "Turn it on, and talk to me", false]);
    expect(button().querySelector(".mic-slash")).not.toBeNull();
  });

  it("turns the microphone off while he listens, and leaves the field ready", async () => {
    await open();
    button().click();
    expect(told()).toEqual([{ type: "microphone", on: false }]);
    expect([view(), name(), said()]).toEqual(["writing", "Microphone, off", "The microphone is off."]);
    expect(document.activeElement).toBe(input());
  });

  it("turns it on in every state with one press, and puts aside what was written", async () => {
    for (const [shown, scene] of [["listening", "move"], ["driving", "move"], ["asking", "question"], ["yielded", "takeover"], ["done", "move"], ["stuck", "stuck"]] as const) {
      await open({ phase: shown, scene, off: true });
      expect(name(), shown).toBe("Microphone, off");
      button().click();
      expect(told(), shown).toEqual([{ type: "microphone", on: true }]);
      companion.destroy();
    }
    await open({ off: true });
    write("Tell Sam that");
    button().click();
    expect([view(), name(), said(), input().value]).toEqual(["listening", "Microphone, on", "Listening", ""]);
    button().click();
    key("ArrowUp");
    expect(input().value).toBe("Tell Sam that");
  });

  it("is never on for his name alone", async () => {
    await open({ phase: "done" });
    await tell({ type: "name_watch", on: true, off: null }, microphone(true));
    expect(name()).toBe("Microphone, off");
  });
});

describe("a microphone that macOS keeps from him", () => {
  const note = (): string => bar().querySelector(".bar-note")!.textContent!;

  it("is no problem: there is a field, and nothing else is said", async () => {
    for (const access of ["unknown", "denied"] as const) {
      await open({ access });
      expect([view(), name(), note()]).toEqual(["writing", "Microphone, off", ""]);
      expect(companion.element.textContent).not.toMatch(/may not|System Settings/);
      companion.destroy();
    }
  });

  it("is asked for with one press, which says where to look", async () => {
    await open({ access: "unknown" });
    button().click();
    expect(told()).toEqual([{ type: "microphone", on: true }]);
    expect([view(), name()]).toEqual(["writing", "Microphone, off"]);
    expect(note()).toContain("Your Mac is asking you now");
    expect(bar().querySelector(".bar-note")!.getAttribute("role")).toBe("status");
    // The window of macOS has the keyboard meanwhile.
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(20_000);
    expect(told()).toHaveLength(1);
    allow("granted");
    expect([view(), note()]).toEqual(["listening", ""]);
  });

  it("leads to the switch where macOS would not ask again, and says no more once they have answered", async () => {
    await open({ access: "denied" });
    button().click();
    expect(note()).toContain("Turn on Tippamitt there, under “Microphone”");
    companion.destroy();
    await open({ access: "unknown" });
    button().click();
    allow("denied");
    expect([view(), note()]).toEqual(["writing", ""]);
  });
});

describe("the arrow up", () => {
  it("brings back the last request, and only into an empty field", async () => {
    await open({ off: true });
    expect(key("ArrowUp").defaultPrevented).toBe(false);
    write("Open Notes");
    key("Enter");
    await tell(phase("thinking"), phase("resting"), phase("listening", 10));
    expect(input().value).toBe("");
    key("ArrowUp");
    expect(input().value).toBe("Open Notes");
    write("Open Notes, then Mail");
    expect(key("ArrowUp").defaultPrevented).toBe(false);
    expect(input().value).toBe("Open Notes, then Mail");
  });

  it("brings back what was written and not sent", async () => {
    await open({ off: true });
    write("Tell Sam that");
    await tell(phase("resting"), phase("listening", 10));
    expect(input().value).toBe("");
    key("ArrowUp");
    expect(input().value).toBe("Tell Sam that");
  });
});

describe("while he works", () => {
  it("adds to the task, or lets it go on", async () => {
    await open({ phase: "driving", off: true });
    await tell(phase("listening"));
    expect(input().labels?.[0]?.textContent).toBe("What should I change?");
    expect(seen()).toEqual(["Stop", "Carry on"]);
    write("only the first three");
    expect(seen()).toEqual(["Do it", "Stop"]);
    write("");
    press("Carry on");
    expect(told()).toEqual([{ type: "resume" }]);
  });

  it("leaves more time to begin anew, because the work goes on after that", async () => {
    await open({ phase: "driving", off: true });
    input().focus();
    write("stpo");
    expect(field().at(-1)).toBe("true true");
    await tell(phase("listening"));
    write("");
    vi.advanceTimersByTime(2_500);
    expect(field().at(-1)).toBe("true true");
    vi.advanceTimersByTime(600);
    expect(field().at(-1)).toBe("true false");
  });

  it("says what he waits for after words that were never sent, which are still there", async () => {
    await open({ phase: "driving", off: true });
    await tell(phase("listening"));
    write("not that");
    await tell({ type: "say", text: "You wrote something and did not send it." }, phase("yielded"));
    expect(companion.element.querySelector(".view-yielded h1")!.textContent).toBe("I’m waiting for you");
    expect([seen(), input().value]).toEqual([["Do it", "Stop", "Carry on"], "not that"]);
  });
});

describe("words that Tip goes on without", () => {
  it("are put aside, and Rust hears of it first, because he may need the keyboard", async () => {
    for (const [shown, scene, words, type] of [["asking", "reply", "Send", "approve"], ["asking", "reply", "Don’t send", "decline"], ["yielded", "takeover", "Carry on", "resume"], ["yielded", "lesson", "Do it for me", "do_it_for_me"]] as const) {
      await open({ phase: shown, scene });
      input().focus();
      sent = [];
      write("wait");
      vi.advanceTimersByTime(700);
      press(words);
      expect(sent.map((c) => c.type), words).toEqual(["field", "field", type]);
      expect([field().at(-1), input().value], words).toEqual(["true false", ""]);
      key("ArrowUp");
      expect(input().value, words).toBe("wait");
      companion.destroy();
    }
    await open({ phase: "done" });
    input().focus();
    write("wait");
    press("Close");
    expect([view(), field().at(-1)]).toEqual(["hidden", "false false"]);
  });
});

describe("a field that nobody uses", () => {
  const rests = (): boolean => sent.some((c) => c.type === "stop_listening");

  it("goes soon when they look elsewhere, unless they come back", async () => {
    await open({ off: true });
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(500);
    dispatchEvent(new Event("focus"));
    vi.advanceTimersByTime(5000);
    expect(rests()).toBe(false);
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(1100);
    expect(rests()).toBe(true);
  });

  it("stays much longer with words in it, for whoever fetches something to paste", async () => {
    await open({ off: true });
    write("Send this to Sam: ");
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(120_000);
    expect(rests()).toBe(false);
    vi.advanceTimersByTime(200_000);
    expect(rests()).toBe(true);
  });

  it("does not stay for ever in front of nobody", async () => {
    await open({ off: true });
    vi.advanceTimersByTime(80_000);
    write("a");
    write("");
    vi.advanceTimersByTime(80_000);
    expect(rests()).toBe(false);
    vi.advanceTimersByTime(20_000);
    expect(rests()).toBe(true);
  });
});
