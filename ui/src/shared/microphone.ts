import { t } from "./words.ts";

/** Filled while he listens, and an outline with a line through it while it is off, so that nobody has to tell colours apart. */
const DRAWING = `
<svg class="mic-icon" viewBox="0 0 20 20" aria-hidden="true">
  <path class="mic-body" d="M10 2.4a2.7 2.7 0 0 1 2.7 2.7v4.4a2.7 2.7 0 0 1-5.4 0V5.1A2.7 2.7 0 0 1 10 2.4Z"/>
  <path d="M4.8 9.4a5.2 5.2 0 0 0 10.4 0M10 14.6v2.8M7.2 17.4h5.6"/>
  <path class="mic-gap" d="M3.4 2.9L17 16.9"/><path class="mic-slash" d="M3.4 2.9L17 16.9"/>
</svg>`.replaceAll(/\n\s*/g, "");

/** The same picture without a button, for places where there is only something to see. */
export function microphoneSign(): { element: HTMLElement; show(on: boolean | null, label?: string): void } {
  const element = document.createElement("span");
  element.className = "mic-sign";
  element.setAttribute("role", "img");
  element.innerHTML = DRAWING;
  return {
    element,
    show(on, label = "") {
      element.hidden = on === null;
      element.toggleAttribute("data-on", on === true);
      element.setAttribute("aria-label", label);
    },
  };
}

/** The one button that turns the microphone on again after somebody has typed. The same at the notch and in the tour. */
export function microphoneButton(onPress: () => void): { element: HTMLButtonElement; show(on: boolean): void } {
  const element = document.createElement("button");
  element.type = "button";
  element.className = "mic";
  // WebKit skips buttons with the Tab key unless they ask for it. See the note in controls/index.tsx.
  element.tabIndex = 0;
  element.innerHTML = DRAWING;
  element.addEventListener("click", onPress);
  return {
    element,
    show(on) {
      element.toggleAttribute("data-on", on);
      element.setAttribute("aria-label", on ? t("Microphone, on") : t("Microphone, off"));
      // VoiceOver reads this after the name, and the pointer shows it.
      element.title = on ? t("Turn it off, and type") : t("Turn it on, and talk to me");
    },
  };
}
