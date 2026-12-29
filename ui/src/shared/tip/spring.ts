/** A bank of damped springs, one per rig parameter. The step is exact, so it is stable at any frame time. */
export class Springs {
  readonly value: Float64Array;
  readonly target: Float64Array;
  readonly velocity: Float64Array;
  /** The highest speed after the last step. */
  fastest = 0;
  readonly #omega: Float64Array;
  readonly #zeta: Float64Array;

  constructor(initial: ArrayLike<number>) {
    this.value = Float64Array.from(initial);
    this.target = Float64Array.from(initial);
    this.velocity = new Float64Array(initial.length);
    this.#omega = new Float64Array(initial.length).fill(16);
    this.#zeta = new Float64Array(initial.length).fill(1);
  }

  /** Stiffness and damping for a unit mass, as in the design notes (420 / 34). */
  tune(index: number, stiffness: number, damping: number): void {
    const omega = Math.sqrt(stiffness);
    this.#omega[index] = omega;
    this.#zeta[index] = damping / (2 * omega);
  }

  /** Moves everything `dt` seconds on. Returns false once nothing moves any more. */
  step(dt: number, epsilon = 0.0008): boolean {
    let moving = false;
    this.fastest = 0;
    const { value, target, velocity } = this;
    for (let i = 0; i < value.length; i++) {
      const goal = target[i]!;
      const x0 = value[i]! - goal;
      const v0 = velocity[i]!;
      if (Math.abs(x0) < epsilon && Math.abs(v0) < epsilon * 12) {
        value[i] = goal;
        velocity[i] = 0;
        continue;
      }
      moving = true;
      const w = this.#omega[i]!;
      const z = this.#zeta[i]!;
      let x: number;
      let v: number;
      if (z < 0.999) {
        const wd = w * Math.sqrt(1 - z * z);
        const e = Math.exp(-z * w * dt);
        const c = Math.cos(wd * dt);
        const s = Math.sin(wd * dt);
        const b = (v0 + z * w * x0) / wd;
        x = e * (x0 * c + b * s);
        v = e * ((b * wd - z * w * x0) * c - (x0 * wd + z * w * b) * s);
      } else {
        // Overdamped springs are treated as critically damped: no parameter here needs the difference.
        const e = Math.exp(-w * dt);
        const b = v0 + w * x0;
        x = e * (x0 + b * dt);
        v = e * (v0 - w * b * dt);
      }
      value[i] = goal + x;
      velocity[i] = v;
      this.fastest = Math.max(this.fastest, Math.abs(v));
    }
    return moving;
  }

  /** Jumps to the targets. */
  settle(): void {
    this.value.set(this.target);
    this.velocity.fill(0);
    this.fastest = 0;
  }
}
