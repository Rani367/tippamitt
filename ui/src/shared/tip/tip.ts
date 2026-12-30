import type { Point, Signal } from "../bridge.ts";
import { type Gesture, type PlayOptions, score, type Score } from "./gestures.ts";
import { type Drawer, Figure } from "./figure.ts";
import { INDEX, type Param, PARAMS, type Partly, type Prop, poseOf, propIn, type TipPhase } from "./pose.ts";
import { Springs } from "./spring.ts";
import { stillFor, stillUrl } from "./stills.ts";

export interface TipOptions {
  /** Width and height in pixels. */
  size: number;
  /** Leave out to follow the system setting, also when it changes. */
  reducedMotion?: boolean;
  phase?: TipPhase;
  /** Names the drawing for VoiceOver. Without it Tip is decoration and stays silent. */
  label?: string;
  /** Leave out for a Tip in a picture of his own. */
  drawer?: Promise<Drawer | null>;
}

/** One number for each part of the pose. */
export interface TipState { value: number[]; velocity: number[] }

const FADE = 120;
/** Shows only what is above the lower edge of the box: Tip peeks over it. */
const ABOVE = "inset(-100% -100% 0 -100%)";
const sides = (...names: string[]): Param[] => names.flatMap((name) => [`${name}L`, `${name}R`] as Param[]);
/** Stiffness and damping. Everything else follows at 280 and 30. */
const TUNING: [Param[], number, number][] = [
  [["gazeX", "gazeY"], 300, 32],
  [["lidTop", "lidLow", "wink"], 1700, 78],
  [["eye", "grin", "open", "oh", "sad", ...sides("brow", "worry")], 520, 40],
  [[...sides("ear"), "perk"], 460, 22],
  [["squash"], 620, 26],
  [sides("ex", "ey", "ez", "wx", "wy", "wz", "fx", "fy", "fz", "nx", "ny", "nz"), 360, 29],
  [sides("curl", "thumb"), 420, 30],
  // Each part of the tail is slower and looser than the one before it.
  [["t1x", "t1y", "t1z"], 240, 26],
  [["t2x", "t2y", "t2z", "tnx", "tny", "tnz"], 190, 21],
  [["t3x", "t3y", "t3z"], 150, 16],
  [["t4x", "t4y", "t4z"], 115, 11.5],
  [["ps"], 420, 27],
  [["px", "py", "pz", "pa", "pt", "pw"], 360, 30],
  [["yaw", "pitch"], 220, 27],
];

const wrapAngle = (now: number, period: number): number => Math.sin((now / period) * Math.PI * 2);

/** How long a perched or sleeping Tip breathes before it comes to rest. After that it costs nothing. */
const BREATHS = 4;
/** Breathing is slow enough for a picture every so many milliseconds. Below this speed nothing but his breath moves. */
const EASY = 30, SLOW = 0.05;
/** A limb that lets go keeps its speed up to this, in its own units a second. */
const FASTEST = 12;

/**
 * Tip, the flying squirrel. One bank of springs drives every shape, so any phase or gesture can
 * interrupt any other from wherever the limbs happen to be.
 */
export class Tip {
  readonly #host: HTMLElement;
  readonly #figure: Figure;
  readonly #springs: Springs;
  readonly #size: number;
  readonly #abort = new AbortController();
  readonly #seen: IntersectionObserver | null = null;
  #reduced: boolean;
  #phase: TipPhase;
  #given: Prop | null = null;
  #stance: Partly | null = null;
  #shown: Prop | null = null;
  #base: Float64Array;
  #look: Point | null = null;
  #level = 0;
  #heard = 0;
  #breathes = false;
  #calm = false;
  #act: { gesture: Gesture; options: PlayOptions; score: Score; start: number; next: number; done: () => void; frame: Partly; prop: Prop | null; leap: Flight | null } | null = null;
  /** The pose that somebody else gives him, step by step, and where everything was before the last step. */
  #led: Partly | null = null;
  readonly #before: Float64Array;
  #offset = { x: 0, y: 0, scale: 1 };
  #raf = 0;
  #last = 0;
  #since = 0;
  #blinkUntil = 0;
  #flick = 0;
  #timer = 0;
  #wait = 0;
  #onScreen = true;
  #hidden = false;
  #dead = false;
  readonly #ghosts = new Set<HTMLElement>();

  constructor(host: HTMLElement, options: TipOptions) {
    this.#host = host;
    this.#size = options.size;
    this.#phase = options.phase ?? "resting";
    this.#figure = new Figure(options.size, () => {
      this.settle();
      this.#wake();
    }, options.drawer);
    this.#base = this.#compile();
    this.#springs = new Springs(this.#base);
    this.#before = this.#base.slice();
    for (let i = 0; i < PARAMS.length; i++) this.#springs.tune(i, 280, 30);
    for (const [names, stiffness, damping] of TUNING) for (const name of names) this.#springs.tune(INDEX[name], stiffness, damping);

    if (options.label) this.#figure.label = options.label;
    host.append(this.#figure.element);

    const { signal } = this.#abort;
    const query = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
    this.#reduced = options.reducedMotion ?? query?.matches ?? false;
    if (options.reducedMotion === undefined) {
      query?.addEventListener("change", (e) => { this.#reduced = e.matches; this.settle(); }, { signal });
    }
    document.addEventListener("visibilitychange", () => (document.hidden ? this.settle() : this.#wake()), { signal });
    if (typeof IntersectionObserver === "function") {
      this.#seen = new IntersectionObserver(([entry]) => {
        this.#onScreen = entry?.isIntersecting ?? true;
        if (this.#onScreen) this.#wake();
      }, { rootMargin: "200px" });
      this.#seen.observe(host);
    }
    this.#since = performance.now();
    this.#dress();
    this.settle();
    this.#wake();
  }

  get phase(): TipPhase {
    return this.#phase;
  }

  /** True while he only breathes, and is drawn less often. */
  get calm(): boolean {
    return this.#calm;
  }

  /** The box Tip is drawn in. */
  get element(): HTMLElement {
    return this.#figure.element;
  }

  /** Where every part of Tip is right now, for tests and review. */
  get pose(): Readonly<Record<Param, number>> {
    return Object.fromEntries(PARAMS.map((name, i) => [name, this.#springs.value[i]!])) as Record<Param, number>;
  }

  /** Where everything is and how fast it moves, for the same Tip in another window. */
  get state(): TipState {
    const { value, velocity } = this.#springs;
    return { value: [...value], velocity: [...velocity] };
  }

  /** Goes on where another Tip was. */
  set state({ value, velocity }: TipState) {
    this.#springs.value.set(value);
    this.#springs.velocity.set(velocity);
    this.#before.set(value);
  }

  setPhase(phase: TipPhase): void {
    if (this.#dead || (phase === this.#phase && !this.#act)) return;
    this.#end();
    const from = this.#phase;
    this.#phase = phase;
    this.#since = performance.now();
    this.#change();
    if (phase === "done" && from !== "done") void this.play("clap");
    if (phase === "yielded") this.#hurry(3.4);
  }

  /** Live voice. Only listening uses it: the ears follow the level and are still in silence. */
  setSignal(signal: Pick<Signal, "level" | "speaking">): void {
    const level = signal.level < 0.03 ? 0 : Math.min(1, signal.level);
    if (level === this.#level) return;
    this.#level = level;
    if (this.#phase === "listening" && !this.#reduced) this.#wake();
  }

  /** Looks at a point in page (client) pixels, or back at the person. */
  lookAt(point: Point | null): void {
    this.#look = point;
    if (!this.#reduced && this.#phase !== "asleep" && this.#phase !== "asking") this.#wake();
  }

  setProp(prop: Prop | null): void {
    if (prop === this.#given) return;
    this.#given = prop;
    this.#change();
  }

  /** Another way to sit while there is nothing to do, or null for the usual one. */
  setStance(stance: Partly | null): void {
    if (stance === this.#stance) return;
    this.#stance = stance;
    this.#change();
  }

  /** Runs a gesture over the current phase. Resolves when it ends or something interrupts it. */
  play(gesture: Gesture, options: PlayOptions = {}): Promise<void> {
    if (this.#dead) return Promise.resolve();
    this.#end();
    const plan = score(gesture, options);
    const leap = gesture === "leap" ? this.#flight(options) : null;
    const still = this.#reduced || document.hidden;
    return new Promise((resolve) => {
      if (still) {
        const land = (): void => { if (leap) this.#place(leap.to.x, leap.to.y, leap.to.scale); };
        const frame = plan.still;
        this.#act = { gesture, options, score: plan, start: performance.now(), next: plan.frames.length, done: resolve, frame, prop: plan.prop ?? null, leap: null };
        if (document.hidden || leap) {
          this.#fade(() => { this.#dress(); land(); this.settle(); });
          this.#finish();
          return;
        }
        this.#fade(() => { this.#dress(); this.settle(); if (plan.clip) this.element.style.clipPath = ABOVE; });
        if (!plan.hold) this.#wait = window.setTimeout(() => { this.#finish(); this.#fade(() => this.settle()); }, Math.max(700, plan.length));
        else resolve();
        return;
      }
      this.#act = { gesture, options, score: plan, start: performance.now(), next: 0, done: resolve, frame: {}, prop: plan.prop ?? null, leap };
      this.#redress();
      if (plan.clip) this.element.style.clipPath = ABOVE;
      if (plan.haste) this.#hurry(plan.haste);
      this.#wake();
    });
  }

  /**
   * Moves him on by one step for somebody who knows the place where he moves, instead of his own time. The springs
   * strive for `pose`, and then `hold` puts his limbs where they really are. Everything goes on from there without a
   * jump when he is let go. It is seen with `show`.
   */
  lead(dt: number, pose: Partly, hold: (pose: Float64Array) => void): void {
    if (this.#dead) return;
    cancelAnimationFrame(this.#raf);
    this.#raf = 0;
    this.#led = pose;
    this.#calm = false;
    this.#aim(performance.now(), false);
    const { value, velocity } = this.#springs, before = this.#before;
    before.set(value);
    this.#springs.step(dt);
    const free = value.slice();
    hold(value);
    for (let i = 0; i < value.length; i++) if (value[i] !== free[i]) velocity[i] = Math.max(-FASTEST, Math.min(FASTEST, (value[i]! - before[i]!) / dt));
  }

  /** Draws whoever is led, `share` of the way from the step before the last one to the last one. `hold` puts his limbs where they are at that moment. */
  show(share: number, hold: (pose: Float64Array) => void): void {
    if (this.#dead) return;
    const pose = this.#springs.value.map((n, i) => this.#before[i]! + (n - this.#before[i]!) * share);
    hold(pose);
    this.#figure.write(pose, this.#shown);
  }

  /** He moves by himself again. */
  release(): void {
    if (!this.#led) return;
    this.#led = null;
    this.#since = performance.now();
    this.#wake();
  }

  /** Tells Tip that it is out of sight, so that it does no work until it is back. */
  setHidden(hidden: boolean): void {
    if (hidden === this.#hidden) return;
    this.#hidden = hidden;
    if (hidden) {
      cancelAnimationFrame(this.#raf);
      this.#raf = 0;
      clearTimeout(this.#timer);
      this.#end();
    } else this.#wake();
  }

  /** Jumps to the end of any movement. */
  settle(): void {
    this.#aim(performance.now(), true);
    this.#springs.settle();
    this.#figure.write(this.#springs.value, this.#shown);
  }

  destroy(): void {
    if (this.#dead) return;
    this.#end();
    this.#dead = true;
    cancelAnimationFrame(this.#raf);
    clearTimeout(this.#timer);
    this.#abort.abort();
    this.#seen?.disconnect();
    for (const ghost of this.#ghosts) ghost.remove();
    this.#figure.destroy();
  }

  // ---------------------------------------------------------------------------------------------

  #compile(): Float64Array {
    const pose = { ...poseOf(this.#phase, this.#given), ...(this.#phase === "resting" ? this.#stance : null) };
    return Float64Array.from(PARAMS, (name) => pose[name]);
  }

  #change(): void {
    this.#base = this.#compile();
    if (this.#reduced || document.hidden) {
      this.#fade(() => { this.#dress(); this.settle(); });
      return;
    }
    this.#redress();
    this.#wake();
  }

  /** Where stills stand in for the live drawing, one fades into the next. */
  #redress(): void {
    if (this.#figure.live) this.#dress();
    else this.#fade(() => this.#dress());
  }

  /** Chooses the prop and the still. An empty mitt keeps the old prop until it has shrunk away. */
  #dress(): void {
    this.#figure.still = stillUrl(stillFor(this.#phase, this.#given, this.#act), this.#phase, this.#size);
    this.#shown = this.#act?.prop ?? propIn(this.#phase, this.#given) ?? this.#shown;
  }

  /** The Reduce Motion transition: the old picture fades out over the new one. */
  #fade(apply: () => void): void {
    const { element } = this;
    if (document.hidden || typeof element.animate !== "function") {
      apply();
      return;
    }
    const ghost = this.#figure.copy();
    this.#ghosts.add(ghost);
    apply();
    const box = element.getBoundingClientRect();
    const host = this.#host.getBoundingClientRect();
    ghost.style.position = "absolute";
    ghost.style.left = `${box.left - host.left}px`;
    ghost.style.top = `${box.top - host.top}px`;
    ghost.style.transform = "none";
    if (getComputedStyle(this.#host).position === "static") this.#host.style.position = "relative";
    this.#host.append(ghost);
    element.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FADE });
    ghost.animate([{ opacity: 1 }, { opacity: 0 }], { duration: FADE, fill: "forwards" });
    // By the clock and not by the animation, which stands still in a window that nobody can see.
    setTimeout(() => {
      ghost.remove();
      this.#ghosts.delete(ghost);
    }, FADE);
  }

  #haste = { until: 0, rate: 1 };
  #hurry(rate: number): void {
    this.#haste = { until: performance.now() + 220, rate };
  }

  #flight(options: PlayOptions): Flight {
    const scale = options.scale ?? 1;
    let to = { x: 0, y: 0, scale };
    if (options.to) {
      const host = this.#host.getBoundingClientRect();
      to = { x: options.to.x - (host.left + this.#size / 2), y: options.to.y - (host.top + this.#size / 2), scale };
    }
    return { from: { ...this.#offset }, to, start: 130, length: options.duration ?? 720 };
  }

  #place(x: number, y: number, scale: number): void {
    this.#offset = { x, y, scale };
    const home = x === 0 && y === 0 && scale === 1;
    this.element.style.transform = home ? "" : `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${scale.toFixed(4)})`;
  }

  #finish(): void {
    const act = this.#act;
    if (!act) return;
    this.#act = null;
    clearTimeout(this.#wait);
    this.element.style.clipPath = "";
    this.#redress();
    act.done();
  }

  /** Ends a gesture early. A leap lands where it was going, so nothing is left hanging in the air. */
  #end(): void {
    const flight = this.#act?.leap;
    if (flight) this.#place(flight.to.x, flight.to.y, flight.to.scale);
    this.#finish();
  }

  #wake(): void {
    this.#calm = false;
    if (this.#raf || this.#dead || this.#led || this.#hidden || document.hidden || !this.#onScreen) return;
    if (this.#reduced) {
      this.settle();
      return;
    }
    clearTimeout(this.#timer);
    this.#last = 0;
    this.#raf = requestAnimationFrame(this.#tick);
  }

  #tick = (now: number): void => {
    this.#raf = 0;
    if (this.#dead || document.hidden || !this.#onScreen) return;
    if (this.#calm && now - this.#last < EASY) {
      this.#raf = requestAnimationFrame(this.#tick);
      return;
    }
    const dt = this.#last ? Math.max(0, Math.min(0.05, (now - this.#last) / 1000)) : 1 / 120;
    this.#last = now;
    const busy = this.#aim(performance.now(), false);
    const rate = performance.now() < this.#haste.until ? this.#haste.rate : 1;
    const moving = this.#springs.step(dt * rate);
    this.#calm = this.#breathes && this.#springs.fastest < SLOW;
    this.#figure.write(this.#springs.value, this.#shown);
    if (busy || moving) this.#raf = requestAnimationFrame(this.#tick);
    else this.#rest();
  };

  /** Nothing moves any more. A timer may start the next blink; nothing else runs. */
  #rest(): void {
    clearTimeout(this.#timer);
    if (this.#phase !== "resting" && this.#phase !== "done" && this.#phase !== "stuck") return;
    this.#timer = window.setTimeout(() => {
      this.#blinkUntil = performance.now() + 90;
      this.#flick = Math.random() < 0.25 ? performance.now() + 110 : 0;
      this.#wake();
    }, 3000 + Math.random() * 4000);
  }

  /** Sets every spring's target for this moment. Returns true while something still drives the pose. */
  #aim(now: number, still: boolean): boolean {
    const { target, value } = this.#springs;
    target.set(this.#base);
    const add = (name: Param, amount: number): void => { target[INDEX[name]]! += amount; };
    let busy = false;
    this.#breathes = false;

    const act = this.#act;
    if (act) {
      const age = now - act.start;
      const { frames, length, hold } = act.score;
      while (!still && act.next < frames.length && age >= frames[act.next]!.at) {
        const frame = frames[act.next++]!;
        act.frame = frame.pose;
        if (frame.snap) for (const [name, n] of Object.entries(frame.pose) as [Param, number][]) value[INDEX[name]] = n;
      }
      for (const name in act.frame) target[INDEX[name as Param]] = act.frame[name as Param]!;
      if (act.leap && !still) this.#fly(act.leap, age, add);
      if (!still) {
        if (age < length) busy = true;
        else if (!hold) {
          if (act.leap) {
            this.#place(act.leap.to.x, act.leap.to.y, act.leap.to.scale);
            this.#springs.velocity[INDEX.squash] = 2.4;
          }
          this.#finish();
          busy = true;
        } else act.done();
      }
    }

    if (this.#led) for (const name in this.#led) target[INDEX[name as Param]] = this.#led[name as Param]!;

    // Asking is complete stillness, facing the person.
    const facing = this.#phase === "asking" || this.#phase === "asleep";
    if (this.#look && !this.#led && !facing && !this.#reduced && !act?.leap) {
      const box = this.#host.getBoundingClientRect();
      const reach = Math.max(160, this.#size * 1.6);
      const dx = this.#look.x - (box.left + this.#size * 0.5 + this.#offset.x);
      const dy = this.#look.y - (box.top + this.#size * 0.42 + this.#offset.y);
      const far = Math.hypot(dx, dy);
      const pull = far / (far + reach) / Math.max(1, far);
      target[INDEX.gazeX] = dx * pull * 1.25;
      target[INDEX.gazeY] = -dy * pull * 1.15;
    }

    if (still || this.#reduced) return false;
    const age = now - this.#since;

    if (this.#phase === "listening" && !act) {
      this.#heard += (this.#level - this.#heard) * (this.#level > this.#heard ? 0.4 : 0.14);
      if (this.#heard < 0.004) this.#heard = 0;
      const v = this.#heard;
      add("perk", v * 0.95);
      add("earL", v * -10);
      add("earR", v * -14);
      add("browL", v * 0.5);
      add("browR", v * 0.9);
      add("lean", v * -2);
      add("eye", v * 0.4);
      add("t4x", v * 0.12);
      add("t4z", v * 0.08);
      if (v > 0) busy = true;
    }

    if (this.#phase === "thinking" && !act) {
      // The mitts slide past each other, one forth and one back, and the acorn turns between them.
      const roll = wrapAngle(age, 1500);
      add("pw", roll * 95);
      add("px", roll * 0.02);
      add("pa", wrapAngle(age + 375, 1500) * 5);
      add("wyL", roll * -0.075);
      add("wyR", roll * 0.075);
      add("eyL", roll * -0.03);
      add("eyR", roll * 0.03);
      add("t4x", wrapAngle(age, 3000) * 0.10);
      add("t4z", wrapAngle(age, 3000) * -0.05);
      busy = true;
    }

    if (this.#phase === "driving" && !act) {
      const beat = wrapAngle(age, 850);
      add("y", wrapAngle(age, 1700) * 0.035);
      add("turn", wrapAngle(age, 2300) * 2.5);
      for (const name of ["wzL", "wzR"] as const) add(name, beat * 0.022);
      for (const name of ["kzL", "kzR"] as const) add(name, beat * -0.014);
      add("t3x", wrapAngle(age, 1150) * 0.05);
      add("t4x", wrapAngle(age - 180, 1150) * 0.14);
      busy = true;
    }

    // One small wobble on being stuck, then still.
    if (this.#phase === "stuck" && !act && age < 700) {
      add("pa", wrapAngle(age, 240) * 14 * (1 - age / 700));
      busy = true;
    }

    // Whoever is led is out of breath in his own way, and the same way every time.
    const period = this.#led ? 0 : this.#phase === "asleep" ? 5000 : this.#phase === "resting" ? 3500 : 0;
    if (period && !act && age < period * BREATHS) {
      const ease = Math.min(1, (period * BREATHS - age) / period);
      const breath = (0.5 - 0.5 * Math.cos((age / period) * Math.PI * 2)) * ease;
      add("squash", breath * (this.#phase === "asleep" ? -0.035 : -0.018));
      add("hz", breath * 0.010);
      this.#breathes = !busy;
      busy = true;
      // Awake, it also blinks while it breathes.
      if (this.#phase === "resting" && now > this.#blinkUntil + 3800) this.#blinkUntil = now + 90;
    }

    // Whoever is led has his eyes on where he goes.
    if (now < this.#blinkUntil && !facing && !this.#led) {
      target[INDEX.lidTop] = Math.max(target[INDEX.lidTop]!, 1);
      busy = true;
      this.#breathes = false;
    }
    if (now < this.#flick) {
      add("earL", 20);
      busy = true;
      this.#breathes = false;
    }
    return busy;
  }

  /** A glide: up off the feet, over, then a shallow swoop onto the spot, banked into the turn. */
  #fly(flight: Flight, age: number, add: (name: Param, amount: number) => void): void {
    const t = Math.min(1, Math.max(0, (age - flight.start) / flight.length));
    const s = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    const { from, to } = flight;
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const far = Math.hypot(dx, dy);
    const lift = Math.min(140, 24 + far * 0.22);
    const cx = from.x + dx * 0.4;
    const cy = Math.min(from.y, to.y) - lift;
    const a = (1 - s) * (1 - s);
    const b = 2 * (1 - s) * s;
    const c = s * s;
    this.#place(from.x * a + cx * b + to.x * c, from.y * a + cy * b + to.y * c, from.scale + (to.scale - from.scale) * s);
    if (t <= 0) return;
    const bank = Math.max(-26, Math.min(26, dx * 0.09)) * Math.sin(t * Math.PI);
    add("turn", bank);
    add("t4x", bank * -0.012);
    add("gazeX", Math.sign(dx) * Math.min(0.6, Math.abs(dx) / 300));
    add("gazeY", t < 0.4 ? 0.3 : -0.4);
    // The tail flares to brake.
    if (t > 0.78) add("tw", 0.25);
  }
}

interface Spot { x: number; y: number; scale: number }
interface Flight { from: Spot; to: Spot; start: number; length: number }
