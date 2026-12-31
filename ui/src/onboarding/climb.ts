import { type Flight, FLIGHT, OFF, type Start } from "../flight/flight.ts";
import { add, axesOf, type Body, clamp, type Cut, dot, type Forest, forestStill, LAST, type Look, mix, openForest, placeOf, PLACES, project, type Scheme, smooth, sub, UP, unproject, type V3, view, type View, WAIST } from "../shared/forest/index.ts";
import { turnOf } from "../shared/space.ts";
import { onTextSize } from "../shared/text-size.ts";
import { type Drawer, MARGIN } from "../shared/tip/figure.ts";
import { TOSSED } from "../shared/tip/gestures.ts";
import { type Partly, type PlayOptions, type Prop, Tip, type TipPhase } from "../shared/tip/index.ts";
import { Springs } from "../shared/tip/spring.ts";
import { goHome, inSight, pause } from "./home.ts";
import { type Moment, tell as tellAll, TOUR } from "./moments.ts";
import { type Stance, STANCES } from "./stances.ts";
import { Travel } from "./travel.ts";

/** What Tip does once it has arrived. */
export interface Act {
  phase: TipPhase;
  /** Held up in the mitt nearest the words. */
  holds?: NonNullable<PlayOptions["prop"]>;
}

/** What is different where the same tree is the home of the app and not a tour. */
export interface Manners {
  /** How he sits at each stop. */
  stances?: Partial<Record<number, Stance>>;
  /** Who hears what happens here. The app is silent. */
  tell?: (moment: Moment) => void;
  /** How much the eye moves with the pointer, as a share of the tour's. */
  sway?: number;
  /** Where the words end, in pixels from the left. The tree makes room for them. Left out, they end where it stands. */
  words?: () => number;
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
const REACHES = [0.75, 1.05, 1.2, 0.95, 1.25, 1.2] as const;
/** So far he reaches to the left while he sleeps, in units, and so far the tree moves over at most, as a share of the width. */
const CURLED = 1.15, MOST = 0.16;
/** Springs: the eye, in units, and Tip on his way to a spot on the page. */
const SWAY_X = 0, SWAY_Y = 1, OUT_X = 2, OUT_Y = 3;
/** How far the eye moves with the pointer, in units. Tip is two of them tall. */
const REACH = [0.34, 0.16] as const;
/** How long the leaves stir after an arrival, in milliseconds, and how long that takes to begin and to end. */
const STIR = 24_000, RISE = 1500, FALL = 5000;
/** Pixels of the forest for a CSS pixel, and in all. It is soft and stands still, so nobody misses the rest. Tip has all that the screen can show. */
const FOREST = 1.3, PIXELS = 2e6;
/** Slower than this from picture to picture, in milliseconds, a climb is not smooth. The next one then has fewer pixels, down to the least. */
const SLOW = 22, LEAST = 0.9e6;
/** Leaves and breath are slow enough for a picture every so many milliseconds. */
const EASY = 30;
/** Room around Tip's box while an acorn flies out of it, as a share of its size. */
const WIDE = 0.75;
const FADE = 260;
/** With Reduce Motion he fades out of his tree, in milliseconds. */
const GOES = 160;

export const clampStop = (stop: number): number => clamp(Math.round(stop) || 0, 0, TOUR.length - 1);

/** Fades something out and takes it off the page, also when no frames are running. */
function fadeAway(part: HTMLElement, duration: number): void {
  part.animate?.([{ opacity: 1 }, { opacity: 0 }], { duration, fill: "forwards" });
  setTimeout(() => part.remove(), duration);
}

/**
 * Moves the camera and Tip up and down the tree. A new stop can be asked for at any moment. Nothing runs at rest.
 */
export class Climb {
  readonly tip: Tip;
  /** Called when the camera has come to rest at a stop. */
  onArrive: (stop: number) => void = () => {};
  onResize: () => void = () => {};
  readonly #stances: Partial<Record<number, Stance>>;
  readonly #tell: (moment: Moment) => void;
  readonly #share: number;
  readonly #ends: (() => number) | undefined;
  readonly #root: HTMLElement;
  readonly #scene: HTMLElement;
  /** The words that go up and down with the camera, in the tour. */
  readonly #words: HTMLElement | null;
  readonly #seat: HTMLElement;
  readonly #foot: HTMLElement | null;
  readonly #still = document.createElement("img");
  /** Tip in the tree, over the forest and as sharp as the screen. */
  readonly #live = document.createElement("canvas");
  readonly #travel: Travel;
  readonly #springs = new Springs([0, 0, 0, 0]);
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
  /** On his way to another stop. */
  #away = false;
  /** Still at it, also in the moment after he has landed. */
  #climbs = false;
  /** From then on he may wonder who comes near him, once. By then he has said hello. */
  #wonders: number | null = performance.now() + 60_000;
  /** He has been called home, and since when he is on his way. */
  #leaves = false;
  #flight: { flight: Flight; began: number } | null = null;
  /** Waits for him to be out of the window. */
  #gone: (() => void) | null = null;
  #cameraMoves = false;
  #acorns = 0;
  /** An acorn is in the air until then. */
  #tossed = 0;
  #stir = 0;
  #breeze = 0;
  /** Something has changed, or only his breath. */
  #dirty = false;
  #soft = false;
  #shown = false;
  #dead = false;
  #raf = 0;
  #last = 0;
  #drawn = 0;
  #pixels = PIXELS;
  /** Pictures of this climb, and how long they took together. */
  #climbed = { pictures: 0, took: 0 };

  constructor(root: HTMLElement, stop: number, { stances = STANCES, tell = tellAll, sway = 1, words }: Manners = {}) {
    this.#ends = words;
    this.#stances = stances;
    this.#tell = tell;
    this.#share = sway;
    this.#root = root;
    this.#stop = clampStop(stop);
    this.#travel = new Travel(PLACES[this.#stop]!);
    this.#scene = root.querySelector<HTMLElement>(".climb-scene")!;
    this.#words = root.querySelector<HTMLElement>(".climb-words");
    this.#seat = root.querySelector<HTMLElement>(".climb-tip")!;
    this.#foot = root.querySelector<HTMLElement>(".climb-foot");
    this.#still.alt = "";
    this.#still.draggable = false;
    this.#scene.append(this.#still);
    this.#live.className = "climb-live";
    this.#live.width = this.#live.height = 1;
    this.#seat.after(this.#live);
    this.#springs.tune(SWAY_X, 26, 10.2);
    this.#springs.tune(SWAY_Y, 26, 10.2);
    this.#springs.tune(OUT_X, 90, 19);
    this.#springs.tune(OUT_Y, 40, 12.6);
    this.#measure();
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
      this.#notice(e.clientX, e.clientY);
      if (!this.#leaves) this.tip.lookAt({ x: e.clientX, y: e.clientY });
      this.#sway((e.clientX / this.#size.w) * 2 - 1, 1 - (e.clientY / this.#size.h) * 2);
    }, { signal, passive: true });
    document.documentElement.addEventListener("pointerleave", () => { this.tip.lookAt(null); this.#sway(0, 0); }, { signal });
    this.#dark.addEventListener("change", () => { this.#picture(); this.#invalidate(); }, { signal });
    this.#reduce.addEventListener("change", () => { this.#sway(0, 0); this.#jump(); this.#invalidate(); }, { signal });
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) return this.#jump();
      this.#breathe();
      // Tip puts things down while nobody can see it.
      if (!this.#away && this.#act.holds) this.#perform();
    }, { signal });
    this.#tell({ type: "stop", stop: TOUR[this.#stop]! });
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
    this.#live.remove();
    this.#tell({ type: "over" });
  }

  /** What Tip does at this stop. On the way there it climbs, and starts when it lands. */
  act(act: Act): void {
    this.#act = act;
    if (!this.#away) this.#perform();
  }

  /** The store in the trunk holds this many acorns, up to ten. Tip throws in the ones that come while he is beside it. */
  store(acorns: number): void {
    const before = this.#acorns;
    if (acorns === before) return;
    const put = (): void => {
      if (this.#dead) return;
      this.#acorns = acorns;
      if (acorns > before) this.#tell({ type: "acorn", count: acorns });
      this.#invalidate();
    };
    if (acorns < before || TOUR[this.#stop] !== "settling" || this.#away || this.still || !this.#shown || document.hidden) return put();
    this.#tossed = performance.now() + TOSSED;
    setTimeout(put, TOSSED);
    void this.tip.play("toss");
  }

  goTo(stop: number): void {
    const next = clampStop(stop);
    if (next === this.#stop) return;
    const from = this.#stop;
    this.#stop = next;
    this.#travel.to(PLACES[next]!);
    this.#tossed = Math.min(this.#tossed, performance.now());
    this.#spot = this.#from = null;
    // He climbs in the tree, also when he was in front of the page a moment ago.
    const { target, value, velocity } = this.#springs;
    for (const i of [OUT_X, OUT_Y]) target[i] = value[i] = velocity[i] = 0;
    this.#visible = true;
    this.#leaves = false;
    this.#seat.classList.remove("is-out", "is-gone");
    // Still pictures cannot climb either.
    if (this.still || document.hidden || !this.#shown) {
      if (!document.hidden) this.#dissolve();
      return this.#jump();
    }
    this.#away = this.#cameraMoves = true;
    this.#tell({ type: "climb", way: next > from ? "up" : "down", from: TOUR[from]!, to: TOUR[next]! });
    if (this.#words) this.#words.style.willChange = "transform";
    this.tip.setStance(null);
    this.tip.setProp(null);
    this.tip.setPhase("resting");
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

  /** He goes home, see `goHome`. Where there is no flight he fades out of his tree. */
  async leave(skip: AbortSignal): Promise<number> {
    await inSight(skip);
    if (this.still || document.hidden || !this.#shown) {
      this.show(false);
      await pause(GOES, skip);
      return 0;
    }
    let start: Start;
    return goHome({
      start: () => {
        // From here on the pointer moves neither him nor the picture, or the two windows would not agree about where he is.
        const { target, value, velocity } = this.#springs;
        for (const i of [SWAY_X, SWAY_Y]) { target[i] = value[i]!; velocity[i] = 0; }
        this.#leaves = true;
        this.tip.lookAt(null);
        // He holds still, and is drawn as he is now.
        this.tip.lead(0, {}, () => {});
        this.tip.show(1, () => {});
        return (start = this.#start);
      },
      leads: (flight, began) => {
        this.#flight = flight && { flight, began };
        if (flight) this.tip.state = start.state;
        else this.tip.release();
        this.#invalidate();
      },
      hides: () => {
        // The same Tip is in front of this one, on the display. Only his shadow stays with the tree until he is off.
        this.#visible = false;
        this.#seat.classList.add("is-gone");
        this.#invalidate();
      },
      fades: () => { this.#flight = null; this.show(false); },
      stirs: () => this.#breathe(),
      leaps: async (skip) => {
        const box = this.#root.getBoundingClientRect(), seat = this.#seat.getBoundingClientRect(), scale = seat.width / SIZE, { x, y } = this.at;
        // The notch is above the middle of the window for a window in the middle of the screen.
        const goal = { x: Math.max(box.left + 120, box.left + box.width * 0.5), y: box.top - 190 };
        const gone = new Promise<void>((resolve) => { this.#gone = resolve; });
        await Promise.race([gone, pause(FLIGHT * 1000, skip), this.tip.play("leap", { to: { x: seat.left + SIZE / 2 + (goal.x - x) / scale, y: seat.top + SIZE / 2 + (goal.y - y) / scale }, scale: 0.7, duration: 1250 })]);
        this.#gone = null;
      },
    }, skip);
  }

  /** How he stands there and is seen, for the layer that goes on with him. */
  get #start(): Start {
    const seen = this.#view, { h } = this.#size, box = this.#root.getBoundingClientRect(), { at, turn } = this.#travel.body, d = sub(at, seen.eye), far = dot(d, seen.ahead), spot = project(seen, at);
    const own = (v: V3): V3 => [dot(v, seen.across), dot(v, seen.ahead), dot(v, seen.above)], [x, y, z] = axesOf(turn).map(own) as [V3, V3, V3];
    return {
      x: box.left + spot.x * h, y: box.top + spot.y * h, unit: spot.unit * h, far, beside: [dot(d, seen.across) / far, dot(d, seen.above) / far], turn: turnOf(x, y, z), light: this.#forest!.lightOn(this.#look), state: this.tip.state,
    };
  }

  /** Where he is in the forest while he leaves it. */
  #off(seen: View, { at: [x, y, z], turn }: Body): number[] {
    const world = ([a, b, c]: V3): V3 => add(add(add([0, 0, 0], seen.across, a), seen.ahead, b), seen.above, c), [p, q, r] = axesOf(turn).map(world) as [V3, V3, V3];
    return placeOf({ at: add(seen.eye, world([x, y, z])), turn: turnOf(p, q, r) });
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
    this.#travel.bark = forest.bark;
    const { stage } = forest, ready = (): boolean => stage.ready && this.#forest !== null;
    const tell = (): void => { for (const changed of [...this.#watchers]) changed(); };
    // The graphics card can take everything away. The stills stand in until the forest is loaded again.
    this.#abort.signal.addEventListener("abort", stage.watch(() => {
      if (!stage.ready) {
        this.#forest?.dispose();
        this.#forest = null;
        this.#shown = false;
        this.#live.width = this.#live.height = 1;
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
        if (this.#shown) {
          if (!this.tip.calm) return this.#invalidate();
          this.#soft = true;
          return this.#wake();
        }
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
    const url = forestStill(this.#travel.goal, this.#scheme);
    if (this.#still.getAttribute("src") !== url) this.#still.src = url;
    // The trunk keeps its place when the window has another shape than the picture.
    this.#still.style.objectPosition = `${(view(this.#travel.goal, 1.5).tree * 100).toFixed(1)}% 50%`;
    this.#still.style.transform = this.#ends ? `translateX(${(this.#travel.aside * 100).toFixed(2)}%)` : "";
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
    this.#travel.aspect = this.#size.w / this.#size.h;
    if (this.#ends) {
      const { aspect } = this.#travel, ends = this.#ends() / this.#size.w;
      this.#travel.over = Array.from({ length: LAST + 1 }, (_, place) => {
        const seen = view(place, aspect), { x, unit } = project(seen, seen.stop.seat);
        return clamp(ends - (x - CURLED * unit) / aspect, 0, MOST);
      });
    }
    this.#root.style.setProperty("--foot", `${foot}px`);
    this.#root.style.setProperty("--gap", `${gap}px`);
    REACHES.forEach((reach, i) => {
      const seen = view(PLACES[i]!, w / h || 1), { x, unit } = project(seen, seen.stop.seat);
      this.#root.style.setProperty(`--room-${i}`, `${Math.round((x - reach * unit) * h)}px`);
    });
  }

  /** Everything is where it was going. */
  #arrive(): void {
    this.#travel.settle();
    this.#springs.settle();
  }

  #notice(x: number, y: number): void {
    if (this.#wonders === null || performance.now() < this.#wonders || this.#away) return;
    const box = this.#seat.getBoundingClientRect();
    if (Math.hypot(x - box.left - box.width / 2, y - box.top - box.height / 2) > box.width / 2) return;
    this.#wonders = null;
    this.#tell({ type: "curious" });
  }

  #sway(x: number, y: number): void {
    if (this.#leaves) return;
    if (this.still) x = y = 0;
    const { target } = this.#springs;
    target[SWAY_X] = clamp(x, -1, 1) * REACH[0] * this.#share;
    target[SWAY_Y] = clamp(y, -1, 1) * REACH[1] * this.#share;
    this.#wake();
  }

  #perform(): void {
    const { phase, holds } = this.#act;
    this.#dress();
    this.tip.setPhase(phase);
    if (holds) void this.tip.play("hold_up", { side: "left", prop: holds });
  }

  /** How Tip sits at this stop, and what he has with him. After a landing he takes it up once his mitts are together again. */
  #dress(): void {
    const { pose, prop }: { pose?: Partly; prop?: Prop } = this.#stances[this.#stop] ?? {};
    this.tip.setStance(pose ?? null);
    this.tip.setProp(this.#climbs ? null : prop ?? null);
  }

  #jump(): void {
    cancelAnimationFrame(this.#raf);
    this.#raf = 0;
    const travelled = this.#away || this.#cameraMoves || this.#travel.camera !== this.#travel.goal;
    this.#away = this.#climbs = this.#cameraMoves = false;
    if (this.#words) this.#words.style.willChange = "";
    this.#arrive();
    this.tip.release();
    this.#picture();
    if (travelled) this.#perform();
    this.#render();
    if (travelled) this.#rested();
  }

  /** The camera has come to rest. */
  #rested(): void {
    this.#tell({ type: "stop", stop: TOUR[this.#stop]! });
    this.onArrive(this.#stop);
  }

  /** The Reduce Motion transition: the old picture fades out over the new one. */
  #dissolve(): void {
    const { w, h } = this.#size, copy = document.createElement("canvas");
    copy.width = w * this.#density;
    copy.height = h * this.#density;
    const into = copy.getContext("2d");
    if (this.#shown && this.#forest) {
      // The old Tip goes with the old picture, and the new one comes with the new.
      const box = this.#render(), k = this.#density;
      this.#seat.animate?.([{ opacity: 0 }, { opacity: 1 }], { duration: 120 });
      into?.drawImage(this.#forest.canvas, 0, 0, copy.width, copy.height);
      if (this.#visible && this.#shot) into?.drawImage(this.#shot.canvas, box.left * k, box.top * k, box.side * k, box.side * k);
    } else if (this.#still.complete && this.#still.naturalWidth) {
      const { naturalWidth: a, naturalHeight: b } = this.#still, k = Math.max(copy.width / a, copy.height / b), tree = view(this.#travel.goal, 1.5).tree;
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
    const dt = this.#last ? clamp((now - this.#last) / 1000, 0, 0.05) : 1 / 120;
    if (this.#cameraMoves && this.#last) { this.#climbed.pictures++; this.#climbed.took += now - this.#last; }
    this.#last = now;
    const { tip: climbs, camera } = this.#travel.step(dt, this.tip), rests = this.#climbs && !climbs, moving = this.#springs.step(dt, 0.0004) || climbs || camera, clock = performance.now();
    this.#climbs = climbs;
    if (this.#away && this.#travel.there) {
      this.#away = false;
      this.#perform();
    } else if (rests) this.#dress();
    if (this.#flight) {
      const { flight, began } = this.#flight;
      flight.to((Date.now() - began) / 1000, this.tip);
      this.#dirty = true;
      // Far from the tree he throws no shadow on it.
      if (flight.elapsed > OFF + FLIGHT / 2) this.#flight = null;
    } else if (!climbs) this.tip.release();
    for (const step of this.#travel.steps()) this.#tell(step === "landed" ? { type: step, stop: TOUR[this.#stop]! } : { type: step });
    if (this.#stir && clock - this.#stir > STIR) { this.#stir = 0; this.#dirty = true; }
    const stirs = this.#stir > 0 && this.#shown;
    if (stirs) this.#breeze += dt;
    if (moving || this.#dirty || ((stirs || this.#soft) && clock - this.#drawn > EASY)) this.#render();
    if (this.#cameraMoves && this.#travel.there && Math.abs(this.#travel.goal - this.#travel.camera) < 0.0015) {
      this.#cameraMoves = false;
      if (this.#words) this.#words.style.willChange = "";
      this.#picture();
      this.#ease();
      this.#breathe();
      this.#rested();
    }
    const goes = moving || (this.#stir > 0 && this.#shown) || this.#dirty || this.#soft;
    this.#raf = goes && !this.#dead ? requestAnimationFrame(this.#tick) : 0;
  };

  /** Pixels of the forest for a CSS pixel. */
  get #density(): number {
    const { w, h } = this.#size;
    return Math.min(FOREST, Math.max(1, devicePixelRatio || 1), Math.sqrt(this.#pixels / (w * h)));
  }

  get #view(): View {
    const { value } = this.#springs;
    return this.#travel.view([value[SWAY_X]!, value[SWAY_Y]!]);
  }

  /** Whether Tip is in front of the page instead of in the tree. */
  get #front(): boolean {
    return this.#from !== null || this.#springs.value[OUT_X]! > 0.001 || this.#springs.value[OUT_Y]! > 0.001;
  }

  /** Puts the words and Tip's box where they belong. Returns where he stands in the forest, and the part of the window that shows him. */
  #write(): { place: number[]; box: Box } {
    const { value } = this.#springs, { h, gap } = this.#size, seen = this.#view, { body } = this.#travel;
    if (this.#words) this.#words.style.transform = `translate3d(0, ${(this.#travel.camera * gap).toFixed(2)}px, 0)`;
    // His box stands upright around the middle of him, whichever way up he is.
    const home = project(seen, add(body.at, UP, -WAIST - 0.25 * (1 - axesOf(body.turn)[2][2])));
    let { x, feet, size } = this.#from ?? { x: home.x * h, feet: home.y * h, size: home.unit * BOX * h };
    let place = placeOf(body);
    if (this.#spot && this.#front) {
      x = mix(x, this.#spot.x, value[OUT_X]!);
      feet = mix(feet, this.#spot.feet, value[OUT_Y]!);
      size = mix(size, this.#spot.size, value[OUT_X]!);
      place = this.#moved(seen, body, x, feet, size, 0);
    }
    const s = size / SIZE;
    this.#seat.style.transform = `translate3d(${(x - size / 2).toFixed(2)}px, ${(feet - size * FEET).toFixed(2)}px, 0) scale(${s.toFixed(4)})`;
    // A leap moves his drawing inside that box. In the forest he comes a little nearer meanwhile, clear of the boughs.
    if (this.tip?.element.style.transform) {
      const box = this.tip.element.getBoundingClientRect(), from = this.#root.getBoundingClientRect(), wide = box.width;
      const [px, py] = [box.left - from.left + wide / 2, box.top - from.top + wide * FEET], far = Math.hypot(px - x, py - feet) / h;
      place = this.#moved(seen, body, px, py, wide, 3 * smooth(0, 0.35, far));
      [x, feet, size] = [px, py, wide];
      if (py < -0.08 * h) this.#gone?.();
    }
    if (this.#climbs && !this.#front) {
      const { x, y, side } = this.#travel.frame(seen);
      return { place, box: { left: (x - side / 2) * h, top: (y - side / 2) * h, side: side * h } };
    }
    const margin = performance.now() < this.#tossed ? WIDE : MARGIN;
    return { place, box: { left: x - size * (0.5 + margin), top: feet - size * (FEET + margin), side: size * (1 + 2 * margin) } };
  }

  /** Tip at a place of the window with a size in pixels, `nearer` units in front of where he was. */
  #moved(seen: View, { at, turn }: Body, x: number, feet: number, size: number, nearer: number): number[] {
    const { h } = this.#size, [, , up] = axesOf(turn), like = add(add(at, up, -WAIST), seen.ahead, -nearer);
    const stands = unproject(seen, x / h, feet / h, like), grown = size / (project(seen, stands).unit * BOX * h);
    return placeOf({ at: add(stands, up, WAIST * grown), turn }, grown);
  }

  /** What the forest shows now. */
  get #look(): Look {
    const { value } = this.#springs, { w, h } = this.#size;
    return {
      t: this.#travel.camera, sway: [value[SWAY_X]!, value[SWAY_Y]!], aside: this.#travel.aside, scheme: this.#scheme, width: w, height: h, density: this.#density, time: this.#breeze, stir: this.#wind(performance.now()), acorns: this.#acorns,
    };
  }

  #render(): Box {
    this.#dirty = this.#soft = false;
    const { place, box } = this.#write(), forest = this.#forest, drawn = this.#shot;
    if (!forest?.stage.ready || !drawn) return box;
    const front = this.#front, { shot } = drawn, look = this.#look, off = this.#flight, tip = { shot, place: off ? this.#off(this.#view, off.flight.body) : place };
    this.#drawn = performance.now();
    // Still pictures fade into each other in Tip's own box. Everything that moves is drawn on whole pixels of the screen.
    const canvas = this.still ? drawn.canvas : this.#live, other = this.still ? this.#live : drawn.canvas;
    if (other.width > 1) other.width = other.height = 1;
    // Once his mitt has taken over, his last picture fades by itself.
    if (this.#visible && box.side > 0) {
      const cut = this.#cut(box, forest.most(look)), into = canvas.getContext("2d");
      if (canvas.width !== cut.side) canvas.width = canvas.height = cut.side;
      if (canvas === this.#live) {
        const css = `${cut.side / cut.density}px`;
        if (canvas.style.width !== css) canvas.style.width = canvas.style.height = css;
        canvas.style.transform = `translate3d(${cut.left / cut.density}px, ${cut.top / cut.density}px, 0)`;
      }
      if (into) forest.drawTip(look, tip, into, cut, front);
    }
    // Away from his seat he throws no shadow on it.
    forest.draw(look, (this.#visible && !front) || off ? tip : null);
    return box;
  }

  /** The same box in pixels of the screen. Its size keeps to steps, so that a climb does not need a new canvas for every picture. */
  #cut({ left, top, side }: Box, most: number): Cut {
    const sharp = Math.min(2, Math.max(1, devicePixelRatio || 1));
    if (this.still) return { left: Math.round(left * sharp), top: Math.round(top * sharp), side: Math.min(most, Math.ceil(side * sharp)), density: Math.min(sharp, most / side) };
    const wanted = Math.ceil((side * sharp + 1) / 32) * 32, density = wanted > most ? Math.min(sharp, (most - 1) / side) : sharp;
    return { left: Math.floor(left * density), top: Math.floor(top * density), side: Math.min(wanted, most), density };
  }
}

/** A square on the page, in CSS pixels. */
interface Box { left: number; top: number; side: number }
