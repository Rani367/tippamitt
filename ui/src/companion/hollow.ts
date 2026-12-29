import { Springs } from "../shared/tip/spring.ts";

const f = (n: number): string => n.toFixed(2);
const clamp = (n: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, n));

export interface Size { w: number; h: number }

/**
 * The hollow: a wide arch that hangs from the top edge of the screen. Its shoulders flare into the
 * edge, so it grows out of the notch rather than sitting under it, and its lip sags a little.
 */
export function arch(w: number, h: number, open: number): string {
  const r = w / 2;
  const flare = 11 * open;
  const rx = Math.min(r * 0.8, 10 + 34 * open);
  const ry = Math.min(h * 0.8, 10 + 26 * open);
  const sag = Math.min(7, w * 0.014) * open;
  const lip = h - sag;
  const k = 0.32;
  return (
    `M${f(-r - flare)} 0Q${f(-r)} 0 ${f(-r)} ${f(flare)}L${f(-r)} ${f(lip - ry)}` +
    `C${f(-r)} ${f(lip - ry * k)} ${f(-r + rx * k)} ${f(lip)} ${f(-r + rx)} ${f(lip)}` +
    `Q0 ${f(h + sag)} ${f(r - rx)} ${f(lip)}` +
    `C${f(r - rx * k)} ${f(lip)} ${f(r)} ${f(lip - ry * k)} ${f(r)} ${f(lip - ry)}` +
    `L${f(r)} ${f(flare)}Q${f(r)} 0 ${f(r + flare)} 0Z`
  );
}

/** Springs the hollow between sizes: width first, then height, and the other way round to close. */
export class Hollow {
  /** Runs on every frame that moves, with the size of that frame. */
  onMove: (size: Size) => void = () => {};
  onRest: () => void = () => {};
  readonly #paths: SVGPathElement[];
  readonly #springs: Springs;
  readonly #closed: Size;
  #goal: Size;
  #raf = 0;
  #last = 0;

  constructor(paths: SVGPathElement[], closed: Size) {
    this.#paths = paths;
    this.#closed = closed;
    this.#goal = closed;
    this.#springs = new Springs([closed.w, closed.h]);
    this.#springs.tune(0, 420, 34);
    this.#springs.tune(1, 420, 34);
    this.#draw();
  }

  get size(): Size {
    return { w: this.#springs.value[0]!, h: this.#springs.value[1]! };
  }

  to(goal: Size, still: boolean): void {
    this.#goal = goal;
    if (still || document.hidden) {
      cancelAnimationFrame(this.#raf);
      this.#raf = 0;
      this.#springs.target.set([goal.w, goal.h]);
      this.#springs.settle();
      this.#draw();
      this.onRest();
      return;
    }
    this.#wake();
  }

  close(still: boolean): void {
    this.to(this.#closed, still);
  }

  destroy(): void {
    cancelAnimationFrame(this.#raf);
  }

  #wake(): void {
    if (this.#raf) return;
    this.#last = 0;
    this.#raf = requestAnimationFrame(this.#tick);
  }

  #tick = (now: number): void => {
    const dt = this.#last ? Math.max(0, Math.min(0.05, (now - this.#last) / 1000)) : 1 / 120;
    this.#last = now;
    const { value, target } = this.#springs;
    const from = this.#closed;
    const goal = this.#goal;
    // The second dimension starts once the first is about halfway.
    const opening = goal.w > from.w + 1;
    const wide = opening ? (value[0]! - from.w) / (goal.w - from.w) : 1;
    const tall = (value[1]! - from.h) / Math.max(1, value[1]! - from.h, 60);
    target[0] = opening || tall < 0.55 ? goal.w : target[0]!;
    target[1] = !opening || wide > 0.5 ? goal.h : target[1]!;
    const moving = this.#springs.step(dt, 0.02);
    this.#draw();
    if (moving || target[0] !== goal.w || target[1] !== goal.h) this.#raf = requestAnimationFrame(this.#tick);
    else {
      this.#raf = 0;
      this.onRest();
    }
  };

  #draw(): void {
    const { w, h } = this.size;
    const open = clamp((h - this.#closed.h) / 70, 0, 1);
    const d = arch(Math.max(0, w), Math.max(0, h), open);
    for (const path of this.#paths) path.setAttribute("d", d);
    this.onMove({ w, h });
  }
}
