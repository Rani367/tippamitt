import type { PermissionKind, UiCommand } from "../shared/bridge.ts";
import { SHAPES } from "../shared/tip/geometry.ts";
import { VoiceText } from "../shared/voice-text.ts";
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

function icon(name: "check" | "mitt" | "screen" | "open"): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", `icon icon-${name}`);
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  const drawings = {
    check: ["0 0 16 16", "M3 8.6L6.4 12L13 4.6"],
    mitt: ["-24 -47 58 58", SHAPES.mitt],
    screen: ["0 0 20 20", "M2.5 4H17.5V13.5H2.5ZM7 17H13M10 13.5V17"],
    open: ["0 0 16 16", "M8 2.5A5.5 5.5 0 1 1 7.99 2.5Z"],
  } as const;
  svg.setAttribute("viewBox", drawings[name][0]);
  path.setAttribute("d", drawings[name][1]);
  svg.append(path);
  if (name === "mitt") {
    // The cuff makes it a mitt and not a blob.
    const cuff = path.cloneNode() as SVGPathElement;
    cuff.setAttribute("d", SHAPES.cuff);
    cuff.setAttribute("class", "icon-cuff");
    svg.append(cuff);
  }
  return svg;
}

const button = (label: string, className: string, onClick: () => void): HTMLButtonElement =>
  h("button", { type: "button", class: `btn ${className}`.trim(), click: onClick }, label);

const stop = (panel: Panel): HTMLButtonElement => {
  const el = button("Stop", "is-stop", () => panel.send({ type: "stop" }));
  el.setAttribute("aria-keyshortcuts", "Escape");
  return el;
};

let ids = 0;

function field(label: string, action: string, onSubmit: (text: string) => void, onInput?: (text: string, caretX: number | null) => void): { form: HTMLFormElement; input: HTMLTextAreaElement; go: HTMLButtonElement } {
  const id = `field${++ids}`;
  const input = h("textarea", { id, class: "input composer-input", rows: "1", placeholder: label, autocomplete: "off", spellcheck: "true" });
  const go = h("button", { type: "submit", class: "btn is-primary" }, action);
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
    input.style.height = "auto";
    input.style.height = `${input.scrollHeight + 3}px`;
    const box = input.getBoundingClientRect();
    onInput?.(input.value, box.left + Math.min(box.width - 20, 12 + input.value.length * 8));
  });
  return { form, input, go };
}

const section = (name: View, ...children: Child[]): HTMLElement => h("section", { class: `view view-${name}` }, ...children);

function listening(state: State, panel: Panel): Made {
  const words = h("p", { class: "heard" });
  const live = new VoiceText(words, { lines: 4, reducedMotion: panel.reduced() });
  const talk = button("Speak instead", "is-plain", () => { input.value = ""; panel.typed("", null); panel.send({ type: "start_listening" }); });
  const { form, input, go } = field("Or type it here", "Do it", (text) => panel.send({ type: "submit", text }), (text, x) => {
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
  const element = section("listening", words, form);
  return {
    element, width: 520, spare: 110, focus: input, rides: form,
    update(next) {
      resting = next.phase !== "listening";
      live.setPlaceholder(resting ? "What should I do?" : next.microphone ? "I’m listening" : "One moment");
      live.setText(next.committed, next.tentative);
      show(input.value.length > 0);
    },
    signal: (level, speaking) => live.setSignal({ level, speaking }),
    destroy: () => live.destroy(),
  };
}

function thinking(_: State, panel: Panel): Made {
  const title = h("h1", {}, "Working it out");
  const heard = h("p", { class: "quiet clamp" });
  return {
    element: section("thinking", title, heard, h("div", { class: "row" }, stop(panel))),
    width: 440,
    update(next) {
      heard.textContent = next.said || (next.committed ? `“${next.committed}”` : "");
    },
  };
}

function driving(_: State, panel: Panel): Made {
  const label = h("span", { class: "clamp" });
  const title = h("h1", { class: "now" }, icon("mitt"), label);
  const before = h("p", { class: "quiet before" });
  return {
    element: section("driving", title, h("div", { class: "row" }, before, stop(panel))),
    width: 400,
    update(next) {
      label.textContent = plain(next.doing || "Getting ready");
      const last = next.steps.filter((s) => s.ok).at(-1);
      before.replaceChildren(...(last ? [icon("check"), h("span", { class: "sr-only" }, "Done: "), h("span", {}, last.label)] : next.said ? [next.said] : []));
    },
  };
}

/** Tip says what is about to happen, holds out his mitt, and does it when the line has run down. */
function headsUp(state: State, panel: Panel): Made {
  const notice = state.headsUp!;
  const line = h("i", {});
  let running: Animation | null = null;
  return {
    element: section("heads-up", h("h1", { class: "clamp" }, headsUpWords(notice)), h("div", { class: "row" }, h("div", { class: "rundown", "aria-hidden": "true" }, line), stop(panel))),
    width: 440,
    update() {
      // Started once it is on the page. With Reduce Motion it goes down in four steps.
      running ??= line.animate?.([{ transform: "scaleX(1)" }, { transform: "scaleX(0)" }], { duration: notice.seconds * 1000, fill: "forwards", easing: panel.reduced() ? "steps(4)" : "linear" }) ?? null;
    },
    destroy: () => running?.pause(),
  };
}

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
      lost.textContent = "That did not reach me, so answer again.";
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

  const details = card.details.length > 0 && h("dl", { class: "details", tabindex: "0", "aria-label": "Details" });
  if (details) {
    for (const [name, value] of card.details) {
      details.append(h("div", {}, h("dt", {}, name), h("dd", {}, h("bdi", {}, plain(value)))));
    }
  }
  // Everything that will be sent must be seen to be readable, also when the scroll bar is hidden.
  const more = h("p", { class: "more", "aria-hidden": "true", hidden: true }, "Scroll for the rest");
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
      h("div", {}, h("strong", {}, "This came from the screen, not from you"), h("q", {}, plain(card.from_screen)))),
    details, more,
    h("p", { id: `${id}r`, class: "reason" }, card.reason));
  const element = h("section", { class: "view view-approval", role: "alertdialog", "aria-labelledby": `${id}t`, "aria-describedby": `${id}s ${id}w ${id}r` },
    h("header", {},
      h("h1", { id: `${id}t` }, words.title),
      h("p", { id: `${id}s`, class: "subject" }, h("bdi", {}, plain(card.target)), ` in ${card.app}`)),
    sheet,
    h("div", { class: "answers" }, no, yes),
    lost,
  );
  return { element, width: 460, focus: no, ledge: sheet, update: measure };
}

function question(state: State, panel: Panel): Made {
  const asked = state.question!;
  const id = `ask${++ids}`;
  const { form, input } = field("Your answer", "Answer", (text) => panel.send({ type: "answer", id: asked.id, text }), () => panel.resized());
  return {
    element: h("section", { class: "view view-question", role: "dialog", "aria-labelledby": id },
      h("h1", { id }, plain(asked.text)), form,
      h("div", { class: "row" }, button("Say it", "is-plain", () => panel.send({ type: "start_listening" })), stop(panel))),
    width: 500, focus: input,
  };
}

function yielded(_: State, panel: Panel): Made {
  const title = h("h1", {});
  const words = h("p", { class: "quiet" });
  const again = button("Say it again", "", () => panel.send({ type: "start_listening" }));
  const go = button("Carry on", "is-primary", () => panel.send({ type: "resume" }));
  return {
    element: section("yielded", title, words, h("div", { class: "row" }, stop(panel), again, go)),
    width: 440,
    update(state) {
      const at = state.steps.find((s) => s.ok === null)?.label ?? state.doing;
      const reason = yieldedWords(state);
      title.textContent = reason.title;
      words.textContent = reason.text ?? (at ? `Next up: ${at}` : "Say the word and I’ll carry on.");
      again.hidden = !state.lost || state.handOff !== null;
      go.textContent = state.handOff ? "I’ve done it" : "Carry on";
    },
  };
}

/** The three reasons why nothing moves. */
function yieldedWords(state: State): { title: string; text: string | null } {
  if (state.handOff) return { title: "Your turn", text: plain(state.handOff.reason) };
  if (state.lost) return { title: "I missed that", text: plain(state.lost) };
  return { title: "You have the mouse", text: null };
}

function done(state: State, panel: Panel): Made {
  const finished = state.finished!;
  // Nobody should be heard without knowing it, and the next request needs no key.
  const ears = h("p", { class: "quiet ears", hidden: true }, "I’m still listening.");
  return {
    element: section("done",
      h("h1", {}, plain(finished.summary)),
      ears,
      h("div", { class: "row" },
        h("p", { class: finished.verified ? "checked" : "quiet unchecked" }, icon(finished.verified ? "check" : "open"), h("span", {}, result(finished))),
        button("Close", "", () => panel.dismiss()))),
    width: 460,
    update(now) { ears.hidden = !now.microphone; },
  };
}

function stuck(_: State, panel: Panel): Made {
  const title = h("h1", {});
  const fix = h("p", { class: "fix" });
  const row = h("div", { class: "row" });
  const again = button("Try again", "is-primary", () => panel.send({ type: "resume" }));
  const close = button("Close", "", () => panel.dismiss());
  let help: HTMLButtonElement | null = null;
  return {
    element: section("stuck", title, fix, row),
    width: 500,
    update(state) {
      const words = stuckWords(state);
      title.textContent = plain(words.title);
      fix.textContent = plain(words.fix);
      const { blocked, problem } = state;
      if (!help && blocked) help = button(`Allow ${plain(blocked.name)}`, "", () => panel.allow(blocked.bundle_id));
      else if (!help && problem?.permission) help = button("Open System Settings", "", () => panel.openSettings(problem.permission!));
      const wanted = [close, ...(help ? [help] : []), again];
      // Left alone when nothing changes, so that a button never loses the focus.
      if (row.childElementCount !== wanted.length) row.replaceChildren(...wanted);
    },
  };
}

export const VIEWS: Record<Exclude<View, "hidden">, (state: State, panel: Panel) => Made> = { listening, thinking, driving, "heads-up": headsUp, approval, question, yielded, done, stuck };

/** What VoiceOver says when the panel changes, whether or not it has the focus. */
export function announce(state: State, view: View): string {
  switch (view) {
    case "listening": return state.phase === "listening" ? "Listening" : "";
    case "thinking": return state.said || "Working it out";
    case "driving": return state.doing;
    case "heads-up": return `${headsUpWords(state.headsUp!)} in ${state.headsUp!.app}. Escape stops it.`;
    case "approval": {
      const card = state.approval!;
      const from = card.from_screen === null ? "" : " This came from the screen, not from you.";
      return `Tip needs you. ${wordsFor(card).title} ${plain(card.target)} in ${card.app}.${from}`;
    }
    case "question": return `Tip has a question. ${state.question!.text}`;
    case "yielded": {
      const { title, text } = yieldedWords(state);
      return `${title}. ${text ?? "Tip let go."}`;
    }
    case "done": return `${state.finished!.summary}. ${result(state.finished!)}`;
    case "stuck": {
      const { title, fix } = stuckWords(state);
      return `${title}. ${fix}`;
    }
    case "hidden": return "";
  }
}
