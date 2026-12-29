import { Hollow } from "../companion/hollow.ts";
import { START } from "../companion/state.ts";
import { VIEWS } from "../companion/views.ts";
import type { Approval } from "../shared/bridge.ts";
import type { Spot } from "./climb.ts";
import "../shared/controls/controls.css";
import "../companion/companion.css";

export interface Card {
  /** Where Tip sits on the card. */
  seat: Spot;
  close(): void;
}

const TIP = 118;
/** As wide as the approval in the companion. */
const WIDTH = 460;

/** The approval panel itself, with its own words, delay and buttons, hung from the top of our window. */
export function openCard(layer: HTMLElement, over: number, approval: Approval, still: boolean, answer: (yes: boolean) => void): Card {
  const rem = (parseFloat(getComputedStyle(document.documentElement).fontSize) || 16) / 16;
  // Above the practice window, but never past the edge of ours.
  const room = (WIDTH * rem) / 2 + 14;
  const middle = Math.max(room, Math.min(layer.clientWidth - room, over));
  const root = document.createElement("div");
  root.className = "companion practice-card";
  root.dataset.view = "approval";
  root.style.cssText = `--notch: 0px; --room: ${layer.clientHeight - 14}px; left: ${middle}px`;
  root.innerHTML = `<svg class="hollow" aria-hidden="true"><path class="hollow-dark"/><path class="hollow-amber"/></svg><div class="stage"></div>`;
  layer.append(root);
  let open = true;
  const done = (yes: boolean): void => { if (open) answer(yes); };
  const state = { ...START, phase: "asking" as const, approval };
  const made = VIEWS.approval(state, {
    send: async (command) => done(command.type === "approve"),
    dismiss: () => {}, allow: () => {}, openSettings: () => {}, typed: () => {}, resized: () => {}, reduced: () => still,
  });
  made.element.style.width = `${made.width * rem}px`;
  root.querySelector(".stage")!.append(made.element);
  root.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.isComposing) return;
    e.preventDefault();
    done(false);
  });
  made.update?.(state);
  const hollow = new Hollow([...root.querySelectorAll<SVGPathElement>(".hollow path")], { w: 150, h: 0 });
  hollow.to({ w: made.width * rem, h: made.element.offsetHeight }, still);
  if (!still) made.element.animate?.([{ opacity: 0 }, { opacity: 1 }], { duration: 120, delay: 150, fill: "backwards" });
  made.focus?.focus({ preventScroll: true });
  const size = TIP * rem;
  return {
    seat: { x: middle - (made.width * rem) / 2 + 4 + size / 2, feet: (made.ledge?.offsetTop ?? 0) + 3, size, front: true },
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
