import type { PermissionKind, UiCommand } from "../shared/bridge.ts";
import { MITT } from "../shared/mitt-picture.ts";
import { VoiceText } from "../shared/voice-text.ts";
import { t } from "../shared/words.ts";
import { ARMING_MS, headsUpWords, plain, result, type State, stuckWords, type View, wordsFor } from "./state.ts";

/** Handles a view needs from the panel around it. */
export interface Panel {
  /** Rejects when the command did not reach Rust. */
  send(command: UiCommand): Promise<void>;
  /** The person has read this. The panel closes at once, and Rust is told. */
  dismiss(): void;
  /** Shows the macOS prompt for one app. */
  allow(bundleId: string): void;
  openSettings(kind: PermissionKind): void;
  typed(text: string, caretX: number | null): void;
  /** The person never speaks, so nothing here offers it. */
  typesOnly(): boolean;
  /** What they asked last, or wrote and did not send. */
  lastWords(): string;
  resized(): void;
  reduced(): boolean;
}

export interface Made {
  element: HTMLElement;
  width: number;
  /** Extra window height kept free, so that growing text does not resize the window each time. */
  spare?: number;
  update?(state: State): void;
  signal?(level: number, speaking: boolean): void;
  /** What Tip sits on when that is not the lip of the hollow. */
  ledge?: HTMLElement;
  /** Moves down with the lip of the hollow when the panel grows. */
  rides?: HTMLElement;
  /** Letters that were typed before the field was there. */
  begin?(text: string): void;
  /** Where the focus starts. Always the safe choice. */
  focus?: HTMLElement;
  destroy?(): void;
}

type Child = Node | string | null | undefined | false;

function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Record<string, string | boolean | EventListener>, ...children: Child[]): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  // WebKit skips buttons with the Tab key unless they ask for it. See the note in controls/index.tsx.
  if (tag === "button" || tag === "textarea") el.tabIndex = 0;
  for (const [name, value] of Object.entries(props)) {
    if (typeof value === "function") el.addEventListener(name, value);
    else if (value === true) el.setAttribute(name, "");
    else if (value !== false) el.setAttribute(name, value);
  }
  el.append(...children.filter((c): c is Node | string => c !== null && c !== undefined && c !== false));
  return el;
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

/** Marks the step in progress. */
const mitt = (): HTMLElement => h("img", { class: "now-mitt", src: MITT, alt: "", draggable: "false" });

/** Words from the person, the model or another app. They keep their own order, whatever language is around them. */
const theirs = (text = ""): HTMLElement => h("bdi", {}, text);

const button = (label: string, className: string, onClick: () => void): HTMLButtonElement =>
  h("button", { type: "button", class: `btn ${className}`.trim(), click: onClick }, label);

const stop = (panel: Panel): HTMLButtonElement => {
  const el = button(t("Stop"), "is-stop", () => panel.send({ type: "stop" }));
  el.setAttribute("aria-keyshortcuts", "Escape");
  return el;
};

let ids = 0;

function field(label: string, action: string, onSubmit: (text: string) => void, onInput?: (text: string, caretX: number | null) => void): { form: HTMLFormElement; input: HTMLTextAreaElement; go: HTMLButtonElement } {
  const id = `field${++ids}`;
  const input = h("textarea", { id, class: "input composer-input", rows: "1", placeholder: label, autocomplete: "off", spellcheck: "true" });
  const go = h("button", { type: "submit", class: "btn is-primary" }, action);
  // An empty field stays on the side of the interface, and the first letter decides after that.
  const turn = (): void => { input.dir = input.value ? "auto" : ""; };
  const submit = (): void => {
    const text = input.value.trim();
    if (text) onSubmit(text);
    else input.focus();
  };
  const form = h("form", { class: "composer", submit: (e) => { e.preventDefault(); submit(); } }, h("label", { class: "sr-only", for: id }, label), input, go);
  input.addEventListener("keydown", (e) => {
    // Return sends, Shift-Return makes a new line, and Return inside an input method only picks a word.
    if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
    e.preventDefault();
    if (!e.repeat) submit();
  });
  input.addEventListener("input", () => {
    turn();
    input.style.height = "auto";
    // The border, and one more, because the height is told without its fraction. A scroll bar would come for that.
    input.style.height = `${input.scrollHeight + 4}px`;
    const box = input.getBoundingClientRect();
    const along = Math.min(box.width - 20, 12 + input.value.length * 8);
    onInput?.(input.value, getComputedStyle(input).direction === "rtl" ? box.right - along : box.left + along);
  });
  return { form, input, go };
}

/** Puts words into a field as if somebody had typed them, with the caret behind them. */
function fill(input: HTMLTextAreaElement, text: string): void {
  input.value = text;
  input.setSelectionRange(text.length, text.length);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

const section = (name: View, ...children: Child[]): HTMLElement => h("section", { class: `view view-${name}` }, ...children);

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

function listening(state: State, panel: Panel): Made {
  const words = h("p", { class: "heard" });
  const live = new VoiceText(words, { lines: 4, reducedMotion: panel.reduced() });
  const talk = button(t("Speak instead"), "is-plain", () => { input.value = ""; panel.typed("", null); panel.send({ type: "start_listening" }); });
  const { form, input, go } = field(t("Or type it here"), t("Do it"), (text) => panel.send({ type: "submit", text }), (text, x) => {
    show(text.length > 0);
    panel.typed(text, x);
    panel.resized();
  });
  const end = stop(panel);
  form.append(talk, end);
  let resting = state.phase !== "listening";
  const show = (typing: boolean): void => {
    go.hidden = !typing;
    talk.hidden = !(typing || resting);
    words.classList.toggle("is-aside", typing);
  };
  show(false);
  live.onLines = () => panel.resized();
  const waiting = waits(panel);
  const below = h("div", { class: "below" }, form, waiting.element);
  return {
    element: section("listening", words, below), width: 520, spare: 110, focus: input, rides: below,
    update(next) {
      resting = next.phase !== "listening";
      live.setPlaceholder(resting ? t("What should I do?") : next.microphone ? t("I’m listening") : t("One moment"));
      live.setText(next.committed, next.tentative);
      show(input.value.length > 0);
      waiting.update(next);
    },
    signal: (level, speaking) => live.setSignal({ level, speaking }),
    destroy: () => live.destroy(),
  };
}

/** In place of listening, for somebody who only types. The field has the keyboard from the start. */
function writing(state: State, panel: Panel): Made {
  const { form, input, go } = field(writingWords(state), t("Do it"), (text) => panel.send({ type: "submit", text }), (text, x) => {
    show();
    panel.typed(text, x);
    panel.resized();
  });
  // The question stands above the field, in large letters, and stays there while they write.
  const label = form.querySelector("label")!;
  label.className = "asks";
  input.placeholder = "";
  input.setAttribute("aria-describedby", `${input.id}h`);
  input.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowUp" || input.value || e.isComposing || e.shiftKey || e.metaKey || e.altKey || e.ctrlKey) return;
    const last = panel.lastWords();
    if (!last) return;
    e.preventDefault();
    fill(input, last);
  });
  const hint = h("p", { id: `${input.id}h`, class: "quiet" });
  const end = button("", "is-stop", () => panel.send({ type: "stop" }));
  end.setAttribute("aria-keyshortcuts", "Escape");
  const on = button(t("Carry on"), "", () => panel.send({ type: "resume" }));
  const row = h("div", { class: "row" }, hint, end, on, go);
  form.append(row);
  let amid = state.amid;
  const show = (): void => {
    const has = input.value.trim().length > 0;
    go.hidden = !has;
    on.hidden = !amid || has;
    hint.textContent = has ? t("Return sends it") : panel.lastWords() ? t("↑ brings back your last words") : "";
  };
  const waiting = waits(panel);
  return {
    element: section("writing", form, waiting.element), width: 540, focus: input,
    begin: (text) => fill(input, text),
    update(next) {
      amid = next.amid;
      label.textContent = writingWords(next);
      end.textContent = amid ? t("Stop") : t("Close");
      show();
      waiting.update(next);
    },
  };
}

const writingWords = (state: State): string => (state.amid ? t("What should I change?") : t("What should I do?"));

function thinking(_: State, panel: Panel): Made {
  const title = h("h1", {});
  const heard = theirs();
  return {
    element: section("thinking", title, h("p", { class: "quiet clamp" }, heard), h("div", { class: "row" }, stop(panel))),
    width: 440,
    update(next) {
      title.textContent = thinkingWords(next);
      heard.textContent = next.said || (next.committed ? t("“{words}”", { words: next.committed }) : "");
    },
  };
}

const thinkingWords = (state: State): string => (state.lesson ? t("Finding the next step") : t("Working it out"));

function driving(_: State, panel: Panel): Made {
  const label = theirs();
  const title = h("h1", { class: "now" }, mitt(), h("span", { class: "clamp" }, label));
  const before = h("p", { class: "quiet before" });
  return {
    element: section("driving", title, h("div", { class: "row" }, before, stop(panel))),
    width: 400,
    update(next) {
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
    element: section("heads-up", h("h1", { class: "clamp" }, theirs(headsUpWords(notice))), h("div", { class: "row" }, h("div", { class: "rundown", "aria-hidden": "true" }, line), stop(panel))),
    width: 440,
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
  // Everything that will be sent must be seen to be readable, also when the scroll bar is hidden.
  const more = h("p", { class: "more", "aria-hidden": "true", hidden: true }, t("Scroll for the rest"));
  const measure = (): void => {
    if (!details) return;
    more.hidden = details.scrollHeight <= details.clientHeight + 2;
    more.classList.toggle("is-read", details.scrollTop + details.clientHeight >= details.scrollHeight - 4);
  };
  if (details) details.addEventListener("scroll", measure, { passive: true });
  // Tip sits on the sheet and shows it with both palms: the mitt is tipped before it is played.
  const sheet = h("div", { class: "sheet" },
    card.from_screen !== null && h("div", { id: `${id}w`, class: "from-screen" },
      icon("screen"),
      h("div", {}, h("strong", {}, t("This came from the screen, not from you")), h("q", { dir: "auto" }, plain(card.from_screen)))),
    details, more,
    h("p", { id: `${id}r`, class: "reason" }, theirs(t(card.reason))));
  const element = h("section", { class: "view view-approval", role: "alertdialog", "aria-labelledby": `${id}t`, "aria-describedby": `${id}s ${id}w ${id}r` },
    h("header", {},
      h("h1", { id: `${id}t` }, words.title),
      h("p", { id: `${id}s`, class: "subject" }, subject(card))),
    sheet,
    h("div", { class: "answers" }, no, yes),
    lost,
  );
  return { element, width: 460, focus: no, ledge: sheet, update: measure };
}

function question(state: State, panel: Panel): Made {
  const asked = state.question!;
  const id = `ask${++ids}`;
  const { form, input } = field(t("Your answer"), t("Answer"), (text) => panel.send({ type: "answer", id: asked.id, text }), () => panel.resized());
  const say = button(t("Say it"), "is-plain", () => panel.send({ type: "start_listening" }));
  return {
    element: h("section", { class: "view view-question", role: "dialog", "aria-labelledby": id },
      h("h1", { id }, theirs(plain(asked.text))), form,
      h("div", { class: "row" }, say, stop(panel))),
    width: 500, focus: input,
    update: () => void (say.hidden = panel.typesOnly()),
  };
}

function yielded(_: State, panel: Panel): Made {
  const title = h("h1", {});
  const words = theirs();
  const again = button("", "", () => panel.send({ type: "start_listening" }));
  const go = button("", "is-primary", () => panel.send({ type: "resume" }));
  return {
    element: section("yielded", title, h("p", { class: "quiet" }, words), h("div", { class: "row" }, stop(panel), again, go)),
    width: 440,
    update(state) {
      const at = state.steps.find((s) => s.ok === null)?.label ?? state.doing;
      const types = panel.typesOnly();
      const reason = yieldedWords(state, types);
      title.textContent = reason.title;
      words.textContent = reason.text ?? (at ? t("Next up: {step}", { step: at }) : types ? t("Press “Carry on” when I may go on.") : t("Say the word and I’ll carry on."));
      again.textContent = types ? t("Write to me") : t("Say it again");
      again.hidden = !state.lost || state.handOff !== null;
      go.textContent = state.handOff ? t("I’ve done it") : t("Carry on");
    },
  };
}

/** The three reasons why nothing moves. */
function yieldedWords(state: State, typesOnly: boolean): { title: string; text: string | null } {
  if (state.handOff) return { title: t("Your turn"), text: plain(state.handOff.reason) };
  if (state.lost) return { title: typesOnly ? t("I’m waiting for you") : t("I missed that"), text: plain(state.lost) };
  return { title: t("You have the mouse"), text: null };
}

/** The person does it with their own hands while Tip points. Nothing takes the focus: it belongs to the app they work in. */
function lesson(_: State, panel: Panel): Made {
  const title = theirs();
  const more = theirs();
  return {
    element: section("lesson", h("h1", { class: "now" }, mitt(), h("span", {}, title)), h("p", { class: "quiet" }, more),
      h("div", { class: "row" }, stop(panel),
        button(t("Next"), "", () => panel.send({ type: "resume" })),
        // Their words decide, whether they say them or press them. Rust knows these in English.
        button(t("Do it for me"), "", () => panel.send({ type: "submit", text: "Do it for me" })))),
    width: 460,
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
    element: section("learning", h("h1", {}, t("I’m watching")), h("p", { class: "quiet clamp" }, last),
      h("div", { class: "row" }, button(t("Forget it"), "", () => panel.send({ type: "stop" })), keep)),
    width: 460,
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
  let id: string | undefined;
  const end = button(t("Stop waiting"), "", () => {
    if (id !== undefined) panel.send({ type: "stop_waiting", id });
    panel.dismiss();
  });
  return {
    element: section("waiting", h("h1", {}, title), h("div", { class: "row" }, end)),
    width: 440,
    update(state) {
      title.textContent = plain(state.armed ?? "");
      id = state.waits.findLast((w) => w.words === state.armed)?.id;
      end.hidden = id === undefined;
    },
  };
}

function done(state: State, panel: Panel): Made {
  const finished = state.finished!;
  const facts = h("span", {});
  const line = h("p", {}, icon(finished.verified ? "check" : "open"), facts);
  // Nobody should be heard without knowing it, and the next request needs no key.
  const ears = h("p", { class: "quiet ears", hidden: true }, t("I’m still listening."));
  // There from the start, so that VoiceOver reads what comes into it.
  const offered = h("p", { class: "quiet", role: "status" });
  const keep = button(t("Remember"), "", () => {
    if (id === undefined) return;
    panel.send({ type: "remember", id });
    kept = true;
    if (document.activeElement === keep) close.focus();
    keep.remove();
    offered.textContent = t("I’ll remember that");
    panel.resized();
  });
  const offer = h("div", { class: "row offer", hidden: true }, offered, keep);
  const close = button(t("Close"), "", () => panel.dismiss());
  let id: string | undefined;
  let kept = false;
  return {
    element: section("done", h("h1", {}, theirs(plain(finished.summary))), ears, h("div", { class: "row" }, line, close), offer),
    width: 460,
    update(next) {
      ears.hidden = !next.microphone || next.forName;
      const words = result(finished, next.drawing);
      facts.textContent = words;
      line.className = finished.steps === 0 ? "quiet is-plain" : finished.verified ? "checked" : "quiet unchecked";
      if (!next.offer || kept) return;
      id = next.offer.id;
      offer.hidden = false;
      const text = t("Remember “{text}”?", { text: plain(next.offer.text) });
      if (offered.textContent !== text) offered.textContent = text;
    },
  };
}

function stuck(_: State, panel: Panel): Made {
  const title = theirs();
  const fix = theirs();
  const row = h("div", { class: "row" });
  const again = button(t("Try again"), "is-primary", () => panel.send({ type: "resume" }));
  const close = button(t("Close"), "", () => panel.dismiss());
  let help: HTMLButtonElement | null = null;
  return {
    element: section("stuck", h("h1", {}, title), h("p", { class: "fix" }, fix), row),
    width: 500,
    update(state) {
      const words = stuckWords(state);
      title.textContent = words.title;
      fix.textContent = words.fix;
      const { blocked, problem } = state;
      // Our own sentence goes the way of the interface, even if it begins with "macOS".
      if (blocked) title.dir = getComputedStyle(row).direction;
      if (!help && blocked) help = button(t("Allow {app}", { app: plain(blocked.name) }), "", () => panel.allow(blocked.bundle_id));
      else if (!help && problem?.permission) help = button(t("Open System Settings"), "", () => panel.openSettings(problem.permission!));
      const wanted = [close, ...(help ? [help] : []), again];
      // Left alone when nothing changes, so that a button never loses the focus.
      if (row.childElementCount !== wanted.length) row.replaceChildren(...wanted);
    },
  };
}

export const VIEWS: Record<Exclude<View, "hidden">, (state: State, panel: Panel) => Made> = { listening, writing, thinking, driving, "heads-up": headsUp, approval, question, yielded, lesson, learning, waiting, done, stuck };

/** What VoiceOver says when the panel changes, whether or not it has the focus. */
export function announce(state: State, view: View, typesOnly = false): string {
  switch (view) {
    // The field gets the focus, and VoiceOver reads its name.
    case "writing": return "";
    case "listening": return state.phase === "listening" ? t("Listening") : "";
    case "thinking": return state.said || thinkingWords(state);
    case "driving": return state.doing;
    case "heads-up": return t("{what} in {app}. Escape stops it.", { what: headsUpWords(state.headsUp!), app: state.headsUp!.app });
    case "approval": {
      const card = state.approval!;
      return [t("Tip needs you."), wordsFor(card).title, `${subject(card)}.`, card.from_screen !== null && t("This came from the screen, not from you.")].filter(Boolean).join(" ");
    }
    case "question": return t("Tip has a question. {question}", { question: state.question!.text });
    case "yielded": {
      const { title, text } = yieldedWords(state, typesOnly);
      return `${title}. ${text ?? t("Tip let go.")}`;
    }
    case "lesson": return state.yourTurn ? t("Step {n}. {step}", { n: state.yourTurn.number, step: plain(state.yourTurn.text) }) : "";
    // Not each step: they are busy in another app, and VoiceOver is reading that to them.
    case "learning": return t("I’m watching");
    case "waiting": return state.armed ?? "";
    case "done": return `${state.finished!.summary}. ${result(state.finished!, state.drawing)}`.trimEnd();
    case "stuck": {
      const { title, fix } = stuckWords(state);
      return `${title}. ${fix}`;
    }
    case "hidden": return "";
  }
}
