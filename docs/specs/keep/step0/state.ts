import type { Approval, PermissionKind, Phase, UiEvent, Wait } from "../shared/bridge.ts";

export interface Step { index: number; label: string; ok: boolean | null }

export type HeadsUp = Omit<Extract<UiEvent, { type: "heads_up" }>, "type">;

export interface State {
  phase: Phase;
  epoch: number;
  committed: string;
  tentative: string;
  /** What Tip says it is doing right now: the newest of aim and step. */
  doing: string;
  said: string;
  steps: Step[];
  /** Something final that happens by itself in a moment. */
  headsUp: HeadsUp | null;
  approval: Approval | null;
  question: { id: string; text: string } | null;
  finished: { summary: string; verified: boolean; seconds: number; steps: number } | null;
  problem: { title: string; fix: string; permission: PermissionKind | null } | null;
  /** macOS holds this app back. */
  blocked: { bundle_id: string; name: string } | null;
  /** The next part is for the person to do. */
  handOff: { id: string; reason: string } | null;
  /** Why Tip stopped although nobody took over: their words were lost. */
  lost: string;
  /** The microphone is really open. */
  microphone: boolean;
  waits: Wait[];
  /** The words of the newest wait, while they are shown. */
  armed: string | null;
  drawing: boolean;
  lesson: boolean;
  yourTurn: { id: string; number: number; text: string } | null;
  learning: { steps: number; last: string } | null;
  offer: { id: string; text: string } | null;
}

export const START: State = {
  phase: "resting", epoch: 0, committed: "", tentative: "", doing: "", said: "", steps: [],
  headsUp: null, approval: null, question: null, finished: null, problem: null, blocked: null, handOff: null, lost: "", microphone: false,
  waits: [], armed: null, drawing: false, lesson: false, yourTurn: null, learning: null, offer: null,
};

/** Folds one event into the state. An event from an older epoch changes nothing. */
export function reduce(state: State, event: UiEvent): State {
  switch (event.type) {
    case "phase": {
      if (event.epoch < state.epoch) return state;
      const next = { ...state, phase: event.phase, epoch: event.epoch };
      const fresh = event.phase !== state.phase || event.epoch !== state.epoch;
      // Facts of their own, whatever Tip is doing.
      const { microphone, waits, drawing } = state;
      const facts = { microphone, waits, drawing };
      if (event.phase === "resting") return { ...START, epoch: event.epoch, ...facts };
      if (event.phase === "listening" && fresh) return { ...START, phase: "listening", epoch: event.epoch, ...facts };
      if (event.phase !== "driving" || event.epoch !== state.epoch) next.headsUp = null;
      if (event.phase !== "asking") next.approval = next.question = null;
      if (event.phase !== "done" && event.phase !== "stuck") next.finished = null;
      if (event.phase !== "stuck") next.problem = next.blocked = null;
      if (event.phase !== "yielded") next.handOff = next.learning = null;
      if (event.phase !== "yielded" && event.phase !== "thinking") next.yourTurn = null;
      if (event.phase !== "done") next.armed = next.offer = null;
      // Right after listening, the last thing Tip said is why it could not go on.
      if (fresh) next.lost = event.phase === "yielded" && state.phase === "listening" ? state.said : "";
      if (event.phase === "thinking") next.said = "";
      return next;
    }
    case "transcript":
      return { ...state, committed: event.committed, tentative: event.tentative };
    case "say":
      return { ...state, said: event.text };
    case "aim":
      return { ...state, doing: event.label };
    case "landed":
      return state;
    case "step": {
      const steps = [...state.steps.filter((s) => s.index !== event.index), { index: event.index, label: event.label, ok: event.ok }].sort((a, b) => a.index - b.index);
      return { ...state, steps, doing: event.ok === null ? event.label : state.doing };
    }
    case "approval_needed":
      return { ...state, approval: event.approval, question: null };
    case "approval_closed":
      return state.approval?.id === event.id ? { ...state, approval: null } : state;
    case "heads_up":
      return { ...state, headsUp: event };
    case "heads_up_over":
      if (state.headsUp?.id !== event.id) return state;
      return { ...state, headsUp: null, doing: event.went_ahead ? headsUpWords(state.headsUp) : state.doing };
    case "question":
      return { ...state, question: { id: event.id, text: event.text }, approval: null };
    case "finished":
      return { ...state, finished: event };
    case "problem":
      return { ...state, problem: { title: event.title, fix: event.fix, permission: event.permission } };
    case "app_not_allowed":
      return { ...state, blocked: { bundle_id: event.bundle_id, name: event.name } };
    case "hand_off":
      return { ...state, handOff: { id: event.id, reason: event.reason } };
    case "microphone":
      return { ...state, microphone: event.open };
    case "waits": {
      const known = new Set(state.waits.map((w) => w.id));
      const newest = event.items.filter((w) => !known.has(w.id)).at(-1);
      return { ...state, waits: event.items, armed: newest?.words ?? state.armed };
    }
    case "drawing":
      return { ...state, drawing: event.on };
    case "lesson":
      return { ...state, lesson: event.on, yourTurn: event.on ? state.yourTurn : null };
    case "your_turn":
      return { ...state, yourTurn: { id: event.id, number: event.number, text: event.text } };
    case "learning":
      return { ...state, learning: { steps: event.steps, last: event.last } };
    case "offer":
      return { ...state, offer: { id: event.id, text: event.text } };
    case "happened":
      return { ...state, committed: event.request, tentative: "", steps: [], finished: null, armed: null };
    // Shown in the main window and the menu bar.
    case "name_watch":
    case "practice":
      return state;
  }
}

export type View = "hidden" | "listening" | "thinking" | "driving" | "heads-up" | "approval" | "question"
  | "yielded" | "lesson" | "learning" | "waiting" | "done" | "stuck";

export function viewOf(state: State, typing: boolean): View | null {
  if (state.approval) return "approval";
  if (state.question) return "question";
  if (state.headsUp) return "heads-up";
  switch (state.phase) {
    case "resting": return typing ? "listening" : "hidden";
    case "listening": return "listening";
    // Between two steps of a lesson the last one stays, for 1.2 s at most. Then the panel clears `yourTurn`.
    case "thinking": return state.lesson && state.yourTurn ? "lesson" : "thinking";
    case "driving": return "driving";
    // What only the person can do wins over everything that waits for them.
    case "yielded": return state.handOff || state.lost ? "yielded" : state.yourTurn ? "lesson" : state.learning ? "learning" : "yielded";
    case "asking": return null;
    case "done": return state.finished ? "done" : state.armed ? "waiting" : null;
    case "stuck": return state.problem || state.blocked || state.finished ? "stuck" : null;
  }
}

const lowerFirst = (text: string): string => text.charAt(0).toLowerCase() + text.slice(1);

/** What is about to happen, in one line: "Sending to Sam". */
export function headsUpWords({ verb, target }: Pick<HeadsUp, "verb" | "target">): string {
  return plain(`${verb} ${target}`).trim();
}

export interface CardWords { title: string; no: string; yes: string | null }

/** The words of an approval. The button and the result use the same verb. */
export function wordsFor(approval: Approval): CardWords {
  const verb = approval.verb.trim() || "Go ahead";
  if (approval.risk === "hand_off") return { title: "Your turn", no: "Stop here", yes: "I’ve done it" };
  if (approval.risk === "refuse") return { title: "This one is yours", no: "OK", yes: null };
  return { title: /\s/.test(verb) ? `${verb}?` : `${verb} this?`, no: `Don’t ${lowerFirst(verb)}`, yes: verb };
}

export interface StuckWords { title: string; fix: string }

/** What is wrong and what to do next. The most useful thing that is known wins. */
export function stuckWords({ blocked, problem, finished }: Pick<State, "blocked" | "problem" | "finished">): StuckWords {
  if (blocked) return { title: `macOS keeps me out of ${blocked.name}`, fix: "Let me in, and I’ll finish this." };
  if (problem) return problem;
  return { title: finished?.summary ?? "", fix: "Everything up to here is done." };
}

/** Shows characters that could make a detail look like something else. */
export function plain(value: string): string {
  return value.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u00ad\u061c\u115f\u1160\u180e\u200b-\u200f\u202a-\u202e\u2060-\u2069\u3164\ufeff\uffa0\u{e0000}-\u{e007f}]/gu, (c) => `[U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}]`);
}

/** How long after a card appears its buttons start to work, so a key or click meant for something else does nothing. */
export const ARMING_MS = 600;

export function duration(seconds: number): string {
  const s = Math.max(1, Math.round(seconds));
  if (s < 60) return s === 1 ? "1 second" : `${s} seconds`;
  const m = Math.floor(s / 60);
  const rest = s % 60;
  return `${m} min${rest ? ` ${rest} s` : ""}`;
}

export function result(finished: NonNullable<State["finished"]>): string {
  // The number stays on the line of its word.
  const steps = finished.steps === 1 ? "1\u00a0step" : `${finished.steps}\u00a0steps`;
  const facts = `${steps}, ${duration(finished.seconds).replace(/ (?=[a-z])/g, "\u00a0")}`;
  return finished.verified ? `Checked. ${facts}` : `Not checked. ${facts}`;
}
