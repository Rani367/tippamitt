import type { Prop } from "./pose.ts";
import { Skeleton } from "./skeleton.ts";
import type { Shot, Stage } from "./stage.ts";
import { SMALL } from "./stills.ts";

/** Around Tip's box on every side, as a share of its size. The stills and the canvas both have it. */
export const MARGIN = 0.35;

/**
 * What draws a Tip. The stage does it in a picture of his own. The forest of the tour draws him where he stands
 * among its trees, and uses `canvas`, the one in his box, only when he is in front of the page.
 */
export interface Drawer {
  readonly joints: Stage["joints"];
  /** False while nothing can be drawn. A still picture stands in. */
  readonly ready: boolean;
  watch(changed: () => void): () => void;
  draw(shot: Shot, canvas: HTMLCanvasElement): void;
}

let opening: Promise<Stage | null> | null = null;

/** The page's one drawing context, or null where there is no WebGL. three.js is only loaded here. */
export function openStage(): Promise<Stage | null> {
  opening ??= (async () => {
    if (typeof WebGL2RenderingContext === "undefined") return null;
    try {
      const { Stage: Made } = await import("./stage.ts");
      return await Made.open();
    } catch (cause) {
      console.warn("Tip is shown as still pictures.", cause);
      return null;
    }
  })();
  return opening;
}

/**
 * What a Tip looks like on the page: a square box with the live drawing in it, or a still picture until
 * there is one. The rest of the code writes a pose here and does not know which of the two is showing.
 */
export class Figure {
  readonly element = document.createElement("div");
  readonly #size: number;
  readonly #canvas = document.createElement("canvas");
  readonly #still = document.createElement("img");
  #stage: Drawer | null = null;
  #skeleton: Skeleton | null = null;
  #unwatch: (() => void) | null = null;
  #values: Float64Array | null = null;
  #prop: Prop | null = null;
  #density = 0;
  #dead = false;

  /** `changed` is called when a still gives way to the live drawing or the other way round. */
  constructor(size: number, changed: () => void, drawer?: Promise<Drawer | null>) {
    this.#size = size;
    const { element } = this;
    element.style.cssText = `position:relative;width:${size}px;height:${size}px;`;
    element.setAttribute("aria-hidden", "true");
    for (const part of [this.#still, this.#canvas]) {
      part.style.cssText = `position:absolute;left:${-MARGIN * 100}%;top:${-MARGIN * 100}%;width:${100 + MARGIN * 200}%;height:${100 + MARGIN * 200}%;max-width:none;pointer-events:none;`;
    }
    this.#still.alt = "";
    this.#still.draggable = false;
    this.#canvas.hidden = true;
    element.append(this.#still, this.#canvas);
    if (size < SMALL) return;
    void (drawer ?? openStage()).then((made) => {
      if (!made || this.#dead) return;
      this.#stage = made;
      this.#skeleton = new Skeleton(made.joints);
      const refresh = (): void => {
        this.#show(false);
        changed();
      };
      this.#unwatch = made.watch(refresh);
      refresh();
    });
  }

  /** True once movement can be drawn. Until then a still picture is all there is. */
  get live(): boolean {
    return this.#stage?.ready ?? false;
  }

  set still(url: string) {
    if (this.#still.getAttribute("src") !== url) this.#still.src = url;
  }

  set label(words: string) {
    this.element.setAttribute("role", "img");
    this.element.setAttribute("aria-label", words);
    this.element.removeAttribute("aria-hidden");
  }

  /** Draws a pose, unless it is the one already drawn. */
  write(values: Float64Array, prop: Prop | null): void {
    if (!this.#stage?.ready || !this.#skeleton) return;
    const density = Math.min(2, Math.max(1, globalThis.devicePixelRatio || 1));
    if (this.#values && prop === this.#prop && density === this.#density && values.every((n, i) => n === this.#values![i])) return;
    this.#values ??= new Float64Array(values.length);
    this.#values.set(values);
    this.#prop = prop;
    this.#density = density;
    this.#skeleton.solve(values);
    this.#stage.draw({ skeleton: this.#skeleton, prop, size: this.#size, density }, this.#canvas);
    this.#show(true);
  }

  /** A copy of the picture as it is now, for a cross-fade. */
  copy(): HTMLElement {
    const ghost = this.element.cloneNode(true) as HTMLElement;
    ghost.removeAttribute("role");
    ghost.removeAttribute("aria-label");
    ghost.setAttribute("aria-hidden", "true");
    const canvas = ghost.querySelector("canvas")!;
    if (!this.#canvas.hidden) canvas.getContext("2d")?.drawImage(this.#canvas, 0, 0);
    return ghost;
  }

  destroy(): void {
    this.#dead = true;
    this.#unwatch?.();
    this.element.remove();
  }

  #show(live: boolean): void {
    this.#canvas.hidden = !live;
    this.#still.hidden = live;
    if (!live) this.#values = null;
  }
}
