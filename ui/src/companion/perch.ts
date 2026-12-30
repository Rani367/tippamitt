import { Springs } from "../shared/tip/spring.ts";
import type { Rider, Shape } from "./hollow.ts";

/** Heights in units of Tip's own model: his box is this high, and he stands on 0. */
export const BOX = 2.2;
/** Right below the rim, where nothing of him can be seen. */
const DOWN = -2.35;
/** His eyes are just over the rim. */
const PEEK = -1.02;
/** From here on he is on his way out, and shows what he came for. */
export const LEANS = -0.96;

const Y = 0, RISE = 1, AWAY = 2, SIZE = 3;
/** Stiffness and damping of each part of the way. */
const PEEKS = [1500, 70] as const, LEANS_OUT = [820, 46] as const, DUCKS = [1300, 66] as const;
const LEAVES = [260, 30] as const, RETURNS = [560, 44] as const;

/**
 * Where Tip is: in the hollow, out on its lip, or away on the desktop. Everything follows from where he is now and
 * where he should be, never from a timer, so that any change can interrupt any other without a jump.
 */
export class Perch implements Rider {
  mode: "in" | "out" | "away" = "in";
  /** What he sits on when that is not the lip. */
  ledge: number | null = null;
  /** False until he can be drawn as he will look from then on. He stays in the hollow for so long. */
  ready = false;
  /** How large he is going to be, as a share of the size he is drawn at. */
  size = 1;
  readonly #springs: Springs;

  constructor(lip: number) {
    this.#springs = new Springs([lip, DOWN, 0, 1]);
    // The same as the hollow, so that he and the lip move as one.
    this.#springs.tune(Y, 420, 34);
    this.#springs.tune(SIZE, 420, 34);
  }

  /** What he sits on, from the top edge. */
  get y(): number { return this.#springs.value[Y]!; }
  /** 0 on the perch, and below it while he comes out or goes in. */
  get rise(): number { return this.#springs.value[RISE]!; }
  get speed(): number { return this.#springs.velocity[RISE]!; }
  /** 0 at home, 1 when he has left for the desktop. */
  get gone(): number { return this.#springs.value[AWAY]!; }
  get scale(): number { return this.#springs.value[SIZE]!; }
  get hidden(): boolean { return this.rise < DOWN + 0.02 || this.gone > 0.985; }
  get away(): boolean { return this.gone > 0.5 || this.rise < -0.6; }

  step(dt: number, shape: Shape): boolean {
    const waits = this.#aim(shape);
    return this.#springs.step(dt, 0.004) || waits;
  }

  settle(shape: Shape): void {
    const { target } = this.#springs;
    target[Y] = this.ledge ?? shape.lip;
    target[RISE] = this.mode === "in" ? DOWN : 0;
    target[AWAY] = this.mode === "away" ? 1 : 0;
    target[SIZE] = this.size;
    this.#springs.settle();
  }

  /** Returns true while the next part of the way depends on something else that moves. */
  #aim({ lip, room }: Shape): boolean {
    const { value, target, velocity } = this.#springs;
    const tune = (index: number, [stiffness, damping]: readonly [number, number]): void => this.#springs.tune(index, stiffness, damping);
    const put = (index: number, at: number): void => { value[index] = target[index] = at; velocity[index] = 0; };
    // He goes in where he sits. Only then is the lip his place again.
    if (this.mode === "in" && this.hidden) this.ledge = null;
    target[Y] = this.ledge ?? lip;
    // Nobody sees him grow behind the rim.
    if (this.hidden) put(SIZE, this.size);
    target[SIZE] = this.size;

    if (this.mode === "in") {
      // Already on his way to the desktop: he keeps going. Once he is there, he may as well be inside.
      if (target[AWAY] === 1 && value[AWAY]! < 0.985) return false;
      if (target[AWAY] === 1) { put(AWAY, 0); put(RISE, DOWN); }
      tune(RISE, DUCKS);
      target[RISE] = DOWN;
      target[AWAY] = 0;
      return false;
    }

    if (this.mode === "away") {
      // Nobody has seen him yet, so there is nobody who leaves.
      if (value[RISE]! < DOWN + 0.05) { put(RISE, 0); put(AWAY, 1); return false; }
      tune(RISE, LEANS_OUT);
      tune(AWAY, LEAVES);
      target[RISE] = 0;
      // First over the rim, then off.
      const over = value[RISE]! > -0.3;
      target[AWAY] = over ? 1 : 0;
      return !over;
    }

    tune(AWAY, RETURNS);
    target[AWAY] = 0;
    const at = value[RISE]!;
    if (!this.ready) return false;
    if (at > LEANS + 0.06 || (at > PEEK - 0.04 && room > 0.9)) {
      tune(RISE, LEANS_OUT);
      target[RISE] = 0;
      return false;
    }
    if (room > 0.22 || at > DOWN + 0.1) {
      tune(RISE, PEEKS);
      target[RISE] = PEEK;
    }
    return true;
  }
}
