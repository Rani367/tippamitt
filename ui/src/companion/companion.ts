import type { Bridge, Notch, Signal, UiEvent } from "../shared/bridge.ts";
import acornUrl from "../shared/tip/stills/acorn.webp?url";
import { Tip, type TipPhase } from "../shared/tip/index.ts";
import { Hollow, type Size } from "./hollow.ts";
import { t } from "../shared/words.ts";
import { BETWEEN_STEPS_MS, reduce, START, type State, type View, viewOf } from "./state.ts";
import { announce, type Made, type Panel, VIEWS } from "./views.ts";
import "../shared/base.css";
import "../shared/controls/controls.css";
import "./companion.css";

/** Tip's size in pixels at normal text size. It grows with the text. */
const TIP = 118;
/** Room around the hollow for its shadow and for the feet and tail that hang over its lip. */
const MARGIN = { x: 30, y: 30 };

const POSE: Record<View, TipPhase> = {
  hidden: "resting", listening: "listening", thinking: "thinking", driving: "driving", "heads-up": "ready", approval: "asking", question: "asking", yielded: "yielded", lesson: "driving", learning: "yielded", waiting: "ready", done: "done", stuck: "stuck",
};

/** Tip is out on the desktop, and the acorn keeps his place. */
const isOut = (view: View): boolean => view === "driving" || view === "lesson";

export interface CompanionOptions {
  notch: Notch | null;
  reducedMotion?: boolean;
  /** Leave the page's focus alone. Only the gallery needs this. */
  passive?: boolean;
}

/** The panel that grows out of the notch. It owns one element and talks to Rust only through the bridge. */
export class Companion {
  readonly element: HTMLDivElement;
  readonly #bridge: Bridge;
  readonly #notch: Notch;
  readonly #passive: boolean;
  readonly #reduced: () => boolean;
  readonly #hollow: Hollow;
  readonly #stage: HTMLDivElement;
  readonly #seat: HTMLDivElement;
  readonly #acorn: HTMLImageElement;
  readonly #polite: HTMLDivElement;
  readonly #urgent: HTMLDivElement;
  readonly #tip: Tip;
  readonly #off: (() => void)[] = [];
  readonly #abort = new AbortController();
  #state: State = START;
  #view: View = "hidden";
  #made: Made | null = null;
  #typing = false;
  #dismissed = false;
  #window: Size = { w: 0, h: 0 };
  #wanted: Size = { w: 0, h: 0 };
  #queued = false;
  #askId = "";
  #ledge = Infinity;
  /** How high the hollow is going to be. */
  #height = 0;
  #gone = 0;
  #between = 0;
  #finished: State["finished"] = null;

  constructor(root: HTMLElement, bridge: Bridge, options: CompanionOptions) {
    this.#bridge = bridge;
    this.#passive = options.passive ?? false;
    this.#notch = options.notch ?? { width: 150, height: 0 };
    const query = matchMedia("(prefers-reduced-motion: reduce)");
    this.#reduced = () => options.reducedMotion ?? query.matches;

    this.element = document.createElement("div");
    this.element.className = "companion";
    this.element.dataset.view = "hidden";
    this.element.style.setProperty("--notch", `${this.#notch.height}px`);
    // The answers of a long card must never lie below the edge of the display.
    this.element.style.setProperty("--room", `${screen.height - this.#notch.height - MARGIN.y}px`);
    this.element.innerHTML = `
      <svg class="hollow" aria-hidden="true"><path class="hollow-dark"/><path class="hollow-amber"/></svg>
      <div class="stage"></div>
      <img class="acorn" src="${acornUrl}" alt="" draggable="false">
      <div class="seat"></div>
      <div class="sr-only" role="status"></div>
      <div class="sr-only" role="alert"></div>`;
    const pick = <T extends Element>(selector: string): T => this.element.querySelector<T>(selector)!;
    this.#stage = pick(".stage");
    this.#seat = pick(".seat");
    this.#acorn = pick(".acorn");
    this.#polite = pick('[role="status"]');
    this.#urgent = pick('[role="alert"]');
    root.append(this.element);

    const scale = rem();
    const size = TIP * scale;
    this.#tip = new Tip(this.#seat, { size, reducedMotion: options.reducedMotion });
    this.#tip.setHidden(true);
    this.#hollow = new Hollow([pick(".hollow-dark"), pick(".hollow-amber")], { w: this.#notch.width, h: this.#notch.height });
    this.#hollow.onMove = ({ w, h }) => {
      // A new line of speech makes room at once, and the hollow takes a moment to follow. What is below
      // the words rides down with the lip, so that it never sticks out of the hollow.
      const rides = this.#made?.rides;
      if (rides) {
        const behind = Math.max(-44 * scale, Math.min(0, h - this.#height));
        rides.style.transform = behind < -0.5 ? `translateY(${behind.toFixed(1)}px)` : "";
      }
      const left = -w / 2 + 4;
      const top = Math.min(h, this.#ledge) - size + 1;
      this.#seat.style.transform = `translate(${left.toFixed(2)}px, ${top.toFixed(2)}px)`;
      this.#acorn.style.transform = `translate(${(left + 34 * scale).toFixed(2)}px, ${(h - 42 * scale).toFixed(2)}px)`;
    };
    this.#hollow.onRest = () => this.#fitWindow(this.#wanted, true);
    this.#hollow.onMove(this.#hollow.size);

    this.#off.push(bridge.onEvent(this.#receive), bridge.onSignal(this.#hear));
    const { signal } = this.#abort;
    if (!this.#passive) document.addEventListener("keydown", this.#key, { signal });
    void document.fonts?.ready.then(() => this.#layout());
  }

  destroy(): void {
    for (const off of this.#off) off();
    this.#abort.abort();
    clearTimeout(this.#gone);
    clearTimeout(this.#between);
    this.#made?.destroy?.();
    this.#hollow.destroy();
    this.#tip.destroy();
    this.element.remove();
  }

  readonly #panel: Panel = {
    send: (command) => {
      if (command.type === "submit" || command.type === "stop") this.#typing = false;
      const sent = this.#bridge.send(command);
      // A card keeps its question open when the answer is lost. Everything else says so in its own panel.
      if (command.type !== "approve" && command.type !== "decline") sent.catch(this.#lost);
      // With nothing running, Rust has nothing to answer: the panel closes by itself.
      if (command.type === "stop" && this.#state.phase === "resting") this.#draw();
      return sent;
    },
    dismiss: () => {
      this.#dismissed = true;
      this.#draw();
      // The panel is closed either way. Rust only needs to know so that a page that opens later agrees.
      this.#bridge.send({ type: "dismiss" }).catch(() => {});
    },
    allow: (bundleId) => void this.#bridge.allowApp(bundleId).catch(this.#lost),
    openSettings: (kind) => void this.#bridge.openPermissionSettings(kind).catch(this.#lost),
    typed: (text, caretX) => {
      this.#typing = text.length > 0;
      const box = this.element.getBoundingClientRect();
      this.#tip.lookAt(caretX === null ? null : { x: caretX, y: box.top + this.#hollow.size.h - 20 });
    },
    resized: () => this.#layout(),
    reduced: () => this.#reduced(),
  };

  /** Several events often arrive together. They are folded at once and drawn once. */
  #receive = (event: UiEvent): void => {
    const before = this.#state;
    this.#state = reduce(before, event);
    this.#pauseBetweenSteps();
    if (event.type === "phase" && event.phase !== before.phase) this.#dismissed = false;
    if (this.#queued) return;
    this.#queued = true;
    queueMicrotask(() => {
      this.#queued = false;
      this.#draw();
    });
  };

  /** The step before stays for a moment while Tip looks for the next one, so that the panel does not flicker. */
  #pauseBetweenSteps(): void {
    const waits = this.#state.phase === "thinking" && this.#state.yourTurn !== null;
    if (!waits) {
      clearTimeout(this.#between);
      this.#between = 0;
    } else this.#between ||= window.setTimeout(() => {
      this.#between = 0;
      this.#state = { ...this.#state, yourTurn: null };
      this.#draw();
    }, BETWEEN_STEPS_MS);
  }

  #lost = (cause: unknown): void => {
    this.#receive({ type: "phase", phase: "stuck", epoch: this.#state.epoch });
    this.#receive({ type: "problem", permission: null, title: t("That did not reach Tip"), fix: typeof cause === "string" && cause ? cause : t("Try again, or quit Tippamitt and open it once more.") });
  };

  #hear = (signal: Signal): void => {
    if (this.#view !== "listening") return;
    this.#tip.setSignal(signal);
    this.#made?.signal?.(signal.level, signal.speaking);
  };

  #draw(): void {
    const state = this.#state;
    const view = this.#dismissed ? "hidden" : viewOf(state, this.#typing);
    if (view === null) return;
    // A second question, approval or heads-up is a new card, even when one is already open.
    const ask = view === "approval" ? state.approval!.id : view === "question" ? state.question!.id : view === "heads-up" ? state.headsUp!.id : "";
    // So is the result of something that was waited for, when it comes on top of another one.
    const fresh = view !== this.#view || ask !== this.#askId || (view === "done" && state.finished !== this.#finished);
    this.#askId = ask;
    this.#finished = state.finished;
    if (fresh) this.#show(view);
    this.#made?.update?.(state);
    this.#announce(view);
    this.#layout();
    if (fresh && !this.#passive) this.#made?.focus?.focus({ preventScroll: true });
  }

  #show(view: View): void {
    const from = this.#view;
    this.#view = view;
    this.element.dataset.view = view;
    const old = this.#made;
    this.#made = view === "hidden" ? null : VIEWS[view](this.#state, this.#panel);
    if (old) {
      old.destroy?.();
      old.element.inert = true;
      old.element.removeAttribute("role");
      this.#leave(old.element);
    }
    if (this.#made) {
      this.#made.element.style.width = `${this.#made.width * rem()}px`;
      this.#stage.append(this.#made.element);
      this.#enter(this.#made.element, from === "hidden");
    }

    this.#tip.lookAt(null);
    if (isOut(view)) this.#goOut();
    else {
      // Tip is back in the hollow before anything else, so that it is there to let go or to ask.
      clearTimeout(this.#gone);
      this.#tip.setHidden(view === "hidden");
      this.#seat.classList.remove("is-out");
      // Tip only claps for a result it has checked.
      this.#tip.setPhase(view === "done" && !this.#state.finished?.verified ? "resting" : POSE[view]);
      if (isOut(from)) for (const a of this.#tip.element.getAnimations?.() ?? []) a.finish();
    }
  }

  /** Tip leaves to work on the desktop. The acorn keeps its place. */
  #goOut(): void {
    this.#seat.classList.add("is-out");
    this.#tip.setPhase("driving");
    this.#gone = window.setTimeout(() => this.#tip.setHidden(true), 160);
  }

  #enter(element: HTMLElement, opening: boolean): void {
    if (typeof element.animate !== "function") return;
    // While the hollow opens there is no room for the words yet.
    const delay = this.#reduced() ? 0 : opening ? 150 : 70;
    element.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 120, delay, fill: "backwards", easing: "linear" });
  }

  #leave(element: HTMLElement): void {
    if (typeof element.animate !== "function") return element.remove();
    const out = element.animate([{ opacity: 1 }, { opacity: 0 }], { duration: this.#reduced() ? 120 : 70, fill: "forwards", easing: "linear" });
    out.onfinish = out.oncancel = () => element.remove();
  }

  #layout(): void {
    const made = this.#made;
    if (!made) {
      this.#wanted = { w: this.#notch.width, h: this.#notch.height };
      this.#hollow.close(this.#reduced());
      return;
    }
    const w = made.width * rem();
    this.#ledge = made.ledge ? this.#notch.height + made.ledge.offsetTop + 3 : Infinity;
    const h = this.#notch.height + made.element.offsetHeight;
    this.#height = h;
    this.#wanted = { w: w + MARGIN.x * 2, h: h + MARGIN.y + (made.spare ?? 0) };
    this.#fitWindow(this.#wanted, false);
    this.#hollow.to({ w, h }, this.#reduced());
  }

  /** Grows the native window before the hollow moves and shrinks it afterwards, never in between. */
  #fitWindow(size: Size, exact: boolean): void {
    const next = exact ? size : { w: Math.max(size.w, this.#window.w), h: Math.max(size.h, this.#window.h) };
    const w = Math.max(1, Math.ceil(next.w));
    const h = Math.max(1, Math.ceil(next.h));
    if (w === this.#window.w && h === this.#window.h) return;
    this.#window = { w, h };
    void this.#bridge.resizeCompanion(w, h);
  }

  #announce(view: View): void {
    const urgent = view === "approval" || view === "question" || view === "heads-up";
    const words = announce(this.#state, view);
    const [say, hush] = urgent ? [this.#urgent, this.#polite] : [this.#polite, this.#urgent];
    if (say.textContent !== words) say.textContent = words;
    if (hush.textContent) hush.textContent = "";
  }

  #key = (e: KeyboardEvent): void => {
    if (e.key !== "Escape" || e.isComposing) return;
    e.preventDefault();
    switch (this.#view) {
      case "hidden":
      // It belongs to the app that is being shown.
      case "learning":
        return;
      case "approval":
        this.#panel.send({ type: "decline", id: this.#state.approval!.id }).catch(this.#lost);
        return;
      case "waiting":
      case "done":
      case "stuck":
        this.#panel.dismiss();
        return;
      default:
        this.#panel.send({ type: "stop" });
    }
  };
}

/** Text size follows the person's setting, and the panel follows the text. */
function rem(): number {
  return (parseFloat(getComputedStyle(document.documentElement).fontSize) || 16) / 16;
}
