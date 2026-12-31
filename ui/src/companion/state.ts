import type { Approval, PermissionKind, Phase, UiEvent, Wait } from "../shared/bridge.ts";
import { knows, t } from "../shared/words.ts";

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
  /** He waves at whoever sees him here for the first time. */
  waves: boolean;
  problem: { title: string; fix: string; permission: PermissionKind | null } | null;
  /** macOS holds this app back. */
  blocked: { bundle_id: string; name: string } | null;
  /** The next part is for the person to do. */
  handOff: { id: string; reason: string } | null;
  /** Why Tip stopped although nobody took over: their words were lost. */
  lost: string;
  /** They spoke up or began to write while there was work, which rests for that. */
  amid: boolean;
  /** The microphone is really open. */
  microphone: boolean;
  /** Only for Tip's name. Nobody is listened to beyond that. */
  forName: boolean;
  /** The microphone is closed for as long as the Mac plays something aloud. */
  playing: boolean;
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
  headsUp: null, approval: null, question: null, finished: null, waves: false, problem: null, blocked: null, handOff: null, lost: "", amid: false, microphone: false, forName: false, playing: false,
  waits: [], armed: null, drawing: false, lesson: false, yourTurn: null, learning: null, offer: null,
};

/** Phases in which there is something that can rest or go on. */
const WORK: ReadonlySet<Phase> = new Set(["thinking", "driving", "asking", "yielded"]);

/** Folds one event into the state. An event from an older epoch changes nothing. */
export function reduce(state: State, event: UiEvent): State {
  switch (event.type) {
    case "phase": {
      if (event.epoch < state.epoch) return state;
      const next = { ...state, phase: event.phase, epoch: event.epoch };
      const fresh = event.phase !== state.phase || event.epoch !== state.epoch;
      // Facts of their own, whatever Tip is doing.
      const { microphone, forName, playing, waits, drawing } = state;
      const facts = { microphone, forName, playing, waits, drawing };
      const amid = WORK.has(state.phase);
      if (event.phase === "resting") return { ...START, epoch: event.epoch, ...facts };
      if (event.phase === "listening" && fresh) {
        // What only the person can do is still theirs when they have said or written nothing.
        const { handOff, learning } = state;
        return { ...START, phase: "listening", epoch: event.epoch, ...facts, handOff, learning, amid: amid || (state.phase === "listening" && state.amid) };
      }
      if (event.phase !== "driving" || event.epoch !== state.epoch) next.headsUp = null;
      if (event.phase !== "asking") next.approval = next.question = null;
      if (event.phase !== "done" && event.phase !== "stuck") next.finished = null;
      if (event.phase !== "stuck") next.problem = next.blocked = null;
      if (event.phase !== "yielded") next.handOff = next.learning = null;
      if (event.phase !== "yielded" && event.phase !== "thinking") next.yourTurn = null;
      if (event.phase !== "done") { next.armed = next.offer = null; next.waves = false; }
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
    case "hello":
      return { ...state, waves: true };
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
    case "playing":
      return { ...state, playing: event.on };
    case "name_watch":
      return { ...state, forName: event.on };
    // Shown in the main window.
    case "practice":
      return state;
  }
}

export type View = "hidden" | "listening" | "writing" | "thinking" | "driving" | "heads-up" | "approval" | "question"
  | "yielded" | "lesson" | "learning" | "waiting" | "done" | "stuck";

/**
 * What the panel shows. An approval always wins, so it can never be hidden behind another phase. `reads`: the microphone is
 * off, or somebody is typing, so Tip reads along instead of listening.
 * Null means the words for this phase have not arrived yet: keep showing what is there.
 */
export function viewOf(state: State, reads = false): View | null {
  if (state.approval) return "approval";
  if (state.question) return "question";
  if (state.headsUp) return "heads-up";
  switch (state.phase) {
    case "resting": return "hidden";
    case "listening": return reads ? "writing" : "listening";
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

/** Whether he listens, for whoever looks at the notch. Nothing if they type anyway. */
export type Ear = "open" | "shut" | null;
export const earOf = (state: State): Ear => (state.microphone && !state.forName ? "open" : state.playing ? "shut" : null);

const lowerFirst = (text: string): string => text.charAt(0).toLowerCase() + text.slice(1);

/**
 * What is about to happen, in one line: "Sending to Sam". Rust sends the two halves in English. The ones we know
 * become one sentence, because not every language puts the verb first.
 */
export function headsUpWords({ verb, target }: Pick<HeadsUp, "verb" | "target">): string {
  const [, link, name] = /^(to|with) (.+)$/s.exec(target) ?? [];
  if (link && name && knows(`${verb} ${link} {name}`)) return t(`${verb} ${link} {name}`, { name: plain(name) });
  if (target && knows(`${verb} {name}`)) return t(`${verb} {name}`, { name: plain(target) });
  return plain(`${verb} ${target}`).trim();
}

export interface CardWords { title: string; no: string; yes: string | null }

/** The words of an approval. The button and the result use the same verb. */
export function wordsFor(approval: Approval): CardWords {
  const verb = approval.verb.trim() || "Go ahead";
  if (approval.risk === "hand_off") return { title: t("Your turn"), no: t("Stop here"), yes: t("I’ve done it") };
  if (approval.risk === "refuse") return { title: t("This one is yours"), no: t("OK"), yes: null };
  // The verb is part of the key: no other language makes these three by putting words around it.
  return { title: /\s/.test(verb) ? t(`${verb}?`) : t(`${verb} this?`), no: t(`Don’t ${lowerFirst(verb)}`), yes: t(verb) };
}

export interface StuckWords { title: string; fix: string }

/** What is wrong and what to do next. The most useful thing that is known wins. */
export function stuckWords({ blocked, problem, finished }: Pick<State, "blocked" | "problem" | "finished">): StuckWords {
  if (blocked) return { title: t("macOS keeps me out of {app}", { app: plain(blocked.name) }), fix: t("Let me in, and I’ll finish this.") };
  if (problem) return { title: plain(problem.title), fix: plain(problem.fix) };
  return { title: plain(finished?.summary ?? ""), fix: t("Everything up to here is done.") };
}

const HIDDEN = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u00ad\u061c\u115f\u1160\u180e\u200b-\u200f\u202a-\u202e\u2060-\u2069\u3164\ufeff\uffa0\u{e0000}-\u{e007f}]/gu;
const FROM_RIGHT = /[\p{Script=Hebrew}\p{Script=Arabic}]/u;

/** Shows characters that could make a detail look like something else. */
export function plain(value: string): string {
  return value.replace(HIDDEN, (c, at: number) => {
    // People's own Hebrew and Arabic keyboards write these three. They only put a comma or a number in its place.
    if (/[\u200e\u200f\u061c]/.test(c)) {
      const before = value.slice(0, at).match(/\p{L}(?=\P{L}*$)/u)?.[0];
      const after = value.slice(at).match(/\p{L}/u)?.[0];
      if (FROM_RIGHT.test(`${before ?? ""}${after ?? ""}`)) return c;
    }
    return `[U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}]`;
  });
}

/** How long after a card appears its buttons start to work, so a key or click meant for something else does nothing. */
export const ARMING_MS = 600;

/** How long the last step of a lesson stays while Tip finds the next one. */
export const BETWEEN_STEPS_MS = 1200;

export function duration(seconds: number): string {
  const s = Math.max(1, Math.round(seconds));
  if (s < 60) return s === 1 ? t("1 second") : t("{n} seconds", { n: s });
  const m = Math.floor(s / 60);
  const rest = s % 60;
  return rest ? t("{m} min {s} s", { m, s: rest }) : t("{m} min", { m });
}

/** What stands behind a result: whether it was checked, and how much there was to do. Empty when nothing was done that could be checked, as for a note that was kept. */
export function result(finished: NonNullable<State["finished"]>, drawing = false): { word: string; detail: string } {
  if (finished.steps === 0) return { word: drawing ? t("Esc clears the drawing") : "", detail: "" };
  const steps = finished.steps === 1 ? t("1 step") : t("{n} steps", { n: finished.steps });
  return { word: finished.verified ? t("Checked") : t("Not checked"), detail: `${steps}, ${duration(finished.seconds)}` };
}
