import { clamp, type Forest, forestStill, LAST, type Look, mix, openForest, placeOf, project, type Scheme, SEATED, smooth, unproject, view, type View, type V3, wayAt } from "../shared/forest/index.ts";
import { onTextSize } from "../shared/text-size.ts";
import type { Drawer } from "../shared/tip/figure.ts";
import { type Partly, type PlayOptions, type Prop, Tip, type TipPhase } from "../shared/tip/index.ts";
import { Springs } from "../shared/tip/spring.ts";
import { STANCES } from "./stances.ts";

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
}

/** Tip's box on the page before it is scaled, how many units of the forest it is high, and where his feet are in it. */
const SIZE = 230, BOX = 2.2, FEET = 0.955;
/** How far his mitts, or the rim of the burrow, reach towards the words at each stop, in units. The words end before that. */
const REACHES = [0.75, 1.55, 1.05, 1.2, 0.95, 1.25, 1.2] as const;
/** Springs: where they are going, which softens the start; the camera and Tip on their way there, all in stops; the eye, in units; Tip on his way to a spot on the page; and how far a landing presses him together. */
const CAMERA = 0, TIP = 1, SWAY_X = 2, SWAY_Y = 3, OUT_X = 4, OUT_Y = 5, GOAL = 6, PRESSED = 7;
/** How far Tip may run ahead of the camera, in stops. Beyond that he would leave the window. */
const AHEAD = 0.42;
/** How far the eye moves with the pointer, in units. Tip is two of them tall. */
const REACH = [0.34, 0.16] as const;
/** How long the leaves stir after an arrival, in milliseconds, and how long that takes to begin and to end. */
const STIR = 24_000, RISE = 1500, FALL = 5000;
/** Sharper than this costs time and memory and cannot be seen. */
const PIXELS = 3.6e6;
/** Slower than this from picture to picture, in milliseconds, a climb is not smooth. The next one then has fewer pixels, down to the least. */
const SLOW = 22, LEAST = 1.5e6;
const FADE = 260;

export const clampStop = (stop: number): number => clamp(Math.round(stop) || 0, 0, LAST);

/** Fades something out and takes it off the page, also when no frames are running. */
function fadeAway(part: HTMLElement, duration: number): void {
  part.animate?.([{ opacity: 1 }, { opacity: 0 }], { duration, fill: "forwards" });
  setTimeout(() => part.remove(), duration);
}

/**
 * Moves the camera and Tip up and down the tree. Two springs, one ahead of the other: Tip climbs, the camera
 * follows. A new stop can be asked for at any moment. Nothing runs at rest.
 */
export class Climb {
  readonly tip: Tip;
  /** Called when the camera has come to rest at a stop. */
  onArrive: (stop: number) => void = () => {};
  onResize: () => void = () => {};
  readonly #root: HTMLElement;
  readonly #scene: HTMLElement;
  readonly #words: HTMLElement;
  readonly #seat: HTMLElement;
  readonly #foot: HTMLElement | null;
  readonly #still = document.createElement("img");
  readonly #springs = new Springs([0, 0, 0, 0, 0, 0, 0, 0]);
  readonly #reduce = matchMedia("(prefers-reduced-motion: reduce)");
  readonly #dark = matchMedia("(prefers-color-scheme: dark)");
  readonly #abort = new AbortController();
  readonly #watch: ResizeObserver;
  #forest: Forest | null = null;
  readonly #watchers = new Set<() => void>();
  #shot: { shot: Parameters<Drawer["draw"]>[0]; canvas: HTMLCanvasElement } | null = null;
  #size = { w: 1, h: 1, gap: 1 };
  #stop: number;
  #act: Act = { phase: "resting" };
  #spot: Spot | null = null;
  /** Where he set out from, when that was another spot and not his seat. */
  #from: Spot | null = null;
  #visible = true;
  #travel = false;
  /** Until his feet touch the seat he is on his way to. */
  #flies = false;
  /** Waits for him to be out of the window. */
  #gone: (() => void) | null = null;
  #cameraMoves = false;
  #acorns = 0;
  #stir = 0;
  #breeze = 0;
  #dirty = false;
  #shown = false;
  #dead = false;
  #raf = 0;
  #last = 0;
  #drawn = 0;
  #pixels = PIXELS;
  /** Pictures of this climb, and how long they took together. */
  #climbed = { pictures: 0, took: 0 };

  constructor(root: HTMLElement, stop: number) {
    this.#root = root;
    this.#stop = clampStop(stop);
    this.#scene = root.querySelector<HTMLElement>(".climb-scene")!;
    this.#words = root.querySelector<HTMLElement>(".climb-words")!;
    this.#seat = root.querySelector<HTMLElement>(".climb-tip")!;
    this.#foot = root.querySelector<HTMLElement>(".climb-foot");
    this.#still.alt = "";
    this.#still.draggable = false;
    this.#scene.append(this.#still);
    this.#springs.tune(GOAL, 70, 16.7);
    this.#pace(1);
    this.#springs.tune(SWAY_X, 26, 10.2);
    this.#springs.tune(SWAY_Y, 26, 10.2);
    this.#springs.tune(PRESSED, 420, 19);
    this.#springs.tune(OUT_X, 90, 19);
    this.#springs.tune(OUT_Y, 40, 12.6);
    this.#measure();
    this.#arrive();
    this.#picture();
    this.tip = new Tip(this.#seat, { size: SIZE, drawer: this.#open() });
    this.#write();
    this.#dress();
    const fit = (): void => {
      this.#measure();
      this.onResize();
      if (!this.#raf) this.#arrive();
      // In the same frame as the new size, or the old picture would be seen stretched.
      this.#render();
    };
    this.#watch = new ResizeObserver(fit);
    this.#watch.observe(root);
    if (this.#foot) this.#watch.observe(this.#foot);
    const { signal } = this.#abort;
    signal.addEventListener("abort", onTextSize(fit));
    addEventListener("pointermove", (e) => {
      this.tip.lookAt({ x: e.clientX, y: e.clientY });
      this.#sway((e.clientX / this.#size.w) * 2 - 1, 1 - (e.clientY / this.#size.h) * 2);
    }, { signal, passive: true });
    document.documentElement.addEventListener("pointerleave", () => { this.tip.lookAt(null); this.#sway(0, 0); }, { signal });
    this.#dark.addEventListener("change", () => { this.#picture(); this.#invalidate(); }, { signal });
    this.#reduce.addEventListener("change", () => { this.#sway(0, 0); this.#jump(); this.#invalidate(); }, { signal });
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) return this.#jump();
      this.#breathe();
      // Tip puts things down while nobody can see it.
      if (!this.#travel && this.#act.holds) this.#perform();
    }, { signal });
  }

  get stop(): number {
    return this.#stop;
  }

  get still(): boolean {
    return this.#reduce.matches;
  }

  destroy(): void {
    this.#dead = true;
    this.#abort.abort();
    this.#watch.disconnect();
    cancelAnimationFrame(this.#raf);
    this.tip.destroy();
    this.#forest?.dispose();
    this.#forest = null;
    this.#still.remove();
  }

  /** What Tip does at this stop. On the way there it climbs, and starts when it lands. */
  act(act: Act): void {
    this.#act = act;
    if (!this.#travel) this.#perform();
  }

  /** The store in the trunk holds this many acorns, up to ten. */
  store(acorns: number): void {
    if (acorns === this.#acorns) return;
    this.#acorns = acorns;
    this.#invalidate();
  }

  goTo(stop: number): void {
    const next = clampStop(stop);
    if (next === this.#stop) return;
    this.#stop = next;
    this.#spot = this.#from = null;
    this.#visible = true;
    this.#seat.classList.remove("is-out");
    // Still pictures cannot climb either.
    if (this.still || document.hidden || !this.#shown) {
      if (!document.hidden) this.#dissolve();
      return this.#jump();
    }
    this.#travel = this.#cameraMoves = this.#flies = true;
    this.#pace(Math.abs(next - this.#springs.value[CAMERA]!));
    this.#words.style.willChange = "transform";
    this.tip.setStance(null);
    this.tip.setProp(null);
    void this.tip.play("climb", { times: 60 });
    this.#wake();
  }

  /** Sends Tip to a spot in front of the page, or back to its branch. */
  perch(spot: Spot | null, now = false): void {
    const { target, value, velocity } = this.#springs;
    this.#from = null;
    if (spot && this.#spot && value[OUT_X]! > 0.5) {
      this.#from = this.#spot;
      value[OUT_X] = value[OUT_Y] = velocity[OUT_X] = velocity[OUT_Y] = 0;
    }
    if (spot) this.#spot = spot;
    target[OUT_X] = target[OUT_Y] = spot ? 1 : 0;
    if (now || this.still || document.hidden) {
      for (const i of [OUT_X, OUT_Y]) { value[i] = target[i]!; velocity[i] = 0; }
      this.#write();
    }
    this.#invalidate();
  }

  /** Tip is out of sight while its mitt works somewhere else. */
  show(visible: boolean): void {
    this.#visible = visible;
    this.#seat.classList.toggle("is-out", !visible);
    this.#invalidate();
  }

  /** Where Tip is on screen: the middle of its drawing. */
  get at(): { x: number; y: number } {
    const box = this.#seat.getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  }

  /** Up and out of the window. Resolves as soon as Tip is gone, so that nobody looks at an empty tree. */
  async leave(): Promise<void> {
    const box = this.#root.getBoundingClientRect(), seat = this.#seat.getBoundingClientRect(), scale = seat.width / SIZE, { x, y } = this.at;
    // The notch is above the middle of the window for a window in the middle of the screen.
    const goal = { x: Math.max(box.left + 120, box.left + box.width * 0.5), y: box.top - 190 };
    const gone = new Promise<void>((resolve) => { this.#gone = resolve; });
    await Promise.race([gone, this.tip.play("leap", { to: { x: seat.left + SIZE / 2 + (goal.x - x) / scale, y: seat.top + SIZE / 2 + (goal.y - y) / scale }, scale: 0.7, duration: 1250 })]);
    this.#gone = null;
  }

  // ---------------------------------------------------------------------------------------------

  async #open(): Promise<Drawer | null> {
    const forest = await openForest();
    if (!forest) return null;
    if (this.#dead) {
      forest.dispose();
      return null;
    }
    this.#forest = forest;
    const { stage } = forest, ready = (): boolean => stage.ready && this.#forest !== null;
    const tell = (): void => { for (const changed of [...this.#watchers]) changed(); };
    // The graphics card can take everything away. The stills stand in until the forest is loaded again.
    this.#abort.signal.addEventListener("abort", stage.watch(() => {
      if (!stage.ready) {
        this.#forest?.dispose();
        this.#forest = null;
        this.#shown = false;
        this.#still.hidden = false;
        this.#picture();
        return tell();
      }
      void openForest().then((again) => {
        if (this.#dead || !stage.ready) return again?.dispose();
        this.#forest = again;
        tell();
      });
    }));
    return {
      joints: stage.joints,
      get ready() { return ready(); },
      watch: (changed) => { this.#watchers.add(changed); return () => void this.#watchers.delete(changed); },
      draw: (shot, canvas) => {
        this.#shot = { shot, canvas };
        if (this.#shown) return this.#invalidate();
        this.#render();
        this.#reveal();
      },
    };
  }

  /** The live picture takes the place of the still one. */
  #reveal(): void {
    if (!this.#forest || this.#shown) return;
    this.#shown = true;
    // Both still pictures, the forest and Tip, fade away together over the live one.
    const old = this.#seat.cloneNode(true) as HTMLElement, picture = this.#still.cloneNode() as HTMLElement;
    old.querySelector("img")?.toggleAttribute("hidden", false);
    this.#forest.show(this.#scene, () => this.#render());
    this.#still.hidden = true;
    this.#still.removeAttribute("src");
    this.#seat.before(old);
    this.#scene.append(picture);
    for (const part of [old, picture]) fadeAway(part, FADE);
    this.#breathe();
  }

  /** The still of this stop: the first thing to be seen, and all there is without WebGL. */
  #picture(): void {
    if (this.#shown) return;
    const url = forestStill(this.#stop, this.#scheme);
    if (this.#still.getAttribute("src") !== url) this.#still.src = url;
    // The trunk keeps its place when the window has another shape than the picture.
    this.#still.style.objectPosition = `${(view(this.#stop, 1.5).tree * 100).toFixed(1)}% 50%`;
  }

  get #scheme(): Scheme {
    return this.#dark.matches ? "dusk" : "morning";
  }

  #measure(): void {
    const { clientWidth: w, clientHeight: h } = this.#root;
    // Large text or a small window leaves no room for names beside the trunk, or too little for the words.
    // The trail then shows its knots only.
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
    this.#root.toggleAttribute("data-tight", w * 0.25 - 105 < 6.8 * rem || w * 0.69 - 15.5 * rem < 22 * rem);
    this.#root.toggleAttribute("data-large", rem > 18);
    const foot = this.#foot ? h - this.#foot.offsetTop : 0, gap = Math.round(h * 0.85);
    this.#size = { w: Math.max(1, w), h: Math.max(1, h), gap };
    this.#root.style.setProperty("--foot", `${foot}px`);
    this.#root.style.setProperty("--gap", `${gap}px`);
    REACHES.forEach((reach, i) => {
      const seen = view(i, w / h || 1), { x, unit } = project(seen, seen.stop.seat);
      this.#root.style.setProperty(`--room-${i}`, `${Math.round((x - reach * unit) * h)}px`);
    });
  }

  /** Stiffness and damping for a way of so many stops. A long way takes longer, or the whole tree would rush by. */
  #pace(stops: number): void {
    const slow = 1 / (1 + 0.14 * Math.max(0, stops - 1));
    this.#springs.tune(CAMERA, 13 * slow * slow, 7.2 * slow);
    this.#springs.tune(TIP, 21 * slow * slow, 9 * slow);
  }

  /** Where Tip is on his way up, in stops. */
  get #along(): number {
    const { value } = this.#springs, camera = value[CAMERA]!;
    return camera + AHEAD * Math.tanh((value[TIP]! - camera) / AHEAD);
  }

  #aim(): void {
    const { target, value } = this.#springs;
    target[GOAL] = this.#stop;
    target[CAMERA] = target[TIP] = value[GOAL]!;
  }

  /** Everything is where it was going. */
  #arrive(): void {
    this.#springs.value[GOAL] = this.#stop;
    this.#aim();
    this.#springs.settle();
  }

  #sway(x: number, y: number): void {
    if (this.still) x = y = 0;
    const { target } = this.#springs;
    target[SWAY_X] = clamp(x, -1, 1) * REACH[0];
    target[SWAY_Y] = clamp(y, -1, 1) * REACH[1];
    this.#wake();
  }

  #perform(): void {
    const { phase, holds } = this.#act;
    this.#dress();
    this.tip.setPhase(phase);
    if (holds) void this.tip.play("hold_up", { side: "left", prop: holds });
  }

  /** How Tip sits at this stop, and what he has with him. */
  #dress(): void {
    const { pose, prop }: { pose?: Partly; prop?: Prop } = STANCES[this.#stop] ?? {};
    this.tip.setStance(pose ?? null);
    this.tip.setProp(prop ?? null);
  }

  #jump(): void {
    cancelAnimationFrame(this.#raf);
    this.#raf = 0;
    const { value } = this.#springs, travelled = this.#travel || this.#cameraMoves || value[CAMERA] !== this.#stop;
    this.#travel = this.#cameraMoves = this.#flies = false;
    this.#words.style.willChange = "";
    this.#arrive();
    this.#picture();
    if (travelled) this.#perform();
    this.#render();
    if (travelled) this.onArrive(this.#stop);
  }

  /** The Reduce Motion transition: the old picture fades out over the new one. */
  #dissolve(): void {
    const { w, h } = this.#size, copy = document.createElement("canvas");
    copy.width = w * this.#density;
    copy.height = h * this.#density;
    const into = copy.getContext("2d");
    if (this.#shown && this.#forest) {
      // The old Tip goes with the old picture, and the new one comes with the new.
      this.#render(true);
      this.#seat.animate?.([{ opacity: 0 }, { opacity: 1 }], { duration: 120 });
      into?.drawImage(this.#forest.canvas, 0, 0, copy.width, copy.height);
    } else if (this.#still.complete && this.#still.naturalWidth) {
      const { naturalWidth: a, naturalHeight: b } = this.#still, k = Math.max(copy.width / a, copy.height / b), tree = view(this.#stop, 1.5).tree;
      into?.drawImage(this.#still, (copy.width - a * k) * tree, (copy.height - b * k) / 2, a * k, b * k);
    }
    this.#scene.append(copy);
    fadeAway(copy, 120);
  }

  /** After a climb that was not smooth the picture gets fewer pixels. */
  #ease(): void {
    const { pictures, took } = this.#climbed;
    this.#climbed = { pictures: 0, took: 0 };
    if (pictures < 20 || took / pictures < SLOW || this.#pixels <= LEAST) return;
    const { w, h } = this.#size;
    this.#pixels = Math.max(LEAST, w * h * this.#density ** 2 * 0.65);
    this.#dirty = true;
  }

  /** The leaves stir again for a while. */
  #breathe(): void {
    if (this.still) return;
    this.#stir = performance.now();
    this.#wake();
  }

  /** How much the leaves stir at this moment. */
  #wind(now: number): number {
    const age = now - this.#stir;
    return !this.#stir || this.still || age > STIR ? 0 : smooth(0, RISE, age) * (1 - smooth(STIR - FALL, STIR, age));
  }

  #invalidate(): void {
    this.#dirty = true;
    this.#wake();
  }

  #wake(): void {
    if (this.#raf || this.#dead) return;
    // Out of sight there are no frames, and whatever changes is drawn on the way back.
    if (document.hidden) return;
    this.#last = 0;
    this.#raf = requestAnimationFrame(this.#tick);
  }

  #tick = (now: number): void => {
    this.#raf = 0;
    const dt = this.#last ? clamp((now - this.#last) / 1000, 0, 0.05) : 1 / 120;
    if (this.#cameraMoves && this.#last) { this.#climbed.pictures++; this.#climbed.took += now - this.#last; }
    this.#last = now;
    this.#aim();
    const moving = this.#springs.step(dt, 0.0004), { value } = this.#springs, clock = performance.now();
    if (this.#stir && clock - this.#stir > STIR) { this.#stir = 0; this.#dirty = true; }
    const stirs = this.#stir > 0 && this.#shown;
    if (stirs) this.#breeze += dt;
    // Leaves alone are slow enough for half the frames.
    if (moving || this.#dirty || (stirs && clock - this.#drawn > 30)) this.#render();
    if (this.#travel && Math.abs(this.#stop - this.#along) < 0.10) {
      this.#travel = false;
      this.#perform();
    }
    if (this.#flies && Math.abs(this.#stop - this.#along) < SEATED) {
      this.#flies = false;
      this.#springs.velocity[PRESSED] = 3.4;
    }
    if (this.#cameraMoves && Math.abs(this.#stop - value[CAMERA]!) < 0.0015) {
      this.#cameraMoves = false;
      this.#words.style.willChange = "";
      this.#picture();
      this.#ease();
      this.#breathe();
      this.onArrive(this.#stop);
    }
    if (moving || stirs || this.#dirty) this.#raf ||= requestAnimationFrame(this.#tick);
  };

  get #density(): number {
    const { w, h } = this.#size;
    return Math.min(2, Math.max(1, devicePixelRatio || 1), Math.sqrt(this.#pixels / (w * h)));
  }

  get #view(): View {
    const { value } = this.#springs, { w, h } = this.#size;
    return view(value[CAMERA]!, w / h, [value[SWAY_X]!, value[SWAY_Y]!]);
  }

  /** Whether Tip is in front of the page instead of in the tree. */
  get #front(): boolean {
    return this.still || this.#from !== null || this.#springs.value[OUT_X]! > 0.001 || this.#springs.value[OUT_Y]! > 0.001;
  }

  /** Puts the words and Tip's box where they belong. Returns where he stands in the forest. */
  #write(): { place: number[]; seen: View } {
    const { value } = this.#springs, { h, gap } = this.#size, seen = this.#view, way = wayAt(this.#along);
    this.#words.style.transform = `translate3d(0, ${(value[CAMERA]! * gap).toFixed(2)}px, 0)`;
    const home = project(seen, way.at);
    let { x, feet, size } = this.#from ?? { x: home.x * h, feet: home.y * h, size: home.unit * BOX * h };
    let place = placeOf(way);
    if (this.#spot && this.#front) {
      x = mix(x, this.#spot.x, value[OUT_X]!);
      feet = mix(feet, this.#spot.feet, value[OUT_Y]!);
      size = mix(size, this.#spot.size, value[OUT_X]!);
      place = this.#moved(seen, way.at, x, feet, size, 0, way.yaw, way.up);
    }
    const s = size / SIZE;
    this.#seat.style.transform = `translate3d(${(x - size / 2).toFixed(2)}px, ${(feet - size * FEET).toFixed(2)}px, 0) scale(${s.toFixed(4)})`;
    // A leap moves his drawing inside that box. In the forest he comes a little nearer meanwhile, clear of the boughs.
    if (this.tip?.element.style.transform) {
      const box = this.tip.element.getBoundingClientRect(), from = this.#root.getBoundingClientRect(), wide = box.width;
      const [px, py] = [box.left - from.left + wide / 2, box.top - from.top + wide * FEET], far = Math.hypot(px - x, py - feet) / h;
      place = this.#moved(seen, way.at, px, py, wide, 3 * smooth(0, 0.35, far), way.yaw, way.up);
      if (py < -0.08 * h) this.#gone?.();
    }
    // A landing presses him together for a moment: lower, and a little wider.
    const low = value[PRESSED]!;
    if (low !== 0) place = place.map((n, i) => (i % 4 === 2 ? n * (1 - low) : i % 4 === 3 ? n : n * (1 + low * 0.45)));
    return { place, seen };
  }

  /** Tip at a place of the window with a size in pixels, `nearer` units in front of where he was. */
  #moved(seen: View, was: V3, x: number, feet: number, size: number, nearer: number, yaw: number, up: V3): number[] {
    const { h } = this.#size, like: V3 = [was[0] - seen.ahead[0] * nearer, was[1] - seen.ahead[1] * nearer, was[2] - seen.ahead[2] * nearer];
    const at = unproject(seen, x / h, feet / h, like);
    return placeOf({ at, yaw, up }, size / (project(seen, at).unit * BOX * h));
  }

  /** `inside`: Tip is painted in the forest, also where he is usually in front of the page. */
  #render(inside = false): void {
    this.#dirty = false;
    const { place } = this.#write(), forest = this.#forest, drawn = this.#shot;
    if (!forest?.stage.ready || !drawn) return;
    const now = performance.now(), { value } = this.#springs, { w, h } = this.#size, front = this.#front && !inside, { shot, canvas } = drawn;
    const look: Look = {
      t: value[CAMERA]!, sway: [value[SWAY_X]!, value[SWAY_Y]!], scheme: this.#scheme, width: w, height: h, density: this.#density, time: this.#breeze, stir: this.#wind(now), acorns: this.#acorns,
    };
    this.#drawn = now;
    const tip = { shot, place };
    if (front) {
      const box = canvas.getBoundingClientRect(), from = this.#root.getBoundingClientRect();
      // Once his mitt has taken over, his last picture fades by itself.
      if (this.#visible && box.width > 0) forest.drawOver(look, tip, canvas, box.left - from.left, box.top - from.top, box.width);
    } else if (canvas.width > 1) canvas.width = canvas.height = 1;
    // Away from his seat he throws no shadow on it.
    const seated = this.#visible && !(front && this.#spot && (this.#from || value[OUT_X]! > 0.001));
    forest.draw(look, seated ? tip : null, front);
  }
}
