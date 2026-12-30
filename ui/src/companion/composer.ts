import { microphoneButton } from "../shared/microphone.ts";
import { t } from "../shared/words.ts";
import { h } from "./elements.ts";

/** What the field is for at the moment. */
export interface Ask {
  /** Its name for VoiceOver. */
  label: string;
  /** What stands in it while it is empty. */
  hint: string;
  /** On the button that sends it. */
  action: string;
}

export interface Handlers {
  /** With `caretX`, where the next letter comes, or null for an empty field. `byHand`: the keys arrive here. */
  typed(caretX: number | null, byHand: boolean): void;
  send(text: string): void;
  /** The arrow up brings back what they asked last, or wrote and did not send. */
  lastWords(): string;
  press(on: boolean): void;
}

/**
 * The place to type, with the microphone button in it. There is only one, below everything that Tip shows, so words and
 * caret stay where they are when he goes on to something else.
 */
export class Composer {
  readonly element: HTMLFormElement;
  readonly input: HTMLTextAreaElement;
  readonly #on: Handlers;
  readonly #piece: HTMLDivElement;
  readonly #label: HTMLLabelElement;
  readonly #go: HTMLButtonElement;
  readonly #ends: HTMLDivElement;
  readonly #note: HTMLParagraphElement;
  readonly #microphone: ReturnType<typeof microphoneButton>;
  #hears = false;

  constructor(on: Handlers) {
    this.#on = on;
    this.input = h("textarea", { id: "field", class: "piece-input", rows: "1", autocomplete: "off", spellcheck: "true" });
    this.#label = h("label", { class: "sr-only", for: "field" });
    this.#go = h("button", { type: "submit", class: "btn is-primary", hidden: true });
    this.#microphone = microphoneButton(() => this.#on.press(!this.#hears));
    this.#microphone.show(false);
    this.#ends = h("div", { class: "ends" });
    // There from the start, so that VoiceOver reads what comes into it.
    this.#note = h("p", { class: "bar-note quiet", role: "status" });
    this.#piece = h("div", { class: "piece" }, this.#label, this.input, this.#go, this.#microphone.element);
    this.element = h("form", { class: "bar", hidden: true, submit: (e) => { e.preventDefault(); this.#submit(); } },
      this.#note, this.#piece, this.#ends);
    this.input.addEventListener("keydown", this.#key);
    this.input.addEventListener("input", () => this.#changed(true));
  }

  get text(): string {
    return this.input.value.trim();
  }

  get isHearing(): boolean {
    return this.#hears;
  }

  get isFocused(): boolean {
    return document.activeElement === this.input;
  }

  /** `ends` stands beside the field: the way out of whatever Tip is doing. */
  show(ask: Ask, ends: readonly HTMLElement[]): void {
    if (this.element.hidden) {
      this.element.hidden = false;
      // Letters may have come before it had a size.
      this.#grow();
    }
    this.#label.textContent = ask.label;
    this.input.placeholder = ask.hint;
    this.#go.textContent = ask.action;
    // Left alone when nothing changes, so that a button never loses the focus.
    if (ends.length !== this.#ends.childElementCount || ends.some((end, i) => this.#ends.children[i] !== end)) this.#ends.replaceChildren(...ends);
    this.#ends.hidden = ends.every((end) => end.hidden);
  }

  hide(): void {
    this.element.hidden = true;
    this.fill("");
    this.say("");
  }

  /** Whether the microphone listens to them now. */
  hears(on: boolean): void {
    this.#hears = on;
    this.#microphone.show(on);
  }

  /** What macOS wants from them, after they have pressed the microphone button. */
  say(words: string): void {
    if (this.#note.textContent !== words) this.#note.textContent = words;
  }

  /** Puts words into the field as if somebody had typed them, with the caret behind them. */
  fill(text: string): void {
    if (this.input.value === text) return;
    this.input.value = text;
    this.input.setSelectionRange(text.length, text.length);
    this.#changed(false);
  }

  /** A letter that was typed beside the field. */
  type(letter: string): void {
    const { value, selectionStart, selectionEnd } = this.input;
    this.input.value = value.slice(0, selectionStart) + letter + value.slice(selectionEnd);
    this.input.setSelectionRange(selectionStart + letter.length, selectionStart + letter.length);
    this.#changed(true);
  }

  #changed(byHand: boolean): void {
    const { input } = this;
    // An empty field stays on the side of the interface, and the first letter decides after that.
    input.dir = input.value ? "auto" : "";
    this.#go.hidden = !this.text;
    this.#grow();
    const box = input.getBoundingClientRect();
    const along = Math.min(box.width - 20, 12 + input.value.length * 8);
    this.#on.typed(!input.value ? null : getComputedStyle(input).direction === "rtl" ? box.right - along : box.left + along, byHand);
  }

  /** As high as the words in it. From the second line on they get the whole width, and the buttons stand below them. */
  #grow(): void {
    const { input } = this;
    const height = (): number => {
      input.style.height = "auto";
      return input.scrollHeight;
    };
    this.#piece.toggleAttribute("data-tall", false);
    const { lineHeight } = getComputedStyle(input);
    if (input.value && height() > parseFloat(lineHeight) * 2) this.#piece.toggleAttribute("data-tall", true);
    // One more, because the height is told without its fraction. A scroll bar would come for that.
    input.style.height = `${height() + 1}px`;
  }

  readonly #key = (e: KeyboardEvent): void => {
    if (e.key === "ArrowUp" && !this.input.value && !e.isComposing && !e.shiftKey && !e.metaKey && !e.altKey && !e.ctrlKey) {
      const last = this.#on.lastWords();
      if (!last) return;
      e.preventDefault();
      return this.fill(last);
    }
    // Return sends, Shift-Return makes a new line, and Return inside an input method only picks a word.
    if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
    e.preventDefault();
    if (!e.repeat) this.#submit();
  };

  #submit(): void {
    if (this.text) this.#on.send(this.text);
    else this.input.focus();
  }
}

/** For most of what Tip shows. There is not much room beside "Stop" and "Carry on". */
export const change = (): Ask => ({ label: t("Tell me what to change"), hint: t("Tell me…"), action: t("Do it") });
export const next = (): Ask => ({ label: t("What’s next?"), hint: t("What’s next?"), action: t("Do it") });
