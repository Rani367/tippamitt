/**
 * Virtual time for film strips: the page's clock and animation frames only move when told to, so a
 * movement can be laid out frame by frame, also in a window that is not on screen.
 */
export class Clock {
  #now = performance.now();
  #queue = new Map<number, FrameRequestCallback>();
  #id = 0;
  readonly #real = { now: performance.now, ask: window.requestAnimationFrame, cancel: window.cancelAnimationFrame };

  constructor() {
    performance.now = () => this.#now;
    window.requestAnimationFrame = (callback) => {
      this.#queue.set(++this.#id, callback);
      return this.#id;
    };
    window.cancelAnimationFrame = (id) => void this.#queue.delete(id);
  }

  /** How many frames are waiting. Zero means everything has come to rest. */
  get pending(): number {
    return this.#queue.size;
  }

  advance(ms: number): void {
    for (const end = this.#now + ms; this.#now < end; ) {
      this.#now += 1000 / 120;
      const due = [...this.#queue.values()];
      this.#queue.clear();
      for (const callback of due) callback(this.#now);
    }
  }

  /** Gives real time back. Whatever was still moving carries on. */
  release(): void {
    performance.now = this.#real.now;
    window.requestAnimationFrame = this.#real.ask;
    window.cancelAnimationFrame = this.#real.cancel;
    for (const callback of this.#queue.values()) window.requestAnimationFrame(callback);
    this.#queue.clear();
  }
}
