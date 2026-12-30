import { describe, expect, it } from "vitest";
import type { Approval, UiEvent } from "../shared/bridge.ts";
import { putWords } from "../shared/words.ts";
import { headsUpWords, plain, reduce, result, START, type State, stuckWords, viewOf, wordsFor } from "./state.ts";

const card: Approval = { id: "a", risk: "external", app: "Mail", verb: "Send", target: "Reply", details: [], reason: "", from_screen: null };
const fold = (...events: UiEvent[]): State => events.reduce(reduce, START);

describe("reduce", () => {
  it("drops a phase from an older epoch", () => {
    const state = fold({ type: "phase", phase: "yielded", epoch: 5 }, { type: "phase", phase: "driving", epoch: 4 });
    expect(state.phase).toBe("yielded");
  });

  it("never hides an open approval behind the order of events", () => {
    expect(viewOf(fold({ type: "approval_needed", approval: card }, { type: "phase", phase: "asking", epoch: 1 }))).toBe("approval");
    expect(viewOf(fold({ type: "phase", phase: "asking", epoch: 1 }, { type: "approval_needed", approval: card }))).toBe("approval");
  });

  it("takes the approval away when the phase moves on, and only for the right id", () => {
    const open = fold({ type: "phase", phase: "asking", epoch: 1 }, { type: "approval_needed", approval: card });
    expect(reduce(open, { type: "approval_closed", id: "other" }).approval).toBe(card);
    expect(reduce(open, { type: "approval_closed", id: "a" }).approval).toBeNull();
    expect(reduce(open, { type: "phase", phase: "yielded", epoch: 2 }).approval).toBeNull();
  });

  it("drops a heads-up when anything else happens, and only for the right id", () => {
    const notice: UiEvent = { type: "heads_up", id: "h", verb: "Sending", target: "to Sam", app: "Mail", seconds: 2 };
    const open = fold({ type: "phase", phase: "driving", epoch: 1 }, notice);
    expect(viewOf(open)).toBe("heads-up");
    expect(viewOf(reduce(open, { type: "phase", phase: "driving", epoch: 1 }))).toBe("heads-up");
    expect(viewOf(reduce(open, { type: "heads_up_over", id: "other", went_ahead: true }))).toBe("heads-up");
    expect(viewOf(reduce(open, { type: "heads_up_over", id: "h", went_ahead: true }))).toBe("driving");
    expect(reduce(open, { type: "phase", phase: "yielded", epoch: 2 }).headsUp).toBeNull();
    expect(reduce(open, { type: "phase", phase: "driving", epoch: 2 }).headsUp).toBeNull();
  });

  it("starts clean when the person speaks again", () => {
    const state = fold(
      { type: "phase", phase: "driving", epoch: 1 }, { type: "step", index: 0, label: "Open Mail", ok: true },
      { type: "phase", phase: "listening", epoch: 2 },
    );
    expect(state.steps).toEqual([]);
  });

  it("waits for the words of a result before it shows one", () => {
    const early = fold({ type: "phase", phase: "done", epoch: 1 });
    expect(viewOf(early)).toBeNull();
    expect(viewOf(reduce(early, { type: "finished", summary: "Moved", verified: true, seconds: 3, steps: 1 }))).toBe("done");
  });

  it("tells lost words from a pause", () => {
    const listening: UiEvent[] = [{ type: "phase", phase: "driving", epoch: 1 }, { type: "phase", phase: "listening", epoch: 2 }];
    const lost = fold(...listening, { type: "say", text: "I did not get that" }, { type: "phase", phase: "yielded", epoch: 3 });
    expect(lost.lost).toBe("I did not get that");
    const taken = fold({ type: "phase", phase: "driving", epoch: 1 }, { type: "say", text: "Opening Mail" }, { type: "phase", phase: "yielded", epoch: 2 });
    expect(taken.lost).toBe("");
    expect(reduce(lost, { type: "phase", phase: "thinking", epoch: 4 }).lost).toBe("");
  });

  it("shows what happened when Tip gives up without a named problem", () => {
    const state = fold({ type: "phase", phase: "stuck", epoch: 1 }, { type: "finished", summary: "I could not confirm it", verified: false, seconds: 3, steps: 1 });
    expect(viewOf(state)).toBe("stuck");
    expect(stuckWords(state).title).toBe("I could not confirm it");
  });

  it("knows the microphone in every phase, and practice changes nothing", () => {
    const open = fold({ type: "microphone", open: true }, { type: "phase", phase: "listening", epoch: 1 }, { type: "phase", phase: "resting", epoch: 2 });
    expect(open.microphone).toBe(true);
    expect(reduce(open, { type: "practice", listening: true, committed: "Hello", tentative: "", done: false })).toBe(open);
  });

  it("knows what is waited for and what is drawn in every phase", () => {
    const items = [{ id: "w1", words: "I’ll tell you when the download is done" }];
    const state = fold({ type: "waits", items }, { type: "drawing", on: true }, { type: "phase", phase: "listening", epoch: 1 }, { type: "phase", phase: "resting", epoch: 2 });
    expect(state).toMatchObject({ waits: items, drawing: true, armed: null });
  });

  it("shows a new wait for a moment, and a result wins over it", () => {
    const first = { id: "w1", words: "one" };
    const armed = fold({ type: "phase", phase: "thinking", epoch: 1 }, { type: "waits", items: [first] }, { type: "phase", phase: "done", epoch: 1 });
    expect([viewOf(armed), armed.armed]).toEqual(["waiting", "one"]);
    expect(reduce(armed, { type: "waits", items: [] }).armed).toBe("one");
    expect(reduce(armed, { type: "phase", phase: "resting", epoch: 1 }).armed).toBeNull();
    expect(viewOf(reduce(armed, { type: "finished", summary: "Done", verified: true, seconds: 1, steps: 1 }))).toBe("done");
  });

  it("begins anew when what was waited for has come", () => {
    const before = fold({ type: "phase", phase: "driving", epoch: 1 }, { type: "step", index: 0, label: "Open Mail", ok: true });
    expect(reduce(before, { type: "happened", request: "Click Join when it appears" })).toMatchObject({ committed: "Click Join when it appears", steps: [], armed: null });
  });

  it("keeps the last step of a lesson until the next one, and no longer than the lesson", () => {
    const step: UiEvent = { type: "your_turn", id: "t1", number: 1, text: "Click “Appearance”" };
    const lesson = fold({ type: "lesson", on: true }, { type: "phase", phase: "yielded", epoch: 1 }, step);
    expect(viewOf(lesson)).toBe("lesson");
    expect(viewOf(reduce(lesson, { type: "phase", phase: "thinking", epoch: 1 }))).toBe("lesson");
    expect(viewOf(reduce(lesson, { type: "phase", phase: "driving", epoch: 1 }))).toBe("driving");
    expect(viewOf(reduce(lesson, { type: "lesson", on: false }))).toBe("yielded");
    expect(viewOf(reduce(lesson, { type: "hand_off", id: "h", reason: "Your password" }))).toBe("yielded");
  });

  it("watches the person only while they have the Mac, and an offer goes with the result", () => {
    const learning = fold({ type: "phase", phase: "yielded", epoch: 1 }, { type: "learning", steps: 2, last: "Click “Export”" });
    expect(viewOf(learning)).toBe("learning");
    expect(reduce(learning, { type: "phase", phase: "thinking", epoch: 1 }).learning).toBeNull();
    const offer = fold({ type: "phase", phase: "done", epoch: 1 }, { type: "offer", id: "o1", text: "Sam means Sam Okafor" });
    expect(offer.offer?.id).toBe("o1");
    expect(reduce(offer, { type: "phase", phase: "resting", epoch: 1 }).offer).toBeNull();
  });

  it("listens, or reads along while the microphone is off or somebody types, and goes when he does", () => {
    const listens = fold({ type: "phase", phase: "listening", epoch: 1 });
    expect([viewOf(listens), viewOf(listens, true), viewOf(START, true)]).toEqual(["listening", "writing", "hidden"]);
  });

  it("still knows what only the person can do when they have said or written nothing", () => {
    const listening: UiEvent = { type: "phase", phase: "listening", epoch: 2 };
    const back: UiEvent = { type: "phase", phase: "yielded", epoch: 2 };
    const handOff = fold({ type: "phase", phase: "yielded", epoch: 1 }, { type: "hand_off", id: "h", reason: "Your password" }, listening, back);
    expect(handOff.handOff?.reason).toBe("Your password");
    const done = fold({ type: "phase", phase: "yielded", epoch: 1 }, { type: "hand_off", id: "h", reason: "Your password" }, listening, { type: "phase", phase: "thinking", epoch: 2 }, back);
    expect(done.handOff).toBeNull();
  });

  it("knows whether there is work that rests while they write", () => {
    const listening = (epoch: number): UiEvent => ({ type: "phase", phase: "listening", epoch });
    expect(fold(listening(1)).amid).toBe(false);
    const amid = fold({ type: "phase", phase: "driving", epoch: 1 }, listening(2), listening(3));
    expect(amid.amid).toBe(true);
    expect(fold({ type: "phase", phase: "done", epoch: 1 }, listening(2)).amid).toBe(false);
    expect(reduce(reduce(amid, { type: "phase", phase: "resting", epoch: 4 }), listening(5)).amid).toBe(false);
  });
});

describe("words", () => {
  it("says what is about to happen in one line", () => {
    expect(headsUpWords({ verb: "Sending", target: "to Sam" })).toBe("Sending to Sam");
    expect(headsUpWords({ verb: "Ordering", target: "" })).toBe("Ordering");
  });

  it("uses the same verb in the question and on both buttons", () => {
    expect(wordsFor(card)).toEqual({ title: "Send this?", no: "Don’t send", yes: "Send" });
    expect(wordsFor({ ...card, verb: "Empty Trash" })).toEqual({ title: "Empty Trash?", no: "Don’t empty Trash", yes: "Empty Trash" });
  });

  it("offers no way to approve a refused action", () => {
    expect(wordsFor({ ...card, risk: "refuse" }).yes).toBeNull();
  });

  it("never says checked for an unchecked result", () => {
    expect(result({ summary: "", verified: false, seconds: 9, steps: 4 }).word).toBe("Not checked");
    expect(result({ summary: "", verified: true, seconds: 61.4, steps: 1 })).toEqual({ word: "Checked", detail: "1 step, 1 min 1 s" });
  });

  it("says nothing about checking when nothing was done", () => {
    const kept = { summary: "I’ll remember that", verified: true, seconds: 0, steps: 0 };
    expect([result(kept).word, result(kept, true).word]).toEqual(["", "Esc clears the drawing"]);
  });

  it("makes one sentence of a heads-up where the language needs one", () => {
    putWords("ja", { "Sending to {name}": "{name}に送信します", "Deleting {name}": "{name}を削除します" });
    expect(headsUpWords({ verb: "Sending", target: "to Sam" })).toBe("Samに送信します");
    expect(headsUpWords({ verb: "Deleting", target: "“Old.pdf” and 2 more" })).toBe("“Old.pdf” and 2 moreを削除します");
    expect(headsUpWords({ verb: "Sharing", target: "with Sam" })).toBe("Sharing with Sam");
    putWords("en", {});
  });

  it("lets the marks pass that Hebrew and Arabic keyboards write, and only there", () => {
    expect(plain("שלום\u200F, 5")).toBe("שלום\u200F, 5");
    expect(plain("מ-\u200EZoom")).toBe("מ-\u200EZoom");
    expect(plain("pay\u200Fpal")).toBe("pay[U+200F]pal");
    expect(plain("שלום \u202Eabc")).toBe("שלום [U+202E]abc");
  });

  it("makes hidden direction and zero-width characters visible", () => {
    expect(plain("sam\u202Etset.emca\u200B")).toBe("sam[U+202E]tset.emca[U+200B]");
    expect(plain("pay\u00ADpal\u{E0041}")).toBe("pay[U+00AD]pal[U+E0041]");
    expect(plain("line one\nline two\t3")).toBe("line one\nline two\t3");
  });
});
