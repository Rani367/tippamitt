import { type PlayOptions, Tip, type TipPhase } from "../shared/tip/index.ts";
import { Springs } from "../shared/tip/spring.ts";
import { onTextSize } from "../shared/text-size.ts";
import { GAP, GROUND, middle, PACE, SEATS } from "./tree.ts";

/** What Tip does once it has arrived. */
export interface Act {
  phase: TipPhase;
  /** Held up in the mitt nearest the words. */
  holds?: NonNullable<PlayOptions["prop"]>;
}

export interface Spot {
  /** Tip's middle and feet, in pixels from the top left of the scene. */
  x: number;
  feet: number;
  size: number;
  /** In front of what is laid over the scene, such as the approval card. */
  front?: boolean;
}

/** Tip is drawn at its largest size and scaled down, so it stays sharp. */
const SIZE = 230;
/** Feet, as a share of the drawing's height. */
const FEET = 0.955;
const CAM = 0;
const X = 1;
const Y = 2;
const S = 3;

export const clampStop = (stop: number): number => Math.min(SEATS.length - 1, Math.max(0, Math.round(stop) || 0));

/**
 * Moves the camera and Tip up and down the tree. Two springs in height, one ahead of the other: Tip
 * climbs, the camera follows. A new stop can be asked for at any moment. Nothing runs at rest.
 */
export class Climb {
  readonly tip: Tip;
  /** Called when the camera has come to rest at a stop. */
  onArrive: (stop: number) => void = () => {};
  onResize: () => void = () => {};
  readonly #root: HTMLElement;
  readonly #layers: { el: HTMLElement; pace: number }[];
  readonly #chunks: SVGElement[];
  readonly #seat: HTMLElement;
  readonly #springs: Springs;
  readonly #query = matchMedia("(prefers-reduced-motion: reduce)");
  readonly #abort = new AbortController();
  readonly #watch: ResizeObserver;
  readonly #foot: HTMLElement | null;
  #size = { w: 0, h: 0, half: 0, tree: 0, tight: false };
  #stop: number;
  #act: Act = { phase: "resting" };
  #spot: Spot | null = null;
  #travel = false;
  #cameraMoves = false;
  #raf = 0;
  #last = 0;

  constructor(root: HTMLElement, stop: number) {
    this.#root = root;
    this.#stop = clampStop(stop);
    this.#layers = [...root.querySelectorAll<HTMLElement>("[data-pace]")].map((el) => ({ el, pace: PACE[el.dataset.pace as keyof typeof PACE] }));
    this.#chunks = [...root.querySelectorAll<SVGElement>("svg[data-stop]")];
    this.#seat = root.querySelector<HTMLElement>(".climb-tip")!;
    this.#foot = root.querySelector<HTMLElement>(".climb-foot");
    this.tip = new Tip(this.#seat, { size: SIZE });
    this.#springs = new Springs([0, 0, 0, 1]);
    this.#springs.tune(CAM, 19, 8.7);
    this.#springs.tune(X, 90, 19);
    this.#springs.tune(Y, 27, 10.4);
    this.#springs.tune(S, 90, 19);
    this.#measure();
    this.#aim();
    this.#springs.settle();
    this.#write();
    this.#show();
    const fit = (): void => {
      this.#measure();
      this.onResize();
      this.#aim();
      if (!this.#raf) this.#springs.settle();
      this.#write();
    };
    this.#watch = new ResizeObserver(fit);
    this.#watch.observe(root);
    if (this.#foot) this.#watch.observe(this.#foot);
    const { signal } = this.#abort;
    signal.addEventListener("abort", onTextSize(fit));
    addEventListener("pointermove", (e) => this.tip.lookAt({ x: e.clientX, y: e.clientY }), { signal, passive: true });
    document.documentElement.addEventListener("pointerleave", () => this.tip.lookAt(null), { signal });
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) this.#jump();
      // Tip puts things down while nobody can see it.
      else if (!this.#travel && this.#act.holds) this.#perform();
    }, { signal });
  }

  get stop(): number {
    return this.#stop;
  }

  get still(): boolean {
    return this.#query.matches;
  }

  /** The middle of the trunk, in pixels from the left. */
  get trunk(): number {
    return this.#size.tree;
  }

  destroy(): void {
    this.#abort.abort();
    this.#watch.disconnect();
    cancelAnimationFrame(this.#raf);
    this.tip.destroy();
  }

  /** What Tip does at this stop. On the way there it climbs, and starts when it lands. */
  act(act: Act): void {
    this.#act = act;
    if (!this.#travel) this.#perform();
  }

  goTo(stop: number): void {
    const next = clampStop(stop);
    if (next === this.#stop) return;
    const from = this.#stop;
    this.#stop = next;
    this.#spot = null;
    this.#seat.classList.remove("is-front");
    this.show(true);
    this.#show(from);
    if (this.still || document.hidden) {
      this.#jump();
      if (this.still) this.#root.animate?.([{ opacity: 0 }, { opacity: 1 }], { duration: 120 });
      return;
    }
    this.#travel = true;
    this.#cameraMoves = true;
    void this.tip.play("climb", { times: 40 });
    this.#wake();
  }

  /** Sends Tip somewhere other than its branch, or back to it. */
  perch(spot: Spot | null, now = false): void {
    this.#spot = spot;
    this.#seat.classList.toggle("is-front", spot?.front ?? false);
    this.#aim();
    if (now || this.still || document.hidden) {
      if (!this.#cameraMoves) this.#springs.settle();
      this.#write();
      return;
    }
    this.#wake();
  }

  /** Tip is out of sight while its mitt works somewhere else. */
  show(visible: boolean): void {
    this.#seat.classList.toggle("is-out", !visible);
  }

  /** Where Tip is on screen: the middle of its drawing. */
  get at(): { x: number; y: number } {
    const box = this.#seat.getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  }

  /** Up and out of the window. Resolves when Tip is gone. */
  async leave(): Promise<void> {
    const box = this.#root.getBoundingClientRect();
    const scale = this.#springs.value[S]!;
    const { x, y } = this.at;
    // The notch is above the middle of the window for a window in the middle of the screen.
    const goal = { x: Math.max(box.left + 120, box.left + box.width * 0.5), y: box.top - 190 };
    await this.tip.play("leap", { to: { x: x + (goal.x - x) / scale, y: y + (goal.y - y) / scale }, scale: 0.7, duration: 1250 });
  }

  // ---------------------------------------------------------------------------------------------

  #measure(): void {
    const { clientWidth: w, clientHeight: h } = this.#root;
    // Large text or a small window leaves no room for names beside the trunk, or too little for the words.
    // The trail then shows its knots only, Tip gets smaller, and the tree moves over to the edge.
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
    const tight = w * 0.25 - 105 < 6.8 * rem || w * 0.69 - 15.5 * rem < 22 * rem;
    this.#root.toggleAttribute("data-tight", tight);
    const tree = Math.round(w * (tight ? 0.91 : 0.75));
    this.#root.style.setProperty("--tree", `${tree}px`);
    // The scene moves up when the row of buttons would otherwise stand on Tip's toes.
    const foot = this.#foot ? h - this.#foot.offsetTop : 0;
    const half = Math.round(Math.min(h / 2, h - foot - GROUND - 34));
    this.#root.style.setProperty("--foot", `${foot}px`);
    this.#root.style.setProperty("--half", `${half}px`);
    this.#size = { w, h, half, tree, tight };
  }

  #aim(): void {
    const { target, value } = this.#springs;
    const camera = -this.#stop * GAP;
    target[CAM] = camera;
    if (this.#spot) {
      target[X] = this.#spot.x - this.#size.tree;
      target[Y] = this.#spot.feet - this.#size.half + camera;
      target[S] = this.#spot.size / SIZE;
      return;
    }
    const seat = SEATS[this.#stop]!;
    target[Y] = camera + seat.y;
    // Along the trunk while there is height to make, then out to the seat.
    const climbing = this.#travel && Math.abs(target[Y]! - value[Y]!) > 120;
    const { tight } = this.#size;
    // At the edge of a tight window Tip keeps clear of the trail, on the ground and in the hollow.
    const aside = !tight ? 0 : this.#stop === 0 ? 48 : this.#stop === 1 ? -28 : 0;
    target[X] = climbing ? middle(value[Y]! - 80) : seat.x + aside;
    target[S] = (climbing ? 0.72 : seat.size / SIZE) * (tight ? 0.72 : 1);
  }

  #perform(): void {
    const { phase, holds } = this.#act;
    this.tip.setPhase(phase);
    if (holds) void this.tip.play("hold_up", { side: "left", prop: holds });
  }

  #jump(): void {
    cancelAnimationFrame(this.#raf);
    this.#raf = 0;
    const travelled = this.#travel || this.#cameraMoves || this.#springs.value[CAM] !== -this.#stop * GAP;
    this.#travel = this.#cameraMoves = false;
    this.#aim();
    this.#springs.settle();
    this.#write();
    if (!travelled) return;
    this.#perform();
    this.#show();
    this.onArrive(this.#stop);
  }

  /** Only the part of the tree that can be seen on this climb is drawn. */
  #show(from = this.#stop): void {
    const low = Math.min(from, this.#stop) - 1;
    const high = Math.max(from, this.#stop) + 1;
    for (const chunk of this.#chunks) {
      const stop = Number(chunk.dataset.stop);
      chunk.style.display = stop >= low && stop <= high ? "" : "none";
    }
  }

  #wake(): void {
    if (this.#raf) return;
    this.#last = 0;
    this.#raf = requestAnimationFrame(this.#tick);
  }

  #tick = (now: number): void => {
    this.#raf = 0;
    const dt = this.#last ? Math.max(0, Math.min(0.05, (now - this.#last) / 1000)) : 1 / 120;
    this.#last = now;
    this.#aim();
    const moving = this.#springs.step(dt, 0.02);
    this.#write();
    const { value, target } = this.#springs;
    if (this.#travel && Math.abs(target[Y]! - value[Y]!) < 14) {
      this.#travel = false;
      this.#perform();
    }
    if (this.#cameraMoves && Math.abs(target[CAM]! - value[CAM]!) < 0.6) {
      this.#cameraMoves = false;
      this.#show();
      this.onArrive(this.#stop);
    }
    if (moving) this.#raf = requestAnimationFrame(this.#tick);
  };

  #write(): void {
    const { value } = this.#springs;
    const cam = value[CAM]!;
    const { half } = this.#size;
    for (const { el, pace } of this.#layers) el.style.transform = `translate3d(0, ${(half - cam * pace).toFixed(2)}px, 0)`;
    const s = value[S]!;
    const x = this.#size.tree + value[X]! - (SIZE * s) / 2;
    const y = half + value[Y]! - cam - SIZE * s * FEET;
    this.#seat.style.transform = `translate3d(${x.toFixed(2)}px, ${y.toFixed(2)}px, 0) scale(${s.toFixed(4)})`;
  }
}
