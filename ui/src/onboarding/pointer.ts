// The very mitt that will be on the desktop, so that the person knows it when it comes.
import mittUrl from "../../../assets/tip/export/pointer/mitt@2x.png?url";
import patUrl from "../../../assets/tip/export/pointer/mitt-pat@2x.png?url";
import { tell } from "./moments.ts";

/** Thrown inside a script that was interrupted. */
export class Interrupted extends Error {}

export interface Spot { x: number; y: number }

/** A bend to one side of the straight line, so that the mitt glides and does not slide. */
export function curve(from: Spot, to: Spot, t: number): Spot {
  const s = t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const bend = Math.min(60, Math.hypot(dx, dy) * 0.18) * Math.sin(Math.PI * s);
  const far = Math.hypot(dx, dy) || 1;
  // Always bend upwards.
  const sign = dx >= 0 ? -1 : 1;
  return { x: from.x + dx * s - (dy / far) * bend * sign, y: from.y + dy * s + (dx / far) * bend * sign };
}

/**
 * Tip's mitt as the pointer of the practice window. As on the desktop: it glides there, the outline
 * snaps to the real control, a label says what is next, and one pat marks the click.
 */
export class Pointer {
  readonly #layer: HTMLElement;
  readonly #mitt: HTMLDivElement;
  readonly #outline: HTMLDivElement;
  readonly #label: HTMLDivElement;
  readonly #still: boolean;
  #at: Spot = { x: 0, y: 0 };
  #run = 0;
  #waiting = new Set<() => void>();

  constructor(layer: HTMLElement, still: boolean) {
    this.#layer = layer;
    this.#still = still;
    const box = document.createElement("div");
    box.className = "point";
    box.setAttribute("aria-hidden", "true");
    box.innerHTML = `<div class="point-outline"></div><div class="point-label"></div><div class="point-mitt"><img src="${mittUrl}" alt=""><img src="${patUrl}" alt=""></div>`;
    layer.append(box);
    this.#mitt = box.querySelector<HTMLDivElement>(".point-mitt")!;
    this.#outline = box.querySelector<HTMLDivElement>(".point-outline")!;
    this.#label = box.querySelector<HTMLDivElement>(".point-label")!;
  }

  destroy(): void {
    this.stop();
    this.#mitt.parentElement?.remove();
  }

  /** Starts a script. Its number stops being valid when anything interrupts it. */
  begin(): number {
    this.stop();
    return this.#run;
  }

  /** Shows the mitt at a place in the window. */
  appear(at: Spot): void {
    const box = this.#layer.getBoundingClientRect();
    this.#move({ x: at.x - box.left, y: at.y - box.top });
    this.#mitt.classList.add("is-on");
  }

  /** Lets go at once: nothing moves after this, and the mitt is gone within 120 ms. */
  stop(): void {
    this.#run++;
    for (const wake of [...this.#waiting]) wake();
    this.#mitt.classList.remove("is-on", "is-down");
    this.#outline.classList.remove("is-on");
    this.#label.classList.remove("is-on");
  }

  async wait(run: number, ms: number): Promise<void> {
    await new Promise<void>((resolve) => {
      const end = (): void => { clearTimeout(timer); this.#waiting.delete(end); resolve(); };
      const timer = setTimeout(end, ms);
      this.#waiting.add(end);
    });
    if (run !== this.#run) throw new Interrupted();
  }

  /** Glides to a control and says what will happen there. */
  async to(run: number, target: Element, label: string, carry?: HTMLElement): Promise<void> {
    if (run !== this.#run) throw new Interrupted();
    // With large text the practice window scrolls. What the mitt does must be in view.
    target.scrollIntoView?.({ block: "nearest" });
    const layer = this.#layer.getBoundingClientRect();
    const box = target.getBoundingClientRect();
    const goal = { x: box.left - layer.left + Math.min(box.width * 0.5, 90), y: box.top - layer.top + Math.min(box.height * 0.6, 40) };
    this.#outline.classList.remove("is-on");
    this.#label.classList.remove("is-on");
    const from = { ...this.#at };
    if (this.#still) {
      this.#move(goal);
      if (carry) carry.style.transform = "";
    } else await this.#glide(run, from, goal, carry);
    this.#outline.style.width = `${box.width + 8}px`;
    this.#outline.style.height = `${box.height + 8}px`;
    this.#outline.style.transform = `translate(${box.left - layer.left - 4}px, ${box.top - layer.top - 4}px)`;
    this.#outline.classList.add("is-on");
    this.#label.textContent = label;
    const left = Math.min(goal.x + 42, this.#layer.clientWidth - this.#label.offsetWidth - 8);
    this.#label.style.transform = `translate(${Math.max(8, left)}px, ${goal.y + 32}px)`;
    this.#label.classList.add("is-on");
    await this.wait(run, 620);
  }

  /** One pat on the real click. */
  async pat(run: number): Promise<void> {
    this.#mitt.classList.add("is-down");
    tell({ type: "practice", what: "step" });
    await this.wait(run, 90);
    this.#mitt.classList.remove("is-down");
    await this.wait(run, 130);
  }

  #glide(run: number, from: Spot, goal: Spot, carry?: HTMLElement): Promise<void> {
    const length = Math.min(900, 340 + Math.hypot(goal.x - from.x, goal.y - from.y) * 0.8);
    return new Promise((resolve, reject) => {
      let start = 0;
      const tick = (now: number): void => {
        if (run !== this.#run) return reject(new Interrupted());
        start ||= now;
        const t = Math.min(1, (now - start) / length);
        this.#move(curve(from, goal, t));
        if (carry) carry.style.transform = `translate(${(this.#at.x - from.x).toFixed(1)}px, ${(this.#at.y - from.y).toFixed(1)}px)`;
        if (t < 1) requestAnimationFrame(tick);
        else resolve();
      };
      requestAnimationFrame(tick);
    });
  }

  #move(to: Spot): void {
    this.#at = to;
    this.#mitt.style.transform = `translate(${to.x.toFixed(1)}px, ${to.y.toFixed(1)}px)`;
  }
}
