import type { PermissionKind, UiCommand } from "../shared/bridge.ts";
import { microphoneSign } from "../shared/microphone.ts";
import { VoiceText } from "../shared/voice-text.ts";
import { t } from "../shared/words.ts";
import { type Ask, change, next as whatNext } from "./composer.ts";
import { h } from "./elements.ts";
import { ARMING_MS, earOf, headsUpWords, plain, result, type State, stuckWords, type View, wordsFor } from "./state.ts";

/** Handles a view needs from the panel around it. */
export interface Panel {
  /** Rejects when the command did not reach Rust. */
  send(command: UiCommand): Promise<void>;
  /** The person has read this. The panel closes at once, and Rust is told. */
  dismiss(): void;
  /** Shows the macOS prompt for one app. */
  allow(bundleId: string): void;
  openSettings(kind: PermissionKind): void;
  /** The microphone is off, so nothing here asks them to speak. */
  isOff(): boolean;
  /** They have pressed the microphone button, and are told how macOS lets us have it. */
  asksMacos(): boolean;
  /** What stands in the field now. */
  words(): string;
  /** What they asked last, or wrote and did not send. */
  lastWords(): string;
  resized(): void;
  /** The button that had the focus is gone. The way out is always there. */
  focusExit(): void;
  reduced(): boolean;
}

/** The way out of whatever Tip is doing: one button, beside the notch, in the same place all the time. */
export interface Exit {
  label: string;
  press(): void;
  /** Escape does the same, from any app. */
  stops?: boolean;
}

export interface Made {
  element: HTMLElement;
  /** In points at normal text size. */
  width: number;
  /** Tip's size, the smallest at which his face still says what it has to here. */
  tip: number;
  /** The Mac is needed for something else now, so the field stays in until somebody turns to the hollow. */
  folds?: boolean;
  /** He is at work, so it is no wider than the notch with what stands beside it, and only ever grows downwards. */
  isStrip?: boolean;
  /** Null where the answers are the way out. */
  exit(state: State): Exit | null;
  update?(state: State): void;
  signal?(level: number, speaking: boolean): void;
  /** What Tip sits on when that is not the lip of the hollow. */
  ledge?: HTMLElement;
  /** What the field below is for. */
  ask(state: State): Ask;
  /** Beside the field: the way on. */
  ends?: readonly HTMLElement[];
  /** Whatever they type now is for the field. */
  takesKeys?: boolean;
  /** Where the focus starts otherwise. Always the safe choice. */
  focus?: HTMLElement;
  destroy?(): void;
}

function icon(name: "check" | "screen" | "open"): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", `icon icon-${name}`);
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  const drawings = {
    check: ["0 0 16 16", "M3 8.6L6.4 12L13 4.6"],
    screen: ["0 0 20 20", "M2.5 4H17.5V13.5H2.5ZM7 17H13M10 13.5V17"],
    open: ["0 0 16 16", "M8 2.5A5.5 5.5 0 1 1 7.99 2.5Z"],
  } as const;
  svg.setAttribute("viewBox", drawings[name][0]);
  path.setAttribute("d", drawings[name][1]);
  svg.append(path);
  return svg;
}

/** Words from the person, the model or another app. They keep their own order, whatever language is around them. */
const theirs = (text = ""): HTMLElement => h("bdi", {}, text);

const button = (label: string, className: string, onClick: () => void): HTMLButtonElement =>
  h("button", { type: "button", class: `btn ${className}`.trim(), click: onClick }, label);

const stop = (panel: Panel, label = t("Stop")): Exit => ({ label, stops: true, press: () => panel.send({ type: "stop" }) });
const close = (panel: Panel): Exit => ({ label: t("Close"), press: () => panel.dismiss() });

/** Tip's size wherever he has something to say, and beside a single line. */
const NEAR = 80, SMALL = 54;
/** How wide the hollow is while he works, where there is no notch. */
const STRIP = 300;
/** Between Tip and the words. */
export const APART = 8;
/** Between the way out and the notch, and the edge. */
export const EXIT_GAP = 6;

let ids = 0;

/** Whether he listens while he works: a small microphone in front of what he is doing. */
function ear(): { element: HTMLElement; update(state: State): void } {
  const sign = microphoneSign();
  return {
    element: sign.element,
    update(state) {
      const now = earOf(state);
      sign.show(now && now === "open", now === "open" ? t("I’m still listening.") : t("I’m not listening while this plays."));
    },
  };
}

const section = (name: View, ...children: Parameters<typeof h>[2][]): HTMLElement => h("section", { class: `view view-${name}` }, ...children);

/** What Tip waits for, each with its own way out. */
function waits(panel: Panel): { element: HTMLElement; update(state: State): void } {
  const list = h("ul", { class: "waits", "aria-label": t("Tip is waiting") });
  let shown = "";
  return {
    element: list,
    update({ waits: items }) {
      const now = JSON.stringify(items);
      // Left alone when nothing changes, so that a button never loses the focus.
      if (now === shown) return;
      shown = now;
      list.hidden = items.length === 0;
      list.replaceChildren(...items.map(({ id, words }) => {
        const name = `wait${++ids}`;
        const end = button(t("Stop waiting"), "is-plain", () => panel.send({ type: "stop_waiting", id }));
        end.setAttribute("aria-describedby", name);
        return h("li", {}, h("p", { id: name, class: "quiet" }, theirs(plain(words))), end);
      }));
    },
  };
}

/** A part that may hold more than it shows. Nobody must take it for all there is, also while macOS hides the scroll bar. */
function scrolling(part: HTMLElement): { hint: HTMLElement; measure(): void } {
  const hint = h("p", { class: "rest", "aria-hidden": "true", hidden: true }, t("Scroll for the rest"));
  const measure = (): void => {
    hint.hidden = part.scrollHeight <= part.clientHeight + 2;
    hint.classList.toggle("is-read", part.scrollTop + part.clientHeight >= part.scrollHeight - 4);
  };
  part.addEventListener("scroll", measure, { passive: true });
  return { hint, measure };
}

function listening(_: State, panel: Panel): Made {
  const words = h("p", { class: "heard" });
  const live = new VoiceText(words, { lines: 4, reducedMotion: panel.reduced() });
  live.onLines = () => panel.resized();
  const waiting = waits(panel);
  return {
    element: section("listening", words, waiting.element), width: 440, tip: NEAR, takesKeys: true, exit: () => stop(panel),
    ask: () => ({ label: t("Or type it here"), hint: t("Or type it here"), action: t("Do it") }),
    update(next) {
      live.setPlaceholder(next.microphone ? t("I’m listening") : t("One moment"));
      live.setText(next.committed, next.tentative);
      waiting.update(next);
    },
    signal: (level, speaking) => live.setSignal({ level, speaking }),
    destroy: () => live.destroy(),
  };
}

/** The same without the microphone. The question stands above the field, in large letters, and stays there while they write. */
function writing(_: State, panel: Panel): Made {
  const title = h("h1", {});
  const on = button(t("Carry on"), "", () => panel.send({ type: "resume" }));
  const waiting = waits(panel);
  return {
    element: section("writing", title, waiting.element), width: 440, tip: NEAR, takesKeys: true, ends: [on],
    exit: (state) => stop(panel, state.amid ? t("Stop") : t("Close")),
    ask: (state) => ({
      label: writingWords(state), action: t("Do it"),
      hint: panel.asksMacos() ? "" : state.amid ? t("Tell me…") : panel.lastWords() ? t("↑ brings back your last words") : t("Type it, or turn on the microphone."),
    }),
    update(next) {
      title.textContent = writingWords(next);
      on.hidden = !next.amid || panel.words() !== "";
      waiting.update(next);
    },
  };
}

const writingWords = (state: State): string => (state.amid ? t("What should I change?") : t("What should I do?"));

function thinking(_: State, panel: Panel): Made {
  const title = h("span", {});
  const listens = ear();
  const heard = theirs();
  const more = h("p", { class: "quiet clamp more" }, heard);
  return {
    element: section("thinking", h("h1", { class: "now" }, listens.element, title), more), ledge: more,
    width: STRIP, tip: SMALL, folds: true, isStrip: true, exit: () => stop(panel), ask: change,
    update(next) {
      listens.update(next);
      title.textContent = thinkingWords(next);
      heard.textContent = next.said || (next.committed ? t("“{words}”", { words: next.committed }) : "");
    },
  };
}

const thinkingWords = (state: State): string => (state.lesson ? t("Finding the next step") : t("Working it out"));

function driving(_: State, panel: Panel): Made {
  const listens = ear();
  const label = theirs();
  const before = h("p", { class: "quiet before more" });
  return {
    element: section("driving", h("h1", { class: "now" }, listens.element, label), before), ledge: before,
    width: STRIP, tip: SMALL, folds: true, isStrip: true, exit: () => stop(panel), ask: change,
    update(next) {
      listens.update(next);
      label.textContent = next.doing ? plain(next.doing) : t("Getting ready");
      const last = next.steps.filter((s) => s.ok).at(-1);
      before.replaceChildren(...(last ? [icon("check"), h("span", { class: "sr-only" }, t("Done: ")), h("span", {}, theirs(last.label))] : next.said ? [theirs(next.said)] : []));
    },
  };
}

/** Tip says what is about to happen, holds out his mitt, and does it when the line has run down. */
function headsUp(state: State, panel: Panel): Made {
  const notice = state.headsUp!;
  const line = h("i", {});
  let running: Animation | null = null;
  return {
    element: section("heads-up", h("h1", { class: "clamp" }, theirs(headsUpWords(notice))), h("div", { class: "rundown", "aria-hidden": "true" }, line)),
    width: STRIP, tip: 62, folds: true, isStrip: true, exit: () => stop(panel), ask: change,
    update() {
      // Started once it is on the page. With Reduce Motion it goes down in four steps.
      running ??= line.animate?.([{ transform: "scaleX(1)" }, { transform: "scaleX(0)" }], { duration: notice.seconds * 1000, fill: "forwards", easing: panel.reduced() ? "steps(4)" : "linear" }) ?? null;
    },
    destroy: () => running?.pause(),
  };
}

/** The thing and its app, such as "Reply to Sam in Mail". */
const subject = (card: NonNullable<State["approval"]>): string => t("{target} in {app}", { target: plain(card.target), app: plain(card.app) });

function approval(state: State, panel: Panel): Made {
  const card = state.approval!;
  const words = wordsFor(card);
  const id = `ask${++ids}`;
  const shown = performance.now();
  let answered = false;

  const answer = (type: "approve" | "decline"): void => {
    if (answered || performance.now() - shown < ARMING_MS) return;
    answered = true;
    for (const b of [no, yes]) b?.setAttribute("aria-disabled", "true");
    lost.textContent = "";
    panel.send({ type, id: card.id }).catch(() => {
      answered = false;
      for (const b of [no, yes]) b?.removeAttribute("aria-disabled");
      lost.textContent = t("That did not reach me, so answer again.");
      panel.resized();
    });
  };
  const lost = h("p", { class: "lost", role: "alert" });
  const no = button(words.no, "is-large", () => answer("decline"));
  const yes = words.yes ? button(words.yes, "is-large", () => answer("approve")) : null;
  const guard = (e: KeyboardEvent): void => {
    // A key that was already down, or held down, belongs to whatever came before this card.
    if ((e.key === "Enter" || e.key === " ") && (e.repeat || performance.now() - shown < ARMING_MS)) e.preventDefault();
  };
  no.addEventListener("keydown", guard);
  yes?.addEventListener("keydown", guard);

  const details = card.details.length > 0 && h("dl", { class: "details", tabindex: "0", "aria-label": t("Details") });
  if (details) {
    for (const [name, value] of card.details) {
      details.append(h("div", {}, h("dt", {}, t(name)), h("dd", {}, h("bdi", {}, plain(value)))));
    }
  }
  const more = details && scrolling(details);
  // Tip sits on the sheet and shows it with both palms: the mitt is tipped before it is played.
  const sheet = h("div", { class: "sheet" },
    card.from_screen !== null && h("div", { id: `${id}w`, class: "from-screen" },
      icon("screen"),
      h("div", {}, h("strong", {}, t("This came from the screen, not from you")), h("q", { dir: "auto" }, plain(card.from_screen)))),
    details, more && more.hint,
    h("p", { id: `${id}r`, class: "reason" }, theirs(t(card.reason))));
  const element = h("section", { class: "view view-approval", role: "alertdialog", "aria-labelledby": `${id}t`, "aria-describedby": `${id}s ${id}w ${id}r` },
    h("header", {},
      h("h1", { id: `${id}t` }, words.title),
      h("p", { id: `${id}s`, class: "subject" }, subject(card))),
    sheet,
    h("div", { class: "answers" }, no, yes),
    lost,
  );
  return { element, width: 440, tip: 72, focus: no, ledge: sheet, exit: () => null, update: () => more && more.measure(), ask: change };
}

function question(state: State, panel: Panel): Made {
  const asked = state.question!;
  const id = `ask${++ids}`;
  return {
    element: h("section", { class: "view view-question", role: "dialog", "aria-labelledby": id }, h("h1", { id }, theirs(plain(asked.text)))),
    width: 420, tip: 84, takesKeys: true, exit: () => stop(panel),
    ask: (next) => ({ label: t("Your answer"), hint: next.playing ? t("I’m not listening while this plays.") : t("Your answer"), action: t("Answer") }),
  };
}

function yielded(_: State, panel: Panel): Made {
  const title = h("h1", {});
  const words = theirs();
  const go = button("", "is-primary", () => panel.send({ type: "resume" }));
  return {
    element: section("yielded", title, h("p", { class: "quiet" }, words)),
    width: 420, tip: NEAR, exit: () => stop(panel), ends: [go], ask: change,
    update(state) {
      const at = state.steps.find((s) => s.ok === null)?.label ?? state.doing;
      const isOff = panel.isOff();
      const reason = yieldedWords(state, isOff);
      title.textContent = reason.title;
      words.textContent = reason.text ?? (at ? t("Next up: {step}", { step: at }) : isOff ? t("Press “Carry on” when I may go on.") : t("Say the word and I’ll carry on."));
      go.textContent = state.handOff ? t("I’ve done it") : t("Carry on");
    },
  };
}

/** The three reasons why nothing moves. */
function yieldedWords(state: State, isOff: boolean): { title: string; text: string | null } {
  if (state.handOff) return { title: t("Your turn"), text: plain(state.handOff.reason) };
  if (state.lost) return { title: isOff ? t("I’m waiting for you") : t("I missed that"), text: plain(state.lost) };
  return { title: t("I’m paused"), text: null };
}

/** The person does it with their own hands while Tip points. Nothing takes the focus: it belongs to the app they work in. */
function lesson(_: State, panel: Panel): Made {
  const title = theirs();
  const more = theirs();
  return {
    element: section("lesson", h("h1", {}, title),
      h("div", { class: "row" }, h("p", { class: "quiet" }, more),
        button(t("Next"), "", () => panel.send({ type: "resume" })),
        button(t("Do it for me"), "", () => panel.send({ type: "do_it_for_me" })))),
    width: 360, tip: SMALL, folds: true, exit: () => stop(panel), ask: change,
    update(state) {
      // Between two steps the last one stays as it was.
      if (state.phase !== "yielded" || !state.yourTurn) return;
      title.textContent = plain(state.yourTurn.text);
      more.textContent = lessonWords(state);
    },
  };
}

/** Why this step is worth doing, or else how a lesson works, until that has been said twice. */
function lessonWords({ said, yourTurn }: State): string {
  if (said) return plain(said);
  const n = yourTurn!.number;
  return n < 3 ? t("Step {n}. I’ll go on when you’ve done it.", { n }) : t("Step {n}", { n });
}

/** Tip looks on while the person shows him something. */
function learning(_: State, panel: Panel): Made {
  const last = theirs();
  const keep = button(t("That’s it"), "is-primary", () => panel.send({ type: "resume" }));
  return {
    element: section("learning", h("div", {}, h("h1", {}, t("I’m watching")), h("p", { class: "quiet clamp" }, last)), keep),
    width: 380, tip: 62, folds: true, exit: () => ({ label: t("Forget it"), press: () => panel.send({ type: "stop" }) }), ask: () => ({ label: t("Tell me more about it"), hint: t("Tell me…"), action: t("Do it") }),
    update(state) {
      last.textContent = learningWords(state);
      keep.hidden = !state.learning?.steps;
    },
  };
}

function learningWords({ learning: seen }: State): string {
  if (!seen?.steps) return t("Go ahead. I only look at what you press and what ends up in a field.");
  return `${seen.steps}. ${plain(seen.last)}`;
}

/** Tip waits for something, and says so for a moment. The Mac is the person's meanwhile. */
function waiting(_: State, panel: Panel): Made {
  const title = theirs();
  return {
    element: section("waiting", h("h1", {}, title)),
    width: 420, tip: NEAR, ask: whatNext,
    exit(state) {
      const id = state.waits.findLast((w) => w.words === state.armed)?.id;
      if (id === undefined) return close(panel);
      return { label: t("Stop waiting"), press() { panel.send({ type: "stop_waiting", id }); panel.dismiss(); } };
    },
    update(state) {
      title.textContent = plain(state.armed ?? "");
    },
  };
}

/** From this length on a result is something to read, and set like that. */
const LONG = 110;

function done(state: State, panel: Panel): Made {
  const finished = state.finished!;
  const summary = plain(finished.summary);
  const isLong = summary.length > LONG;
  const words = theirs(summary);
  const facts = h("span", {});
  // Right behind the last word, so that it takes no line of its own.
  const mark = h("span", { class: finished.steps === 0 ? "mark quiet is-plain" : finished.verified ? "mark checked" : "mark quiet" }, icon(finished.verified ? "check" : "open"), facts);
  // There from the start, so that VoiceOver reads what comes into it.
  const offered = h("p", { class: "quiet", role: "status" });
  const keep = button(t("Remember"), "", () => {
    if (id === undefined) return;
    panel.send({ type: "remember", id });
    kept = true;
    if (document.activeElement === keep) panel.focusExit();
    keep.remove();
    offered.textContent = t("I’ll remember that");
    panel.resized();
  });
  const offer = h("div", { class: "row offer", hidden: true }, offered, keep);
  const text = isLong ? h("div", { class: "answer", tabindex: "0", role: "group", "aria-label": t("The answer") }, words, " ", mark) : h("h1", {}, words, " ", mark);
  const more = isLong && scrolling(text);
  let id: string | undefined;
  let kept = false;
  return {
    element: section("done", text, more && more.hint, offer),
    // Beside something to read he is no higher than the field, so that the words above him have the whole width.
    width: 420, tip: isLong ? SMALL : NEAR, exit: () => close(panel),
    // Nobody should be heard without knowing it, and the next request needs no key.
    ask: (next) => ({ ...whatNext(), hint: doneHint(next) }),
    update(next) {
      const { word, detail } = result(finished, next.drawing);
      facts.textContent = word;
      mark.title = detail;
      mark.hidden = !word;
      if (more) more.measure();
      if (!next.offer || kept) return;
      id = next.offer.id;
      offer.hidden = false;
      const asks = t("Remember “{text}”?", { text: plain(next.offer.text) });
      if (offered.textContent !== asks) offered.textContent = asks;
    },
  };
}

const doneHint = (state: State): string => ({ open: t("I’m still listening."), shut: t("I’m not listening while this plays."), none: t("What’s next?") })[earOf(state) ?? "none"];

function stuck(_: State, panel: Panel): Made {
  const title = theirs();
  const fix = theirs();
  const row = h("div", { class: "row" }, h("p", {}, fix));
  const again = button(t("Try again"), "is-primary", () => panel.send({ type: "resume" }));
  let help: HTMLButtonElement | null = null;
  return {
    element: section("stuck", h("h1", {}, title), row),
    width: 420, tip: NEAR, exit: () => close(panel), ends: [again], ask: whatNext,
    update(state) {
      const words = stuckWords(state);
      title.textContent = words.title;
      fix.textContent = words.fix;
      const { blocked, problem } = state;
      // Our own sentence goes the way of the interface, even if it begins with "macOS".
      if (blocked) title.dir = getComputedStyle(row).direction;
      if (!help && blocked) help = button(t("Allow {app}", { app: plain(blocked.name) }), "", () => panel.allow(blocked.bundle_id));
      else if (!help && problem?.permission) help = button(t("Open System Settings"), "", () => panel.openSettings(problem.permission!));
      if (help && !help.parentElement) row.append(help);
    },
  };
}

export const VIEWS: Record<Exclude<View, "hidden">, (state: State, panel: Panel) => Made> = { listening, writing, thinking, driving, "heads-up": headsUp, approval, question, yielded, lesson, learning, waiting, done, stuck };

/** What VoiceOver says when the panel changes, whether or not it has the focus. */
export function announce(state: State, view: View, isOff = false, hasListened = false): string {
  switch (view) {
    // The field has the focus, and VoiceOver reads its name. It does not say that the first letter has closed the microphone.
    case "writing": return hasListened ? t("The microphone is off.") : "";
    case "listening": return state.phase === "listening" ? t("Listening") : "";
    case "thinking": return state.said || thinkingWords(state);
    case "driving": return state.doing;
    case "heads-up": return t("{what} in {app}. Escape twice stops it.", { what: headsUpWords(state.headsUp!), app: state.headsUp!.app });
    case "approval": {
      const card = state.approval!;
      return [t("Tip needs you."), wordsFor(card).title, `${subject(card)}.`, card.from_screen !== null && t("This came from the screen, not from you.")].filter(Boolean).join(" ");
    }
    case "question": return t("Tip has a question. {question}", { question: state.question!.text });
    case "yielded": {
      const { title, text } = yieldedWords(state, isOff);
      return `${title}. ${text ?? ""}`.trimEnd();
    }
    case "lesson": return state.yourTurn ? t("Step {n}. {step}", { n: state.yourTurn.number, step: plain(state.yourTurn.text) }) : "";
    // Not each step: they are busy in another app, and VoiceOver is reading that to them.
    case "learning": return t("I’m watching");
    case "waiting": return state.armed ?? "";
    case "done": {
      const { word, detail } = result(state.finished!, state.drawing);
      return [`${state.finished!.summary}.`, word && `${word}.`, detail].filter(Boolean).join(" ");
    }
    case "stuck": {
      const { title, fix } = stuckWords(state);
      return `${title}. ${fix}`;
    }
    case "hidden": return "";
  }
}
