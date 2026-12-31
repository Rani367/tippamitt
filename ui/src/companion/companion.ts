import { allowed } from "../onboarding/permission.ts";
import type { Bridge, Notch, Permissions, Settings, Signal, UiCommand, UiEvent } from "../shared/bridge.ts";
import { MITT } from "../shared/mitt-picture.ts";
import { openStage } from "../shared/tip/figure.ts";
import { Tip, type TipPhase } from "../shared/tip/index.ts";
import { t } from "../shared/words.ts";
import { Composer } from "./composer.ts";
import { arch, Hollow, type Size } from "./hollow.ts";
import { BOX, LEANS, Perch } from "./perch.ts";
import { BETWEEN_STEPS_MS, reduce, START, type State, type View, viewOf } from "./state.ts";
import { announce, APART, type Exit, EXIT_GAP, type Made, type Panel, VIEWS } from "./views.ts";
import "../shared/base.css";
import "../shared/controls/controls.css";
import "./companion.css";

/** The size that Tip is drawn at, in points at normal text size. It grows with the text. Each view says how large he is in it. */
const TIP = 84;
/** The room on each side of the notch, for Tip on the left and the way out on the right. */
const WING = 56;
/** Room under the hollow for its shadow and for the feet and tail that hang over its lip. */
const MARGIN = 30;
/** How far feet and tail reach over the lip, as a share of Tip's size. */
const HANG = 0.4;
/** How far he sinks into whatever he sits on. */
const SINKS = 3;
/** Reduce Motion: everything fades in this many milliseconds. */
const FADE = 120;

const FONTS = ['640 24px "Anybody Variable"', '400 16px "Atkinson Hyperlegible Next Variable"'];
/** These need everything that Tip can hold or cast in here. */
const REHEARSED: TipPhase[] = ["thinking", "driving", "asking"];

/** Whoever types leaves the field without a word. How long after the last key he goes home by himself. */
const LEAVES = {
  /** They are in another app, and the field is empty. */
  elsewhere: 1_000,
  empty: 90_000,
  /** There are words in the field. The arrow brings them back later. */
  draft: 5 * 60_000,
};
/** Letters that are typed so shortly before the field is there are meant for it. */
const EARLY_MS = 1_000;
/** Whoever deletes everything often only begins anew. After this time without a letter all is as it was before the first one. */
const ERASED = { listening: 600, working: 3_000 };

/** How the field comes out while he works, and goes in again. */
const TURNS = {
  /** A pointer that only passes by on its way to the menus or a tab changes nothing. */
  rests: 160,
  leaves: 500,
  /** A hand that was put aside must not hide the page for as long as the work takes. */
  forgotten: 8_000,
};

const clamp = (n: number): number => Math.min(1, Math.max(0, n));

const POSE: Record<View, TipPhase> = {
  hidden: "resting", listening: "listening", writing: "reading", thinking: "thinking", driving: "driving", "heads-up": "ready", approval: "asking", question: "asking", yielded: "yielded", lesson: "driving", learning: "yielded", waiting: "ready", done: "done", stuck: "stuck",
};

/** Whether somebody is at the field, and whether there are words in it. */
interface Field { keyboard: boolean; words: boolean }
const isWritten = ({ keyboard, words }: Field): boolean => keyboard && words;

/** With these he goes on by himself. */
const GOES_ON: ReadonlySet<UiCommand["type"]> = new Set(["resume", "approve", "decline", "do_it_for_me"]);

/** Whatever Tip shows here is over, so he has time for the next request. */
const READS: ReadonlySet<View> = new Set(["done", "stuck", "waiting"]);

/** Tip is out on the desktop, and one of his mitts keeps his place. */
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
  readonly #paw: HTMLImageElement;
  readonly #exit: HTMLButtonElement;
  readonly #polite: HTMLDivElement;
  readonly #urgent: HTMLDivElement;
  readonly #tip: Tip;
  readonly #composer: Composer;
  readonly #off: (() => void)[] = [];
  readonly #abort = new AbortController();
  #state: State = START;
  #view: View = "hidden";
  #made: Made | null = null;
  #dismissed = false;
  #reported: Size = { w: 0, h: 0 };
  /** What Tip is going to do once he leans out. */
  #next: TipPhase | null = null;
  /** He has come for the first time, and waves once he can be seen. */
  #waves = false;
  #fading: Animation | null = null;
  #queued = false;
  #askId = "";
  /** The person has typed what they asked for last. */
  #turnedOff = false;
  #permissions: Permissions | null = null;
  /** They have pressed the microphone button, and macOS has the last word. */
  #wantsMicrophone = false;
  /** What Rust knows about the field. */
  #field: Field = { keyboard: false, words: false };
  #telling = 0;
  /** He listened until the first letter came, or the button was pressed. */
  #hasListened = false;
  #reads = false;
  #last = "";
  /** The field has done its work, even if the next one is wanted before anything was drawn. */
  #isOver = false;
  /** When the last letter came while there was no field yet. */
  #early = -Infinity;
  /** Their keys arrive here, as far as anybody has said. */
  #hasKeyboard = false;
  #leaving = 0;
  /** How high the field is, with what stands around it. */
  #bar = 0;
  #between = 0;
  /** What the button beside the notch does now. */
  #way: Exit | null = null;
  /** The pointer rests on the hollow. */
  #isPointedAt = false;
  #pointing = 0;
  /** The keyboard has come to the hollow while the field was in. */
  #isReached = false;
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
      <div class="room"><div class="stage"><button type="button" class="exit" tabindex="0" hidden></button></div></div>
      <img class="paw" src="${MITT}" alt="" draggable="false">
      <div class="seat"><div class="sprout"></div></div>
      <div class="sr-only" role="status"></div>
      <div class="sr-only" role="alert"></div>`;
    const pick = <T extends Element>(selector: string): T => this.element.querySelector<T>(selector)!;
    this.#room = pick(".room");
    this.#stage = pick(".stage");
    this.#seat = pick(".seat");
    this.#sprout = pick(".sprout");
    this.#paw = pick(".paw");
    this.#exit = pick(".exit");
    this.#exit.addEventListener("click", () => this.#way?.press());
    this.#polite = pick('[role="status"]');
    this.#urgent = pick('[role="alert"]');
    root.append(this.element);

    this.#composer = new Composer({
      typed: (caretX, byHand) => {
        this.#hasKeyboard ||= byHand;
        const box = this.element.getBoundingClientRect();
        this.#tip.lookAt(caretX === null ? null : { x: caretX, y: box.top + this.#hollow.size.h - 20 });
        this.#follow();
        this.#leaveLater();
        this.#made?.update?.(this.#state);
        this.#layout();
      },
      send: (text) => this.#send(text),
      lastWords: () => this.#last,
      press: (on) => this.#press(on),
    });
    this.#stage.append(this.#composer.element);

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
      this.#hang({ w, h });
      const now = size * this.#perch.scale, left = -w / 2 + 3 * scale;
      // Where the strip is lower than he is, he keeps his head, and his feet hang over the lip.
      const top = Math.max(1, Math.min(h, this.#perch.y) - now + 1);
      this.#seatTip({ w, h }, left - (size - now) / 2, top - (size - now), size);
    };
    this.#hollow.onRest = () => {
      this.#room.style.clipPath = "";
      if (this.#view === "hidden") this.#report({ w: this.#notch.width, h: this.#notch.height });
    };
    this.#hollow.close(true);

    this.#off.push(bridge.onEvent(this.#receive), bridge.onSignal(this.#hear), bridge.onSettings(this.#choose), bridge.onPermissions(this.#allow), bridge.onHover(this.#point));
    const { signal } = this.#abort;
    if (!this.#passive) {
      document.addEventListener("keydown", this.#key, { signal });
      for (const [type, has] of [["focus", true], ["blur", false]] as const) {
        addEventListener(type, () => {
          this.#hasKeyboard = has;
          this.#reach(has);
          this.#follow();
          this.#leaveLater();
        }, { signal });
        this.#composer.input.addEventListener(type, () => this.#follow(), { signal });
      }
      this.#composer.element.addEventListener("focusin", () => this.#reach(this.#hasKeyboard), { signal });
      this.element.addEventListener("pointerdown", this.#touch, { signal });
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
    this.element.toggleAttribute("data-flat", !this.#notch.height);
    // The answers of a long card must never lie below the edge of the display.
    this.element.style.setProperty("--room", `${screen.height - this.#notch.height - MARGIN}px`);
  }

  /**
   * Everything that the first opening needs is fetched, decoded and drawn once right after the page has loaded, while
   * nothing is on screen. After that it costs nothing.
   */
  async #rehearse(): Promise<void> {
    const gone = (): boolean => this.#abort.signal.aborted;
    void this.#paw.decode?.().catch(() => {});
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
    clearTimeout(this.#telling);
    clearTimeout(this.#pointing);
    this.#made?.destroy?.();
    this.#hollow.destroy();
    this.#tip.destroy();
    this.element.remove();
  }

  readonly #panel: Panel = {
    send: (command) => {
      if (GOES_ON.has(command.type)) this.#dropWords();
      const sent = this.#bridge.send(command);
      // A card keeps its question open when the answer is lost. Everything else says so in its own panel.
      if (command.type !== "approve" && command.type !== "decline") sent.catch(this.#lost);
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
    isOff: () => this.#isOff,
    asksMacos: () => this.#wantsMicrophone,
    words: () => this.#composer.text,
    lastWords: () => this.#last,
    resized: () => this.#layout(),
    focusExit: () => this.#exit.focus(),
    reduced: () => this.#reduced(),
  };

  /** No microphone opens before somebody presses its button. macOS may not let us have it, and that is no problem of theirs. */
  get #isOff(): boolean {
    return this.#turnedOff || (this.#permissions !== null && !allowed(this.#permissions.microphone));
  }

  /** Somebody is typing, or did a moment ago. */
  get #isWritten(): boolean {
    return isWritten(this.#field);
  }

  /** While he works the field stays in, so that he hides as little as he can. */
  get #isFolded(): boolean {
    return this.#made?.folds === true && !this.#isPointedAt && !this.#isReached && !this.#wantsMicrophone && !this.#composer.text;
  }

  /** The pointer has come to the hollow, or has left it. Rust says so, because WebKit does not while another app has the keyboard. */
  #point = (isOver: boolean): void => {
    clearTimeout(this.#pointing);
    const turn = (on: boolean): void => {
      this.#isPointedAt = on;
      if (on && !this.#passive) this.#pointing = window.setTimeout(() => turn(false), TURNS.forgotten);
      this.#layout();
    };
    if (isOver !== this.#isPointedAt) this.#pointing = window.setTimeout(() => turn(isOver), isOver ? TURNS.rests : TURNS.leaves);
    // Only a slip over the edge. It can still be forgotten there.
    else if (isOver && !this.#passive) this.#pointing = window.setTimeout(() => turn(false), TURNS.forgotten);
  };

  /** The keyboard has come to the hollow, or has left it. */
  #reach(on: boolean): void {
    if (on === this.#isReached || (on && !this.#made?.folds)) return;
    this.#isReached = on;
    this.#layout();
  }

  /** While he works, a click beside the buttons is for the field, whether the pointer has brought it out already or not. */
  #touch = (e: Event): void => {
    if (!this.#made?.folds || (e.target as Element).closest("button, textarea")) return;
    e.preventDefault();
    this.#hasKeyboard = true;
    this.#composer.input.focus({ preventScroll: true });
    this.#reach(true);
  };

  #choose = ({ microphone_off }: Settings): void => {
    if (microphone_off === this.#turnedOff) return;
    this.#turnedOff = microphone_off;
    this.#draw();
  };

  #allow = (permissions: Permissions): void => {
    const before = this.#permissions?.microphone;
    this.#permissions = permissions;
    // They have answered, one way or the other.
    if (before !== undefined && before !== permissions.microphone) this.#wantsMicrophone = false;
    this.#draw();
  };

  /** The microphone button. */
  #press(on: boolean): void {
    // Rust says the same in a moment.
    this.#turnedOff = !on;
    this.#hasListened = !on;
    if (on) {
      // They would rather say it. The arrow up brings it back.
      this.#putAside();
      this.#wantsMicrophone = this.#permissions !== null && !allowed(this.#permissions.microphone);
    } else this.#composer.input.focus({ preventScroll: true });
    this.#panel.send({ type: "microphone", on }).catch(() => {});
    this.#leaveLater();
    this.#draw();
  }

  #send(text: string): void {
    this.#last = text;
    // Only the button of the microphone turns it on again. Rust says the same in a moment.
    this.#turnedOff = true;
    const { question } = this.#state;
    // It is on its way, and nobody has to be told that the field is empty now.
    this.#field = { keyboard: this.#field.keyboard, words: false };
    this.#composer.fill("");
    void this.#panel.send(question ? { type: "answer", id: question.id, text } : { type: "submit", text }).catch(() => {});
    this.#draw();
  }

  /** Nobody has to write it again. */
  #putAside(): void {
    if (this.#composer.text) this.#last = this.#composer.text;
    this.#field = { keyboard: this.#field.keyboard, words: false };
    this.#composer.fill("");
  }

  /** They let Tip go on without what they have written, and he may need the keyboard. */
  #dropWords(): void {
    const { keyboard, words } = this.#field;
    if (this.#composer.text) this.#last = this.#composer.text;
    this.#composer.fill("");
    if (words) this.#tell({ keyboard, words: false });
  }

  /**
   * Tells Rust what goes on in the field. The first letter closes the microphone at once. That the letters are gone, or
   * whoever wrote them, is told a moment later, because they may only begin anew or come right back.
   */
  #follow(): void {
    if (this.#view === "hidden") return;
    const now: Field = { keyboard: this.#passive || (this.#hasKeyboard && this.#composer.isFocused), words: this.#composer.text !== "" };
    clearTimeout(this.#telling);
    if (now.keyboard === this.#field.keyboard && now.words === this.#field.words) return;
    if (!this.#isWritten || isWritten(now)) return this.#tell(now);
    const after = !now.keyboard ? LEAVES.elsewhere : this.#hasListened ? ERASED.listening : ERASED.working;
    this.#telling = window.setTimeout(() => this.#tell(now), after);
  }

  #tell(now: Field): void {
    clearTimeout(this.#telling);
    const wrote = this.#isWritten;
    this.#field = now;
    if (!wrote && this.#isWritten) this.#hasListened = this.#composer.isHearing;
    this.#panel.send({ type: "field", has_keyboard: now.keyboard, has_words: now.words }).catch(() => {});
    if (wrote !== this.#isWritten) this.#draw();
  }

  /** Nobody stands at the field any more, and an open one keeps everything else waiting. */
  #leaveLater(): void {
    clearTimeout(this.#leaving);
    if (this.#view !== "writing" || this.#passive) return;
    // Whoever is with macOS because of the microphone comes back.
    const isHere = this.#hasKeyboard || this.#wantsMicrophone;
    const after = this.#composer.text ? LEAVES.draft : isHere ? LEAVES.empty : LEAVES.elsewhere;
    this.#leaving = window.setTimeout(() => void this.#panel.send({ type: "stop_listening" }).catch(() => {}), after);
  }

  /** Several events often arrive together. They are folded at once and drawn once. */
  #receive = (event: UiEvent): void => {
    const before = this.#state;
    this.#state = reduce(before, event);
    this.#pauseBetweenSteps();
    if (event.type === "phase" && event.phase !== before.phase) this.#dismissed = false;
    if (event.type === "phase" && event.phase !== "listening") this.#isOver = this.#view === "writing";
    // Rust has forgotten the field, even if the next one is wanted before anything was drawn.
    if (event.type === "phase" && event.phase === "resting" && this.#view !== "hidden") this.#putAside();
    if (event.type === "landed") this.#pat();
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

  /** The mitt that keeps his place pats along with the one on the desktop. */
  #pat(): void {
    if (this.#reduced()) return;
    this.#paw.animate?.([{ scale: "1" }, { scale: "0.8", offset: 0.35 }, { scale: "1" }], { duration: 260, easing: "ease-out" });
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
    const view = this.#dismissed ? "hidden" : viewOf(state, this.#isOff || this.#isWritten);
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
    const made = this.#made;
    if (made) {
      this.#composer.show(made.ask(state), made.ends ?? []);
      this.#showExit(made.exit(state));
      // About to open counts as well: whoever is asked to wait for a moment is about to be heard.
      this.#composer.hears(view === "listening" || (state.microphone && !state.forName));
      this.#composer.say(this.#wantsMicrophone ? this.#wayToMicrophone() : "");
    }
    this.#readAlong(view);
    this.#announce(view);
    this.#layout();
    if (!fresh || !made || this.#passive) return;
    // Whoever is typing goes on, whatever comes.
    if (made.takesKeys || this.#isWritten) this.#composer.input.focus({ preventScroll: true });
    else made.focus?.focus({ preventScroll: true });
    this.#follow();
  }

  #showExit(exit: Exit | null): void {
    this.#way = exit;
    this.#exit.hidden = !exit;
    if (!exit) return;
    if (this.#exit.textContent !== exit.label) this.#exit.textContent = exit.label;
    if (exit.stops) this.#exit.setAttribute("aria-keyshortcuts", "Escape");
    else this.#exit.removeAttribute("aria-keyshortcuts");
  }

  /** Below a result he reads what they write next. */
  #readAlong(view: View): void {
    const reads = this.#isWritten && READS.has(view);
    if (reads === this.#reads) return;
    this.#reads = reads;
    if (READS.has(view)) this.#next = reads ? "reading" : "resting";
    this.#hollow.wake();
  }

  /** The one thing that stands between them and the microphone. */
  #wayToMicrophone(): string {
    return this.#permissions?.microphone === "denied"
      ? t("Turn on Tippamitt there, under “{pane}”, and I’ll listen.", { pane: t("Microphone") })
      : t("Your Mac is asking you now, in a small window. Say yes there, and I’ll listen.");
  }

  #show(view: View): void {
    const from = this.#view;
    if (view !== "writing") this.#hasListened = false;
    if (view === "hidden") {
      // Sent away with words in the field.
      this.#putAside();
      this.#composer.hide();
      this.#showExit(null);
      this.#wantsMicrophone = false;
      if (this.#field.keyboard) this.#tell({ keyboard: false, words: false });
    } else if (from === "hidden" && performance.now() - this.#early >= EARLY_MS) this.#composer.fill("");
    this.#view = view;
    // The shortcut has brought the field, and the keyboard with it.
    if (view === "writing") this.#hasKeyboard = true;
    this.#leaveLater();
    this.element.dataset.view = view;
    const old = this.#made;
    const wasFolding = old?.folds;
    this.#made = view === "hidden" ? null : VIEWS[view](this.#state, this.#panel);
    if (old) {
      old.destroy?.();
      old.element.inert = true;
      old.element.removeAttribute("role");
      this.#leave(old.element);
    }
    if (this.#made) {
      // Work begins folded, wherever the pointer and the keyboard were left.
      if (!this.#made.folds || !wasFolding) {
        clearTimeout(this.#pointing);
        this.#isPointedAt = this.#isReached = false;
      }
      // Words are laid out as they come, so they need their room before the first one.
      this.#made.element.style.width = `${this.#made.width * rem()}px`;
      for (const part of [this.#made.element, this.#composer.element]) part.style.setProperty("--seat", `${(this.#made.tip + APART) * rem()}px`);
      this.#stage.prepend(this.#made.element);
      this.#enter(this.#made.element, from === "hidden");
      if (from === "hidden") for (const part of [this.#composer.element, this.#exit]) this.#enter(part, true);
      this.#perch.size = this.#made.tip / TIP;
    }

    this.#tip.lookAt(null);
    // While Tip works on the desktop the hollow is empty, and one of his mitts keeps his place.
    this.#perch.mode = view === "hidden" ? "in" : isOut(view) ? "away" : "out";
    // Tip only claps for a result it has checked, and whoever waves does not clap.
    this.#waves = view === "done" && this.#state.waves;
    this.#next = this.#waves || (view === "done" && !this.#state.finished?.verified) ? "resting" : POSE[view];
    if (this.#perch.hidden && view !== "hidden") this.#tip.setPhase("resting");
  }

  /** Puts Tip where he is in this frame: behind the rim, on it, or on the way to the desktop and back. */
  #seatTip({ w, h }: Size, left: number, top: number, size: number): void {
    const { rise, speed, gone, hidden } = this.#perch;
    const now = size * this.#perch.scale;
    this.#tip.setHidden(hidden);
    this.#sprout.style.opacity = hidden ? "0" : gone > 0 ? clamp((0.95 - gone) / 0.4).toFixed(3) : "";
    if (hidden) return;
    // Over the rim he comes as he is, and only then gets to what he is here for.
    if (this.#next && rise > LEANS) {
      this.#tip.setPhase(this.#next);
      this.#next = null;
      if (this.#waves) void this.#tip.play("wave", { side: "left" });
      this.#waves = false;
    }
    this.#seat.style.transform = `translate(${left.toFixed(2)}px, ${top.toFixed(2)}px)`;
    // The rim hides what is still inside, along its own curve. Feet and tail swing over it last.
    const over = clamp((rise + 0.4) / 0.4);
    const more = HANG * now * over;
    const rim = this.#perch.ledge === null
      ? `path("${arch(w + 2 * more, h + more, 1, -left, -top)}")`
      : `inset(-100% -100% ${(-more).toFixed(2)}px -100%)`;
    this.#seat.style.clipPath = over === 1 ? "" : rim;
    const stretch = 1 + Math.max(-0.07, Math.min(0.07, speed * 0.007));
    const x = -0.45 * gone * now;
    const y = (0.8 * gone * gone - 0.32 * Math.sin(Math.min(1, gone) * Math.PI)) * now;
    const turn = -5 * clamp(-rise) - 13 * gone;
    const scale = (1 - 0.38 * gone) * this.#perch.scale;
    this.#sprout.style.transform = `translate(${x.toFixed(2)}px, ${(y - (rise / BOX) * now).toFixed(2)}px) rotate(${turn.toFixed(2)}deg) scale(${(scale / stretch).toFixed(4)}, ${(scale * stretch).toFixed(4)})`;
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

  /** How wide the hollow is, with the same room on both sides of the notch for the way out. */
  #width({ width: own, isStrip }: Made): number {
    const { width, height } = this.#notch;
    const aside = this.#way ? this.#exit.offsetWidth + 2 * EXIT_GAP * rem() : 0;
    // Where there is no notch the way out takes its place from the words.
    this.element.style.setProperty("--aside", `${height ? 0 : aside}px`);
    const beside = height ? width + 2 * Math.max(WING * rem(), aside) : 0;
    return isStrip && height ? beside : Math.max(own * rem(), beside);
  }

  #layout(): void {
    const made = this.#made;
    const still = this.#reduced();
    this.element.classList.toggle("is-still", still);
    if (!made) return this.#close(still);
    const isFolded = this.#isFolded;
    this.element.toggleAttribute("data-folded", isFolded);
    const w = this.#width(made);
    for (const part of [made.element, this.#composer.element]) part.style.width = `${w}px`;
    this.element.style.setProperty("--head", `${Math.max(0, made.tip * rem() - SINKS - this.#notch.height)}px`);
    this.#perch.ledge = made.ledge && !isFolded ? this.#notch.height + made.ledge.offsetTop + SINKS : null;
    this.#bar = isFolded ? 0 : this.#composer.element.offsetHeight;
    this.element.style.setProperty("--bar", `${this.#bar}px`);
    const h = this.#notch.height + made.element.offsetHeight + this.#bar;
    this.#report({ w, h });
    if (still && (this.#fading || this.#hollow.isClosed)) this.#fade(1);
    this.#hang(this.#hollow.size);
    this.#hollow.to({ w, h }, still);
  }

  /**
   * Words and field hang on the edges of the hollow, so that they move in one piece when it grows. The way out hangs on
   * the notch: whoever aims at it hits it, whatever the hollow does meanwhile.
   */
  #hang({ w, h }: Size): void {
    const words = this.#made?.element;
    if (!words) return;
    // The words begin where the eye does, and what is not there yet comes in on the other side.
    const from = document.documentElement.dir === "rtl" ? w / 2 - parseFloat(words.style.width) : -w / 2;
    words.style.transform = `translateX(${from.toFixed(2)}px)`;
    this.#composer.element.style.transform = `translate(${from.toFixed(2)}px, ${(h - this.#notch.height - this.#bar).toFixed(2)}px)`;
    const { width, height } = this.#notch, gap = EXIT_GAP * rem();
    this.#exit.style.transform = height ? `translateX(${width / 2 + gap}px)` : `translateX(calc(${(w / 2 - gap).toFixed(2)}px - 100%))`;
    this.#paw.style.transform = `translateX(${(-w / 2).toFixed(2)}px)`;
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
    const words = announce(this.#state, view, this.#isOff, this.#hasListened);
    const [say, hush] = urgent ? [this.#urgent, this.#polite] : [this.#polite, this.#urgent];
    if (say.textContent !== words) say.textContent = words;
    if (hush.textContent) hush.textContent = "";
  }

  /** A letter that no field and no button takes. There is only one place that it can be meant for. */
  #isForField(e: KeyboardEvent): boolean {
    const { target } = e;
    if (e.key.length !== 1 || e.metaKey || e.ctrlKey || e.isComposing || target === this.#composer.input) return false;
    return !(e.key === " " && target instanceof HTMLButtonElement);
  }

  /** Also before the field is there, if the shortcut was pressed just now. */
  #typeBeside(letter: string): void {
    if (this.#view !== "hidden") this.#composer.input.focus({ preventScroll: true });
    else {
      if (performance.now() - this.#early >= EARLY_MS) this.#composer.fill("");
      this.#early = performance.now();
    }
    this.#composer.type(letter);
  }

  #key = (e: KeyboardEvent): void => {
    // Whatever macOS has said, their keys do arrive.
    this.#hasKeyboard = true;
    if (this.#isForField(e)) {
      e.preventDefault();
      this.#typeBeside(e.key);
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
