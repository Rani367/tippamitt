import { describe, expect, it } from "vitest";
import type { Approval, UiEvent } from "../shared/bridge.ts";
import { headsUpWords, plain, reduce, result, START, type State, stuckWords, viewOf, wordsFor } from "./state.ts";

const card: Approval = { id: "a", risk: "external", app: "Mail", verb: "Send", target: "Reply", details: [], reason: "", from_screen: null };
const fold = (...events: UiEvent[]): State => events.reduce(reduce, START);

describe("reduce", () => {
  it("drops a phase from an older epoch", () => {
    const state = fold({ type: "phase", phase: "yielded", epoch: 5 }, { type: "phase", phase: "driving", epoch: 4 });
    expect(state.phase).toBe("yielded");
  });

  it("never hides an open approval behind the order of events", () => {
    expect(viewOf(fold({ type: "approval_needed", approval: card }, { type: "phase", phase: "asking", epoch: 1 }), false)).toBe("approval");
    expect(viewOf(fold({ type: "phase", phase: "asking", epoch: 1 }, { type: "approval_needed", approval: card }), false)).toBe("approval");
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
    expect(viewOf(open, false)).toBe("heads-up");
    expect(viewOf(reduce(open, { type: "phase", phase: "driving", epoch: 1 }), false)).toBe("heads-up");
    expect(viewOf(reduce(open, { type: "heads_up_over", id: "other", went_ahead: true }), false)).toBe("heads-up");
    expect(viewOf(reduce(open, { type: "heads_up_over", id: "h", went_ahead: true }), false)).toBe("driving");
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
    expect(viewOf(early, false)).toBeNull();
    expect(viewOf(reduce(early, { type: "finished", summary: "Moved", verified: true, seconds: 3, steps: 1 }), false)).toBe("done");
  });

  it("tells lost words from a takeover", () => {
    const listening: UiEvent[] = [{ type: "phase", phase: "driving", epoch: 1 }, { type: "phase", phase: "listening", epoch: 2 }];
    const lost = fold(...listening, { type: "say", text: "I did not get that" }, { type: "phase", phase: "yielded", epoch: 3 });
    expect(lost.lost).toBe("I did not get that");
    const taken = fold({ type: "phase", phase: "driving", epoch: 1 }, { type: "say", text: "Opening Mail" }, { type: "phase", phase: "yielded", epoch: 2 });
    expect(taken.lost).toBe("");
    expect(reduce(lost, { type: "phase", phase: "thinking", epoch: 4 }).lost).toBe("");
  });

  it("shows what happened when Tip gives up without a named problem", () => {
    const state = fold({ type: "phase", phase: "stuck", epoch: 1 }, { type: "finished", summary: "I could not confirm it", verified: false, seconds: 3, steps: 1 });
    expect(viewOf(state, false)).toBe("stuck");
    expect(stuckWords(state).title).toBe("I could not confirm it");
  });

  it("knows the microphone in every phase, and practice changes nothing", () => {
    const open = fold({ type: "microphone", open: true }, { type: "phase", phase: "listening", epoch: 1 }, { type: "phase", phase: "resting", epoch: 2 });
    expect(open.microphone).toBe(true);
    expect(reduce(open, { type: "practice", listening: true, committed: "Hello", tentative: "", done: false })).toBe(open);
  });

  it("keeps the panel open while someone is typing", () => {
    expect(viewOf(START, true)).toBe("listening");
    expect(viewOf(START, false)).toBe("hidden");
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
    expect(result({ summary: "", verified: false, seconds: 9, steps: 4 })).toMatch(/^Not checked/);
    expect(result({ summary: "", verified: true, seconds: 61.4, steps: 1 })).toBe("Checked. 1\u00a0step, 1\u00a0min 1\u00a0s");
  });

  it("makes hidden direction and zero-width characters visible", () => {
    expect(plain("sam\u202Etset.emca\u200B")).toBe("sam[U+202E]tset.emca[U+200B]");
    expect(plain("pay\u00ADpal\u{E0041}")).toBe("pay[U+00AD]pal[U+E0041]");
    expect(plain("line one\nline two\t3")).toBe("line one\nline two\t3");
  });
});
