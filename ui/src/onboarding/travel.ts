import { clamp, LAST, project, STOPS, view, type Way, wayAt } from "../shared/forest/index.ts";
import { Springs } from "../shared/tip/spring.ts";

/** Springs: where they are going, which softens the start; the camera and Tip on their way there, all in places of the forest; and from here on one for each seat, 1 where he sits down and 0 where he only comes by. */
const GOAL = 0, CAMERA = 1, TIP = 2, RESTS = 3;
/** How far Tip may run ahead of the camera, in places. */
const AHEAD = 0.42;
/** Kept free above his ears and below his hanging tail, as shares of the window's height. */
const MARGIN = 0.03;
/** How far his ears are above the place where he holds on, also when he hops, and his tail hangs below it, in units. */
const ABOVE = 2.5, BELOW = 0.45;

/** Whether a Tip at this height is between the upper and the lower edge of the window, wherever he hops. */
function inside(camera: number, { at: [x, y], held }: Way, aspect: number): boolean {
  const at = project(view(camera, aspect), [x, y, held]);
  return at.y - ABOVE * at.unit >= MARGIN && at.y + BELOW * at.unit <= 1 - MARGIN;
}

/**
 * The way from one place of the forest to another. Two springs, one ahead of the other: Tip climbs, the camera
 * follows. A new goal can be given at any moment.
 */
export class Travel {
  readonly #springs: Springs;
  #goal: number;
  /** Width over height of the window. */
  aspect = 1.5;

  constructor(place: number) {
    this.#goal = place;
    this.#springs = new Springs([place, place, place, ...Array<number>(STOPS).fill(1)]);
    this.#springs.tune(GOAL, 70, 16.7);
    for (let i = 0; i < STOPS; i++) this.#springs.tune(RESTS + i, 200, 28.3);
  }

  get goal(): number { return this.#goal; }
  get camera(): number { return this.#springs.value[CAMERA]!; }

  /** Where Tip is, in places. */
  get tip(): number {
    const { value } = this.#springs, camera = value[CAMERA]!, far = value[TIP]! - camera;
    if (far === 0) return camera;
    const most = this.#room(camera, Math.sign(far));
    return camera + most * Math.tanh(far / most);
  }
  get way(): Way { return wayAt(this.tip, this.#rests); }

  to(place: number): void {
    const { target, value } = this.#springs, now = this.tip;
    this.#goal = place;
    for (let i = 0; i < STOPS; i++) if (i > Math.min(now, place) + 0.2 && i < Math.max(now, place) - 0.2) target[RESTS + i] = 0;
    target[RESTS + place] = 1;
    // A long way takes longer, or the whole tree would rush by.
    const slow = 1 / (1 + 0.14 * Math.max(0, Math.abs(place - value[CAMERA]!) - 1));
    this.#springs.tune(CAMERA, 13 * slow * slow, 7.2 * slow);
    this.#springs.tune(TIP, 21 * slow * slow, 9 * slow);
  }

  /** Returns false once everything has arrived. */
  step(dt: number): boolean {
    const { target, value } = this.#springs;
    target[GOAL] = this.#goal;
    target[CAMERA] = target[TIP] = value[GOAL]!;
    if (this.#springs.step(dt, 0.0004)) return true;
    target.fill(1, RESTS);
    value.fill(1, RESTS);
    return false;
  }

  /** Everything is where it was going. */
  settle(): void {
    const { target } = this.#springs;
    target.fill(this.#goal, 0, RESTS).fill(1, RESTS);
    this.#springs.settle();
  }

  get #rests(): Float64Array { return this.#springs.value.subarray(RESTS); }

  /** How far ahead of the camera Tip stays in the window, up or down. */
  #room(camera: number, way: number): number {
    const seen = (far: number): boolean => inside(camera, wayAt(clamp(camera + way * far, 0, LAST), this.#rests), this.aspect);
    if (seen(AHEAD)) return AHEAD;
    let near = 0.02, out = AHEAD;
    for (let i = 0; i < 7; i++) { const middle = (near + out) / 2; if (seen(middle)) near = middle; else out = middle; }
    return near;
  }
}
