import { Springs } from "../shared/tip/spring.ts";
import { Cadence } from "./cadence.ts";

const f = (n: number): string => n.toFixed(2);
const clamp = (n: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, n));

export interface Size { w: number; h: number }

/** The hollow in this frame, for whoever moves with it. */
export interface Shape {
  size: Size;
  /** Where the lip is heading right now. */
  lip: number;
  /** How far it has opened, from 0 to 1. */
  room: number;
}

/** Moves in the same frames as the hollow. */
export interface Rider {
  /** Returns false once it does not move any more. */
  step(dt: number, shape: Shape): boolean;
  settle(shape: Shape): void;
  /** Whether the hollow may close now. */
  readonly away: boolean;
}

/**
 * The hollow: a wide arch that hangs from the top edge of the screen. Its shoulders flare into the
 * edge, so it grows out of the notch rather than sitting under it, and its lip sags a little. Its upper middle
 * is at `x`, `y`.
 */
export function arch(w: number, h: number, open: number, x = 0, y = 0): string {
  const at = (dx: number, dy: number): string => `${f(x + dx)} ${f(y + dy)}`;
  const r = w / 2;
  const flare = 11 * open;
  const rx = Math.min(r * 0.8, 10 + 34 * open);
  const ry = Math.min(h * 0.8, 10 + 26 * open);
  const sag = Math.min(7, w * 0.014) * open;
  const lip = h - sag;
  const k = 0.32;
  return (
    `M${at(-r - flare, 0)}Q${at(-r, 0)} ${at(-r, flare)}L${at(-r, lip - ry)}` +
    `C${at(-r, lip - ry * k)} ${at(-r + rx * k, lip)} ${at(-r + rx, lip)}` +
    `Q${at(0, h + sag)} ${at(r - rx, lip)}` +
    `C${at(r - rx * k, lip)} ${at(r, lip - ry * k)} ${at(r, lip - ry)}` +
    `L${at(r, flare)}Q${at(r, 0)} ${at(r + flare, 0)}Z`
  );
}

/** Springs the hollow between sizes: width first, then height, and the other way round to close. */
export class Hollow {
  /** Runs on every frame that moves, with the size and the outline of that frame. */
  onMove: (size: Size, outline: string) => void = () => {};
  onRest: () => void = () => {};
  rider: Rider | null = null;
  readonly #paths: SVGPathElement[];
  readonly #springs: Springs;
  #closed: Size;
  #goal: Size;
  #raf = 0;
  readonly #cadence = new Cadence();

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

  /** The hollow has closed, or was never open. */
  get isClosed(): boolean {
    return this.#goal === this.#closed && !this.#raf;
  }

  /**
   * Springs to a size, or jumps there with `still`. While the page is not on screen it gets no frames, and the
   * movement starts with the first one. It must never jump for that reason: the panel comes in at this very moment.
   */
  to(goal: Size, still: boolean): void {
    this.#goal = goal;
    if (still) {
      cancelAnimationFrame(this.#raf);
      this.#raf = 0;
      this.#springs.target.set([goal.w, goal.h]);
      this.#springs.settle();
      this.rider?.settle(this.#shape);
      this.#draw();
      this.onRest();
      return;
    }
    this.wake();
  }

  close(still: boolean): void {
    this.to(this.#closed, still);
  }

  /** The notch of another display. */
  setClosed(closed: Size): void {
    const wasClosed = this.#goal === this.#closed;
    this.#closed = closed;
    if (wasClosed) this.close(true);
  }

  destroy(): void {
    cancelAnimationFrame(this.#raf);
  }

  wake(): void {
    if (this.#raf) return;
    this.#cadence.start();
    this.#raf = requestAnimationFrame(this.#tick);
  }

  get #opening(): boolean {
    return this.#goal !== this.#closed && this.#goal.w > this.#closed.w + 1;
  }

  get #shape(): Shape {
    const { size } = this;
    const { h } = this.#closed;
    const deep = this.#goal.h - h;
    const room = deep < 1 ? 1 : clamp((size.h - h) / deep, 0, 1);
    return { size, lip: this.#springs.target[1]!, room: this.#opening ? room : 0 };
  }

  #tick = (now: number): void => {
    const dt = this.#cadence.step(now);
    this.#aim();
    const { target } = this.#springs;
    const moving = this.#springs.step(dt, 0.02);
    const riding = this.rider?.step(dt, this.#shape) ?? false;
    this.#draw();
    if (moving || riding || target[0] !== this.#goal.w || target[1] !== this.#goal.h) this.#raf = requestAnimationFrame(this.#tick);
    else {
      this.#raf = 0;
      this.onRest();
    }
  };

  #aim(): void {
    const { value, target } = this.#springs;
    const from = this.#closed;
    const goal = this.#goal;
    if (this.#opening) {
      // Opening, the height follows once the width is well on its way.
      const wide = (value[0]! - from.w) / (goal.w - from.w);
      target[0] = goal.w;
      if (wide > 0.3) target[1] = goal.h;
      return;
    }
    // Closing, whoever lives here goes in first, then the height, then the width.
    if (this.rider && !this.rider.away) return;
    target[1] = goal.h;
    if (value[1]! - from.h < 0.55 * Math.max(60, value[1]! - from.h)) target[0] = goal.w;
  }

  #draw(): void {
    const { w, h } = this.size;
    const open = clamp((h - this.#closed.h) / 70, 0, 1);
    const d = arch(Math.max(0, w), Math.max(0, h), open);
    for (const path of this.#paths) path.setAttribute("d", d);
    // The shadow comes and goes with the depth of the hollow. The notch itself has none.
    this.#paths[0]?.parentElement?.style.setProperty("--depth", open.toFixed(3));
    this.onMove({ w, h }, d);
  }
}
