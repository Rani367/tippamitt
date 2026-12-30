/** Learned once, and right from the first frame of every later movement. In milliseconds. */
let known = 1000 / 120;

/**
 * Turns the times of frames into even steps. WebKit rounds those times to a millisecond and takes them when it gets
 * to the page, not when the display shows the frame, so at 120 Hz they come 4 to 13 ms apart. A movement that follows
 * them stutters by several pixels although no frame is missing.
 */
export class Cadence {
  /** Where the even steps have got to, and when the frame before was. */
  #clock = 0;
  #last = 0;

  start(): void {
    this.#last = 0;
  }

  /** Seconds since the frame before. */
  step(now: number): number {
    const gap = now - this.#last;
    if (!this.#last || gap > 100) {
      this.#clock = this.#last = now;
      return known / 1000;
    }
    this.#last = now;
    // Longer when frames were missed, so that a movement still ends on time.
    const turns = gap < known * 1.65 ? 1 : Math.round(gap / known);
    known = Math.min(1000 / 50, Math.max(1000 / 240, known + (gap / turns - known) * 0.02));
    // Drifts back to the real time so slowly that nobody sees it.
    const late = now - this.#clock - turns * known;
    const step = turns * known + Math.max(-0.5, Math.min(0.5, late * 0.06));
    this.#clock += step;
    return step / 1000;
  }
}
