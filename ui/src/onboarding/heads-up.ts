import { Hollow } from "../companion/hollow.ts";
import { type HeadsUp, START } from "../companion/state.ts";
import { VIEWS } from "../companion/views.ts";
import type { Spot } from "./climb.ts";
import "../shared/controls/controls.css";
import "../companion/companion.css";

export interface Notice {
  /** Where Tip sits in it. */
  seat: Spot;
  close(): void;
}

const TIP = 118;

/** The heads-up of the companion itself, with its own line and Stop button, hung from the top of our window. */
export function openHeadsUp(layer: HTMLElement, over: number, headsUp: HeadsUp, still: boolean, stop: () => void): Notice {
  const rem = (parseFloat(getComputedStyle(document.documentElement).fontSize) || 16) / 16;
  const root = document.createElement("div");
  root.className = "companion practice-notice";
  root.dataset.view = "heads-up";
  root.innerHTML = `<svg class="hollow" aria-hidden="true"><path class="hollow-dark"/></svg><div class="stage"></div>`;
  layer.append(root);
  const state = { ...START, phase: "driving" as const, headsUp };
  const made = VIEWS["heads-up"](state, {
    send: async () => stop(),
    dismiss: () => {}, allow: () => {}, openSettings: () => {}, isOff: () => false, asksMacos: () => false, words: () => "", lastWords: () => "", resized: () => {}, reduced: () => still,
  });
  const width = made.width * rem;
  // Above the practice window, but never past the edge of ours.
  const middle = Math.max(width / 2 + 14, Math.min(layer.clientWidth - width / 2 - 14, over));
  root.style.cssText = `--notch: 0px; left: ${middle}px`;
  made.element.style.width = `${width}px`;
  root.querySelector(".stage")!.append(made.element);
  made.update?.(state);
  const hollow = new Hollow([...root.querySelectorAll<SVGPathElement>(".hollow path")], { w: 150, h: 0 });
  hollow.to({ w: width, h: made.element.offsetHeight }, still);
  if (!still) made.element.animate?.([{ opacity: 0 }, { opacity: 1 }], { duration: 120, delay: 150, fill: "backwards" });
  const size = TIP * rem;
  let open = true;
  return {
    seat: { x: middle - width / 2 + 4 + size / 2, feet: made.element.offsetHeight - 3, size },
    close() {
      if (!open) return;
      open = false;
      made.element.inert = true;
      made.element.style.opacity = "0";
      const end = (): void => { hollow.destroy(); made.destroy?.(); root.remove(); };
      hollow.onRest = end;
      hollow.close(still);
      // Also when frames are not running.
      setTimeout(end, 900);
    },
  };
}
