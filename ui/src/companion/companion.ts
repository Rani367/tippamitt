import type { Bridge, Notch, Settings, Signal, UiEvent } from "../shared/bridge.ts";
import acornUrl from "../shared/tip/stills/acorn.webp?url";
import { openStage } from "../shared/tip/figure.ts";
import { Tip, type TipPhase } from "../shared/tip/index.ts";
import { t } from "../shared/words.ts";
import { arch, Hollow, type Size } from "./hollow.ts";
import { BOX, LEANS, Perch } from "./perch.ts";
import { BETWEEN_STEPS_MS, reduce, START, type State, type View, viewOf } from "./state.ts";
import { announce, type Made, type Panel, VIEWS } from "./views.ts";
import "../shared/base.css";
import "../shared/controls/controls.css";
import "./companion.css";

/** Tip's size in pixels at normal text size. It grows with the text. */
const TIP = 118;
/** Room under the hollow for its shadow and for the feet and tail that hang over its lip. */
const MARGIN = 30;
/** How far feet and tail reach over the lip, as a share of Tip's size. */
const HANG = 0.4;
/** Reduce Motion: everything fades in this many milliseconds. */
const FADE = 120;

const FONTS = ['640 24px "Anybody Variable"', '400 16px "Atkinson Hyperlegible Next Variable"'];
/** These need everything that Tip can hold or cast in here. */
const REHEARSED: TipPhase[] = ["thinking", "driving", "asking"];

/** Who only types leaves the field without a word. How long after the last key he goes home by himself. */
const LEAVES = {
  /** They are in another app, and the field is empty. */
  elsewhere: 1_000,
  empty: 90_000,
  /** There are words in the field. The arrow brings them back later. */
  draft: 5 * 60_000,
};
/** Letters that are typed so shortly before the field is there are meant for it. */
const EARLY_MS = 1_000;

const clamp = (n: number): number => Math.min(1, Math.max(0, n));

const POSE: Record<View, TipPhase> = {
  hidden: "resting", listening: "listening", writing: "reading", thinking: "thinking", driving: "driving", "heads-up": "ready", approval: "asking", question: "asking", yielded: "yielded", lesson: "driving", learning: "yielded", waiting: "ready", done: "done", stuck: "stuck",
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
  #notch: Notch;
  readonly #passive: boolean;
  readonly #reduced: () => boolean;
  readonly #hollow: Hollow;
  readonly #perch: Perch;
  readonly #room: HTMLDivElement;
  readonly #stage: HTMLDivElement;
  readonly #seat: HTMLDivElement;
  readonly #sprout: HTMLDivElement;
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
  #reported: Size = { w: 0, h: 0 };
  /** What Tip is going to do once he leans out. */
  #next: TipPhase | null = null;
  #fading: Animation | null = null;
  #queued = false;
  #askId = "";
  #typesOnly = false;
  /** What stands in the field of somebody who only types. */
  #draft = "";
  #last = "";
  /** The field has done its work, even if the next one is wanted before anything was drawn. */
  #isOver = false;
  #early = { text: "", at: -Infinity };
  /** Their keys arrive here, as far as anybody has said. */
  #hasKeyboard = true;
  #leaving = 0;
  /** How high the hollow is going to be. */
  #height = 0;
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
    this.#measure();
    this.element.innerHTML = `
      <svg class="hollow" aria-hidden="true"><path class="hollow-dark"/><path class="hollow-amber"/></svg>
      <div class="room"><div class="stage"></div></div>
      <img class="acorn" src="${acornUrl}" alt="" draggable="false">
      <div class="seat"><div class="sprout"></div></div>
      <div class="sr-only" role="status"></div>
      <div class="sr-only" role="alert"></div>`;
    const pick = <T extends Element>(selector: string): T => this.element.querySelector<T>(selector)!;
    this.#room = pick(".room");
    this.#stage = pick(".stage");
    this.#seat = pick(".seat");
    this.#sprout = pick(".sprout");
    this.#acorn = pick(".acorn");
    this.#polite = pick('[role="status"]');
    this.#urgent = pick('[role="alert"]');
    root.append(this.element);

    const scale = rem();
    const size = TIP * scale;
    this.#tip = new Tip(this.#sprout, { size, reducedMotion: options.reducedMotion });
    this.#tip.setHidden(true);
    this.#hollow = new Hollow([pick(".hollow-dark"), pick(".hollow-amber")], { w: this.#notch.width, h: this.#notch.height });
    this.#perch = new Perch(this.#notch.height);
    this.#hollow.rider = this.#perch;
    this.#hollow.onMove = ({ w, h }, outline) => {
      // Words are only ever seen inside the hollow, also while it is smaller than they are.
      this.#room.style.clipPath = `path("${outline}")`;
      // A new line of speech makes room at once, and the hollow takes a moment to follow. What is below
      // the words rides down with the lip, so that it never sticks out of the hollow.
      const rides = this.#made?.rides;
      if (rides) {
        const behind = Math.max(-44 * scale, Math.min(0, h - this.#height));
        rides.style.transform = behind < -0.5 ? `translateY(${behind.toFixed(1)}px)` : "";
      }
      const left = -w / 2 + 4;
      this.#seatTip({ w, h }, left, Math.min(h, this.#perch.y) - size + 1, size);
      this.#acorn.style.transform = `translate(${(left + 34 * scale).toFixed(2)}px, ${(h - 42 * scale).toFixed(2)}px)`;
    };
    this.#hollow.onRest = () => {
      this.#room.style.clipPath = "";
      if (this.#view === "hidden") this.#report({ w: this.#notch.width, h: this.#notch.height });
    };
    this.#hollow.close(true);

    this.#off.push(bridge.onEvent(this.#receive), bridge.onSignal(this.#hear), bridge.onSettings(this.#choose));
    const { signal } = this.#abort;
    if (!this.#passive) {
      document.addEventListener("keydown", this.#key, { signal });
      for (const [type, has] of [["focus", true], ["blur", false]] as const) {
        addEventListener(type, () => {
          this.#hasKeyboard = has;
          this.#leaveLater();
        }, { signal });
      }
    }
    // Nobody sees the page now, so a movement that has not ended may as well have.
    document.addEventListener("visibilitychange", () => { if (document.hidden && this.#view === "hidden") this.#hollow.close(true); }, { signal });
    void this.#rehearse();
  }

  /** The notch of the display that the panel is on now. */
  setNotch(notch: Notch | null): void {
    this.#notch = notch ?? { width: 150, height: 0 };
    this.#measure();
    this.#hollow.setClosed({ w: this.#notch.width, h: this.#notch.height });
    if (this.#made) this.#layout();
  }

  #measure(): void {
    this.element.style.setProperty("--notch", `${this.#notch.height}px`);
    // The answers of a long card must never lie below the edge of the display.
    this.element.style.setProperty("--room", `${screen.height - this.#notch.height - MARGIN}px`);
  }

  /**
   * Everything that the first opening needs is fetched, decoded and drawn once right after the page has loaded, while
   * nothing is on screen. After that it costs nothing.
   */
  async #rehearse(): Promise<void> {
    const gone = (): boolean => this.#abort.signal.aborted;
    void this.#acorn.decode?.().catch(() => {});
    void Promise.all(FONTS.map((font) => document.fonts?.load(font))).then(() => { if (!gone()) this.#layout(); }, () => {});
    const live = await openStage();
    if (gone()) return;
    // Until here he would be a still picture that turns into the live Tip before everyone's eyes.
    this.#perch.ready = true;
    if (this.#view !== "hidden") return this.#layout();
    if (!live) return;
    for (const phase of [...REHEARSED, "resting" as const]) {
      await new Promise((next) => setTimeout(next, 30));
      if (gone() || this.#view !== "hidden") return;
      this.#tip.setPhase(phase);
      this.#tip.settle();
    }
  }

  destroy(): void {
    for (const off of this.#off) off();
    this.#abort.abort();
    clearTimeout(this.#between);
    clearTimeout(this.#leaving);
    this.#made?.destroy?.();
    this.#hollow.destroy();
    this.#tip.destroy();
    this.element.remove();
  }

  readonly #panel: Panel = {
    send: (command) => {
      if (command.type === "submit" || command.type === "stop") this.#typing = false;
      // It is on its way, and nobody has to be told that the field is empty now.
      if (command.type === "submit" && this.#view === "writing") [this.#last, this.#draft] = [command.text, ""];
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
      if (this.#view === "writing") this.#write(text);
      const box = this.element.getBoundingClientRect();
      this.#tip.lookAt(caretX === null ? null : { x: caretX, y: box.top + this.#hollow.size.h - 20 });
    },
    typesOnly: () => this.#typesOnly,
    lastWords: () => this.#last,
    resized: () => this.#layout(),
    reduced: () => this.#reduced(),
  };

  #choose = ({ typing_only }: Settings): void => {
    if (typing_only === this.#typesOnly) return;
    this.#typesOnly = typing_only;
    this.#draw();
  };

  /** Rust has to know whether there are words that were not sent: a task does not go on after them. */
  #write(text: string): void {
    const had = this.#draft.trim() !== "", has = text.trim() !== "";
    this.#draft = text;
    if (had !== has) this.#panel.send({ type: "draft", on: has }).catch(() => {});
    this.#leaveLater();
  }

  /** Nobody stands at the field any more, and an open one keeps everything else waiting. */
  #leaveLater(): void {
    clearTimeout(this.#leaving);
    if (this.#view !== "writing" || this.#passive) return;
    const after = this.#draft.trim() ? LEAVES.draft : this.#hasKeyboard ? LEAVES.empty : LEAVES.elsewhere;
    this.#leaving = window.setTimeout(() => void this.#panel.send({ type: "stop_listening" }).catch(() => {}), after);
  }

  /** Several events often arrive together. They are folded at once and drawn once. */
  #receive = (event: UiEvent): void => {
    const before = this.#state;
    this.#state = reduce(before, event);
    this.#pauseBetweenSteps();
    if (event.type === "phase" && event.phase !== before.phase) this.#dismissed = false;
    if (event.type === "phase" && event.phase !== "listening") this.#isOver = this.#view === "writing";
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
    const view = this.#dismissed ? "hidden" : viewOf(state, this.#typing, this.#typesOnly);
    if (view === null) return;
    // A second question, approval or heads-up is a new card, even when one is already open.
    const ask = view === "approval" ? state.approval!.id : view === "question" ? state.question!.id : view === "heads-up" ? state.headsUp!.id : "";
    // So is the result of something that was waited for, when it comes on top of another one.
    const fresh = view !== this.#view || ask !== this.#askId || (view === "done" && state.finished !== this.#finished) || this.#isOver;
    this.#isOver = false;
    this.#askId = ask;
    this.#finished = state.finished;
    if (fresh) this.#show(view);
    this.#made?.update?.(state);
    if (fresh && view === "writing") {
      if (performance.now() - this.#early.at < EARLY_MS) this.#made?.begin?.(this.#early.text);
      this.#early = { text: "", at: -Infinity };
    }
    this.#announce(view);
    this.#layout();
    if (fresh && !this.#passive) this.#made?.focus?.focus({ preventScroll: true });
  }

  #show(view: View): void {
    const from = this.#view;
    if (from === "writing") {
      // Sent away with words in the field. Nobody has to write them again.
      if (this.#draft.trim()) this.#last = this.#draft.trim();
      this.#draft = "";
      this.#typing = false;
    }
    this.#view = view;
    if (view === "writing") this.#hasKeyboard = true;
    this.#leaveLater();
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
    // While Tip works on the desktop the hollow is empty, and the acorn keeps his place.
    this.#perch.mode = view === "hidden" ? "in" : isOut(view) ? "away" : "out";
    // Tip only claps for a result it has checked.
    this.#next = view === "done" && !this.#state.finished?.verified ? "resting" : POSE[view];
    if (this.#perch.hidden && view !== "hidden") this.#tip.setPhase("resting");
  }

  /** Puts Tip where he is in this frame: behind the rim, on it, or on the way to the desktop and back. */
  #seatTip({ w, h }: Size, left: number, top: number, size: number): void {
    const { rise, speed, gone, hidden } = this.#perch;
    const unit = size / BOX;
    this.#tip.setHidden(hidden);
    this.#sprout.style.opacity = hidden ? "0" : gone > 0 ? clamp((0.95 - gone) / 0.4).toFixed(3) : "";
    if (hidden) return;
    // Over the rim he comes as he is, and only then gets to what he is here for.
    if (this.#next && rise > LEANS) {
      this.#tip.setPhase(this.#next);
      this.#next = null;
    }
    this.#seat.style.transform = `translate(${left.toFixed(2)}px, ${top.toFixed(2)}px)`;
    // The rim hides what is still inside, along its own curve. Feet and tail swing over it last.
    const over = clamp((rise + 0.4) / 0.4);
    const more = HANG * size * over;
    const rim = this.#perch.ledge === null
      ? `path("${arch(w + 2 * more, h + more, 1, -left, -top)}")`
      : `inset(-100% -100% ${(-more).toFixed(2)}px -100%)`;
    this.#seat.style.clipPath = over === 1 ? "" : rim;
    const stretch = 1 + Math.max(-0.07, Math.min(0.07, speed * 0.007));
    const x = -0.45 * gone * size;
    const y = (0.8 * gone * gone - 0.32 * Math.sin(Math.min(1, gone) * Math.PI)) * size;
    const turn = -5 * clamp(-rise) - 13 * gone;
    const scale = 1 - 0.38 * gone;
    this.#sprout.style.transform = `translate(${x.toFixed(2)}px, ${(y - rise * unit).toFixed(2)}px) rotate(${turn.toFixed(2)}deg) scale(${(scale / stretch).toFixed(4)}, ${(scale * stretch).toFixed(4)})`;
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
    const still = this.#reduced();
    this.element.classList.toggle("is-still", still);
    if (!made) return this.#close(still);
    const w = made.width * rem();
    this.#perch.ledge = made.ledge ? this.#notch.height + made.ledge.offsetTop + 3 : null;
    const h = this.#notch.height + made.element.offsetHeight;
    this.#height = h;
    this.#report({ w, h });
    if (still && (this.#fading || this.#hollow.isClosed)) this.#fade(1);
    this.#hollow.to({ w, h }, still);
  }

  #close(still: boolean): void {
    if (!still || this.#hollow.isClosed || typeof this.element.animate !== "function") return this.#hollow.close(still);
    if (!this.#fading) this.#fade(0).onfinish = () => {
      this.#hollow.close(true);
      this.#fading?.cancel();
      this.#fading = null;
    };
  }

  /** Reduce Motion: the panel comes and goes as one picture. */
  #fade(to: 0 | 1): Animation {
    const from = this.#fading ? getComputedStyle(this.element).opacity : 1 - to;
    this.#fading?.cancel();
    const fade = this.element.animate?.([{ opacity: from }, { opacity: to }], { duration: FADE, fill: to ? "none" : "forwards" });
    this.#fading = to ? null : fade;
    return fade;
  }

  /** Tells the shell how big the hollow is going to be. Clicks outside of it go to whatever lies behind. */
  #report({ w, h }: Size): void {
    const next = { w: Math.max(1, Math.ceil(w)), h: Math.max(1, Math.ceil(h)) };
    if (next.w === this.#reported.w && next.h === this.#reported.h) return;
    this.#reported = next;
    void this.#bridge.resizeCompanion(next.w, next.h);
  }

  #announce(view: View): void {
    const urgent = view === "approval" || view === "question" || view === "heads-up";
    const words = announce(this.#state, view, this.#typesOnly);
    const [say, hush] = urgent ? [this.#urgent, this.#polite] : [this.#polite, this.#urgent];
    if (say.textContent !== words) say.textContent = words;
    if (hush.textContent) hush.textContent = "";
  }

  /** A letter that no field and no button takes. If the shortcut was pressed just now, it is meant for the field to come. */
  #isEarly(e: KeyboardEvent): boolean {
    const { target } = e;
    if (e.key.length !== 1 || e.metaKey || e.ctrlKey || target instanceof HTMLTextAreaElement) return false;
    return !(e.key === " " && target instanceof HTMLButtonElement);
  }

  #key = (e: KeyboardEvent): void => {
    if (this.#typesOnly && this.#isEarly(e)) {
      const now = performance.now();
      this.#early = { text: (now - this.#early.at < EARLY_MS ? this.#early.text : "") + e.key, at: now };
    }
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
