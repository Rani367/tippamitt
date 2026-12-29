import type { Signal } from "./bridge.ts";
import "./voice-text.css";

export interface VoiceTextOptions {
  /** Shown, quietly, until the first word. */
  placeholder?: string;
  /** How many lines stay visible. Older ones slide out at the top. Default 3. */
  lines?: number;
  reducedMotion?: boolean;
}

interface Word { text: string; el: HTMLSpanElement; width: number; peak: number; live: boolean }

/**
 * Anybody's width axis runs from 50 to 150. Quiet words sit a little narrow, loud ones go wide.
 * Text that arrives without a voice is set at PLAIN.
 */
export const NARROW = 84;
export const WIDE = 140;
export const PLAIN = 96;

export function widthFor(level: number): number {
  const l = Math.min(1, Math.max(0, level));
  return NARROW + (WIDE - NARROW) * l ** 0.8;
}

/** Only Anybody has a width axis. Letters that it lacks cannot grow in width, so a loud word gets heavier instead, over the same range. */
export const weightFor = (width: number): number => Math.round(400 + (Math.min(WIDE, Math.max(NARROW, width)) - NARROW) / (WIDE - NARROW) * 500);

const NO_WIDTH = /[\p{Script=Hebrew}\p{Script=Arabic}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Han}\p{Script=Hangul}\p{Script=Cyrillic}\p{Script=Greek}]/u;
const NO_SPACES = /[\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Han}]/u;
const FROM_RIGHT = /[\p{Script=Hebrew}\p{Script=Arabic}]/u;

/** The first letter decides the direction, as `dir="auto"` does. */
export const isFromRight = (text: string): boolean => FROM_RIGHT.test(/\p{L}/u.exec(text)?.[0] ?? "");

let segmenter: Intl.Segmenter | null = null;

/** Words with the space that follows them. Japanese and Chinese have no spaces, so they are cut by the dictionary of the system. */
export function wordsOf(text: string): string[] {
  const out: string[] = [];
  for (const chunk of text.split(/\s+/).filter(Boolean)) {
    if (!NO_SPACES.test(chunk)) {
      out.push(`${chunk} `);
      continue;
    }
    segmenter ??= new Intl.Segmenter("ja", { granularity: "word" });
    const first = out.length;
    for (const { segment, isWordLike } of segmenter.segment(chunk)) {
      // Punctuation stays with the word before it, or it could begin a line.
      if (isWordLike || out.length === first) out.push(segment);
      else out[out.length - 1] += segment;
    }
  }
  return out;
}

/** First index at which two word lists differ. */
export function firstChange(before: readonly string[], after: readonly string[]): number {
  let i = 0;
  while (i < before.length && i < after.length && before[i] === after[i]) i++;
  return i;
}

/**
 * Live speech whose words widen with the person's voice. Each word grows to the loudest moment it was
 * spoken at and keeps that width, so the line is a picture of how it was said and is still in silence.
 *
 * A new word is measured at its widest before it gets a place. It can then grow without ever pushing
 * another word onto the next line.
 */
export class VoiceText {
  readonly element: HTMLElement;
  /** Called when the number of visible lines changed. */
  onLines: ((lines: number) => void) | null = null;
  readonly #flow: HTMLSpanElement;
  readonly #max: number;
  readonly #still: boolean;
  #placeholder: string;
  #words: Word[] = [];
  #rows: HTMLSpanElement[] = [];
  #visible = 0;
  #level = 0;
  /** The words begin at the right. */
  #right = false;
  #raf = 0;

  constructor(element: HTMLElement, options: VoiceTextOptions = {}) {
    this.element = element;
    this.#max = options.lines ?? 3;
    this.#placeholder = options.placeholder ?? "";
    this.#still = options.reducedMotion ?? matchMedia("(prefers-reduced-motion: reduce)").matches;
    element.classList.add("voice-text");
    this.#flow = document.createElement("span");
    this.#flow.className = "voice-text-flow";
    element.replaceChildren(this.#flow);
    this.setText("", "");
  }

  setPlaceholder(text: string): void {
    this.#placeholder = text;
    if (!this.#words.length) this.#empty();
  }

  setText(committed: string, tentative: string): void {
    const sure = wordsOf(committed);
    const all = [...sure, ...wordsOf(tentative)];
    if (!all.length) {
      this.#words = [];
      this.#empty();
      return;
    }
    if (!this.#words.length) this.#flow.replaceChildren();
    const right = isFromRight(all.join(""));
    if (right !== this.#right) {
      // Every place was measured from the other side.
      this.#right = right;
      for (const word of this.#words.splice(0)) word.el.remove();
    }
    this.#flow.dir = right ? "rtl" : "ltr";
    this.element.classList.remove("is-empty");

    const from = firstChange(this.#words.map((w) => w.text), all);
    const old = this.#words.splice(from);
    for (const word of old) word.el.remove();
    this.#rows = this.#rows.filter((row) => row.childElementCount > 0 || (row.remove(), false));

    for (let i = from; i < all.length; i++) {
      // A corrected word keeps the width its first hearing had.
      const width = this.#still ? 100 : (old[i - from]?.peak ?? (this.#level > 0 ? widthFor(this.#level) : PLAIN));
      const el = document.createElement("span");
      el.className = "voice-word";
      el.textContent = all[i]!;
      const word: Word = { text: all[i]!, el, width, peak: width, live: false };
      this.#place(word);
      this.#words.push(word);
    }
    this.#words.forEach((word, i) => {
      word.live = i === this.#words.length - 1;
      word.el.classList.toggle("is-tentative", i >= sure.length);
    });
    this.#scroll();
    this.#wake();
  }

  setSignal(signal: Pick<Signal, "level" | "speaking">): void {
    this.#level = signal.speaking ? signal.level : 0;
    const last = this.#words.at(-1);
    if (this.#still || !last) return;
    const wanted = widthFor(this.#level);
    if (wanted > last.peak) {
      last.peak = wanted;
      this.#wake();
    }
  }

  destroy(): void {
    cancelAnimationFrame(this.#raf);
    this.element.replaceChildren();
  }

  #empty(): void {
    this.#rows = [];
    this.#flow.removeAttribute("dir");
    this.element.classList.add("is-empty");
    this.#flow.textContent = this.#placeholder;
    this.#flow.style.transform = "";
    this.#report(1);
  }

  #place(word: Word): void {
    const limit = this.element.clientWidth;
    let row = this.#rows.at(-1);
    if (!row) row = this.#row();
    row.append(word.el);
    if (limit > 0) {
      // Words before it may still be growing: measure them as they will end up.
      const growing = this.#words.filter((w) => w.width < w.peak && w.el.parentElement === row);
      for (const w of growing) this.#stretch(w, w.peak);
      this.#stretch(word, this.#still ? 100 : WIDE);
      const box = word.el.getBoundingClientRect();
      const all = this.element.getBoundingClientRect();
      const taken = this.#right ? all.right - box.left : box.right - all.left;
      if (taken > limit + 6 && row.childElementCount > 1) this.#row().append(word.el);
      for (const w of growing) this.#stretch(w, w.width);
    }
    this.#stretch(word, word.width);
  }

  #row(): HTMLSpanElement {
    const row = document.createElement("span");
    row.className = "voice-row";
    this.#flow.append(row);
    this.#rows.push(row);
    return row;
  }

  #scroll(): void {
    const over = Math.max(0, this.#rows.length - this.#max);
    const height = this.#rows[0]?.offsetHeight ?? 0;
    this.#flow.style.transform = over ? `translateY(${-over * height}px)` : "";
    this.#rows.forEach((row, i) => row.classList.toggle("is-past", i < over));
    this.#report(Math.min(this.#max, Math.max(1, this.#rows.length)));
  }

  #report(lines: number): void {
    this.element.style.setProperty("--rows", String(lines));
    if (lines === this.#visible) return;
    this.#visible = lines;
    this.onLines?.(lines);
  }

  #stretch(word: Word, width: number): void {
    if (NO_WIDTH.test(word.text)) word.el.style.fontWeight = String(weightFor(width));
    else word.el.style.fontStretch = `${width.toFixed(1)}%`;
  }

  #wake(): void {
    if (this.#raf || document.hidden) return;
    this.#raf = requestAnimationFrame(this.#tick);
  }

  #tick = (): void => {
    this.#raf = 0;
    let moving = false;
    for (const word of this.#words) {
      const gap = word.peak - word.width;
      if (gap < 0.3) continue;
      word.width += gap * 0.22;
      moving = true;
      this.#stretch(word, word.width);
    }
    if (moving) this.#wake();
  };
}
