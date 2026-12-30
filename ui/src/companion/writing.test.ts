import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Bridge, Phase, Settings, UiCommand, UiEvent } from "../shared/bridge.ts";
import { MockAgent, mockBridge, type TaskScene } from "../shared/bridge-mock.ts";
import { Companion } from "./companion.ts";

/** Somebody who only types. The shortcut has brought the field. */
let companion: Companion;
let agent: MockAgent;
let sent: UiCommand[];
let choose: (typing_only: boolean) => void;

const flush = async (): Promise<void> => { for (let i = 0; i < 4; i++) await Promise.resolve(); };
async function open(phase: Phase = "listening", scene: TaskScene = "move"): Promise<void> {
  agent = new MockAgent(scene, 1, undefined, () => true);
  if (phase !== "resting") agent.hold(phase, scene);
  sent = [];
  const bridge: Bridge = {
    ...mockBridge,
    onEvent: (handler) => agent.events.on(handler),
    onSignal: (handler) => agent.signal.on(handler),
    onSettings: (handler: (s: Settings) => void) => mockBridge.onSettings((now) => {
      choose = (typing_only) => handler({ ...now, typing_only });
      choose(true);
    }),
    send: async (command) => void sent.push(command),
    resizeCompanion: async () => {},
  };
  companion = new Companion(document.body, bridge, { notch: { width: 185, height: 32 }, reducedMotion: true });
  await flush();
}
const tell = async (...events: UiEvent[]): Promise<void> => { events.forEach((e) => agent.events.emit(e)); await flush(); };
const phase = (name: Phase, epoch = 9): UiEvent => ({ type: "phase", phase: name, epoch });
const input = (): HTMLTextAreaElement => companion.element.querySelector<HTMLTextAreaElement>(".view:not([inert]) textarea")!;
const seen = (): string[] => [...companion.element.querySelectorAll<HTMLElement>(".view:not([inert]) button:not([hidden])")].map((b) => b.textContent!);
const press = (name: string): void => [...companion.element.querySelectorAll<HTMLElement>(".view:not([inert]) button")].find((b) => b.textContent === name)!.click();
const write = (text: string): void => {
  input().value = text;
  input().dispatchEvent(new Event("input", { bubbles: true }));
};
const key = (name: string, more: KeyboardEventInit = {}, on: EventTarget = input()): KeyboardEvent => {
  const e = new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...more });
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
  it("has the keyboard, a name for VoiceOver, and nothing about speaking", async () => {
    await open();
    expect(companion.element.dataset.view).toBe("writing");
    expect(document.activeElement).toBe(input());
    expect(input().labels?.[0]?.textContent).toBe("What should I do?");
    expect(seen()).toEqual(["Close"]);
    expect(companion.element.textContent).not.toMatch(/listen|speak|\bsay\b|microphone/i);
  });

  it("sends with Return, once", async () => {
    await open();
    write("Open Notes");
    expect(seen()).toEqual(["Close", "Do it"]);
    expect(key("Enter").defaultPrevented).toBe(true);
    key("Enter", { repeat: true });
    expect(sent).toEqual([{ type: "draft", on: true }, { type: "submit", text: "Open Notes" }]);
  });

  it("does nothing with an empty Return", async () => {
    await open();
    key("Enter");
    write("  \n ");
    key("Enter");
    expect(sent).toEqual([]);
  });

  it("leaves Shift and Return, and an input method, to themselves", async () => {
    await open();
    write("にほん");
    expect(key("Enter", { shiftKey: true }).defaultPrevented).toBe(false);
    key("Enter", { isComposing: true });
    // WebKit ends the composition first, and the key only tells by its number.
    key("Enter", { keyCode: 229 } as KeyboardEventInit);
    key("Escape", { isComposing: true });
    expect(sent).toEqual([{ type: "draft", on: true }]);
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
    await open();
    write("Open No");
    key("Escape", {}, document);
    expect(sent.at(-1)).toEqual({ type: "stop" });
    await tell(phase("resting"));
    expect(companion.element.dataset.view).toBe("hidden");
  });

  it("gets the letters that came before it was there", async () => {
    await open("resting");
    key("w", {}, document);
    key("h", {}, document);
    key("v", { metaKey: true }, document);
    vi.advanceTimersByTime(200);
    await tell(phase("listening"));
    expect(input().value).toBe("wh");
    expect(sent).toEqual([{ type: "draft", on: true }]);
    // Those of long ago were for something else.
    key("Escape", {}, document);
    await tell(phase("resting", 10));
    key("x", {}, document);
    vi.advanceTimersByTime(2000);
    await tell(phase("listening", 11));
    expect(input().value).toBe("");
  });

  it("also gets those that came while he worked or showed a result", async () => {
    for (const before of ["driving", "done", "stuck", "yielded"] as const) {
      await open(before);
      key("n", {}, document);
      key("o", {}, document);
      await tell(phase("listening", 20));
      expect(input().value, before).toBe("no");
      companion.destroy();
    }
    // An answer goes into the field of the question, and Space presses the button it is on.
    await open("asking", "question");
    key("x");
    await tell(phase("listening", 20));
    expect(input().value).toBe("");
    companion.destroy();
    await open("done");
    const button = companion.element.querySelector(".view:not([inert]) button")!;
    key(" ", {}, button);
    await tell(phase("listening", 20));
    expect(input().value).toBe("");
  });
});

describe("the arrow up", () => {
  it("brings back the last request, and only into an empty field", async () => {
    await open();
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
    await open();
    write("Tell Sam that");
    await tell(phase("resting"), phase("listening", 10));
    expect(input().value).toBe("");
    key("ArrowUp");
    expect(input().value).toBe("Tell Sam that");
  });
});

describe("while he works", () => {
  it("adds to the task, or lets it go on", async () => {
    await open("driving");
    expect(companion.element.dataset.view).toBe("driving");
    await tell(phase("listening"));
    expect(input().labels?.[0]?.textContent).toBe("What should I change?");
    expect(seen()).toEqual(["Stop", "Carry on"]);
    write("only the first three");
    expect(seen()).toEqual(["Stop", "Do it"]);
    write("");
    press("Carry on");
    expect(sent).toEqual([{ type: "draft", on: true }, { type: "draft", on: false }, { type: "resume" }]);
  });

  it("says what he waits for after words that were never sent", async () => {
    await open("driving");
    await tell(phase("listening"), { type: "say", text: "You wrote something and did not send it." }, phase("yielded"));
    expect(companion.element.querySelector(".view-yielded h1")!.textContent).toBe("I’m waiting for you");
    expect(seen()).toEqual(["Stop", "Write to me", "Carry on"]);
  });

  it("has a field for an answer that is ready at once, and nothing to say it with", async () => {
    await open("asking", "question");
    expect(document.activeElement).toBe(input());
    expect(seen()).toEqual(["Answer", "Stop"]);
    write("Thursday");
    key("Enter");
    expect(sent).toEqual([{ type: "answer", id: "q-1", text: "Thursday" }]);
  });
});

describe("a field that nobody uses", () => {
  const rests = (): boolean => sent.some((c) => c.type === "stop_listening");

  it("goes soon when they look elsewhere, unless they come back", async () => {
    await open();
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
    await open();
    write("Send this to Sam: ");
    dispatchEvent(new Event("blur"));
    vi.advanceTimersByTime(120_000);
    expect(rests()).toBe(false);
    vi.advanceTimersByTime(200_000);
    expect(rests()).toBe(true);
  });

  it("does not stay for ever in front of nobody", async () => {
    await open();
    vi.advanceTimersByTime(80_000);
    write("a");
    write("");
    vi.advanceTimersByTime(80_000);
    expect(rests()).toBe(false);
    vi.advanceTimersByTime(20_000);
    expect(rests()).toBe(true);
  });
});

describe("the choice", () => {
  it("changes the panel while it is open", async () => {
    await open();
    choose(false);
    await flush();
    expect(companion.element.dataset.view).toBe("listening");
    choose(true);
    await flush();
    expect(companion.element.dataset.view).toBe("writing");
  });
});
