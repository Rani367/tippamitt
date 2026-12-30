import { Cadence } from "../companion/cadence.ts";
import { arch } from "../companion/hollow.ts";
import type { Leap } from "../shared/bridge.ts";
import { clamp } from "../shared/space.ts";
import { Airborne } from "../shared/tip/airborne.ts";
import { openStage } from "../shared/tip/figure.ts";
import { Tip } from "../shared/tip/index.ts";
import type { Cut } from "../shared/tip/outline.ts";
import type { Shot, Stage } from "../shared/tip/stage.ts";
import { Flight, type Seen, type Way } from "./flight.ts";
import { Leaves } from "./leaves.ts";
import "./flight.css";

/** The size that he is drawn for in the tour, in points, so that his fur is the same before and after. */
const SIZE = 230;
/** The largest picture of him, in pixels. Nearer than that he is drawn a little softer, and he is fast then. */
const MOST = 1536;
/** His shadow is a picture of him this small, in pixels, that is drawn large and soft. */
const SHADE = 64, ROOM = 16;
/** How far even steps may stray from the clock, in seconds. */
const STRAYS = 0.03;
/** As long as `.is-cut` takes, in milliseconds. */
const FADE = 100;
/** Above this many points for a unit he is so far from the desktop that his shadow gets no softer. */
const HIGH = 190;

/** The clear layer over the display, for the seconds in which Tip is between his tree and the notch. */
export class Layer {
  readonly #tell: (state: "seen" | "over") => void;
  readonly #stage: Stage;
  readonly #air: Airborne;
  readonly #leaves: Leaves;
  readonly #root = document.createElement("div");
  readonly #canvas = document.createElement("canvas");
  readonly #shadow = document.createElement("canvas");
  readonly #hollow = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  readonly #edge = document.createElementNS("http://www.w3.org/2000/svg", "path");
  readonly #tip: Tip;
  readonly #cadence = new Cadence();
  #shot: Shot | null = null;
  #flight: Flight | null = null;
  #began = 0;
  #size = { width: 0, height: 0 };
  #at = 0;
  #pictures = 0;

  /** Null where there is no WebGL. Its programs are made before they are needed. Only the first picture takes a little longer, and he still holds still then. */
  static async open(into: HTMLElement, tell: (state: "seen" | "over") => void): Promise<Layer | null> {
    const stage = await openStage();
    if (!stage) return null;
    const air = new Airborne(stage), leaves = new Leaves(stage);
    await air.prepare(MOST);
    await leaves.prepare();
    return new Layer(into, stage, air, leaves, tell);
  }

  private constructor(into: HTMLElement, stage: Stage, air: Airborne, leaves: Leaves, tell: (state: "seen" | "over") => void) {
    this.#tell = tell;
    this.#stage = stage;
    this.#air = air;
    this.#leaves = leaves;
    this.#root.className = "flight";
    this.#root.setAttribute("aria-hidden", "true");
    this.#root.hidden = true;
    this.#canvas.className = "flight-tip";
    this.#canvas.width = this.#canvas.height = MOST;
    this.#shadow.width = this.#shadow.height = SHADE + 2 * ROOM;
    this.#hollow.classList.add("flight-hollow");
    this.#hollow.append(this.#edge);
    this.#root.append(this.#shadow, ...leaves.pictures, this.#hollow, this.#canvas);
    into.append(this.#root);
    // He is led from picture to picture, and only his shape is asked for here.
    const drawer = { joints: stage.joints, ready: true, watch: () => () => {}, draw: (shot: Shot): void => { this.#shot = shot; } };
    this.#tip = new Tip(document.createElement("div"), { size: SIZE, reducedMotion: false, drawer: Promise.resolve(drawer) });
  }

  start({ began, start }: Leap, way: Way): void {
    this.#air.light = this.#leaves.light = start.light;
    // Led from now on, or he would go on with something of his own until the first picture.
    this.#tip.state = start.state;
    this.#tip.lead(0, {}, () => {});
    this.#flight = new Flight(start, way);
    this.#began = began;
    this.#size = way;
    this.#pictures = 0;
    this.#cadence.start();
    requestAnimationFrame(this.#tick);
  }

  readonly #tick = (now: number): void => {
    if (!this.#flight) return;
    // Nothing can be drawn while the graphics card is away, and nobody may be told that he is here.
    if (!this.#stage.ready) return this.#end();
    // The window may still be on its way to the size of the display, and would cut him off.
    if (!this.#pictures && (innerWidth < Math.floor(this.#size.width) || innerHeight < Math.floor(this.#size.height))) return void requestAnimationFrame(this.#tick);
    try {
      this.#go(this.#flight, now);
    } catch (cause) {
      // A picture that nobody moves any more must not stay in front of the desktop.
      this.#end();
      throw cause;
    }
  };

  #go(flight: Flight, now: number): void {
    // The steps are even, but he is never far from the moment that it is: the music does not wait for him.
    const next = this.#at + this.#cadence.step(now), is = (Date.now() - this.#began) / 1000;
    this.#at = this.#pictures && Math.abs(next - is) < STRAYS ? next : is;
    flight.to(this.#at, this.#tip);
    if (flight.over) return this.#end();
    this.#draw(flight);
    this.#root.hidden = false;
    // The one before the last is on the display by now.
    if (++this.#pictures === 3) this.#tell("seen");
    requestAnimationFrame(this.#tick);
  }

  /** He is wanted at home at once, and fades out where he is. */
  cut(): void {
    if (!this.#flight) return this.#end();
    this.#root.classList.add("is-cut");
    setTimeout(() => this.#end(), FADE);
  }

  #end(): void {
    this.#flight = null;
    this.#root.hidden = true;
    this.#tell("over");
  }

  #draw(flight: Flight): void {
    const { seen } = flight, shot = this.#shot;
    if (!shot) return;
    const sharp = Math.min(2, Math.max(1, devicePixelRatio || 1)), whole = this.#air.around(shot, seen), density = Math.min(sharp, (MOST - 2) / Math.max(whole.width, whole.height));
    // On whole pixels of the display, as in the tour.
    const x = seen.x * density, y = seen.y * density, left = Math.floor(x + whole.left * density), top = Math.floor(y + whole.top * density);
    const cut: Cut = { left: left - x, top: top - y, width: Math.ceil(whole.width * density) + 1, height: Math.ceil(whole.height * density) + 1 };
    this.#air.draw(shot, { ...seen, unit: seen.unit * density }, cut, this.#canvas.getContext("2d")!);
    this.#canvas.style.transform = `translate(${left / density}px, ${top / density}px) scale(${1 / density})`;
    this.#cast(seen, cut, density, flight.outside);
    this.#leaves.draw(flight);

    const { width, height } = flight.hole, middle = flight.home, open = clamp((height - middle.height) / 70, 0, 1);
    this.#edge.setAttribute("d", height < 1 ? "" : arch(width, height, open, middle.x, 0));
    this.#hollow.style.setProperty("--depth", open.toFixed(3));
  }

  /** What is below him gets his shadow: softer and further away from him the higher he is. */
  #cast({ x, y, unit }: Seen, { left, top, width, height }: Cut, density: number, strength: number): void {
    this.#shadow.style.opacity = (0.34 * strength).toFixed(3);
    if (!strength) return;
    const into = this.#shadow.getContext("2d")!, k = SHADE / Math.max(width, height), high = clamp(unit / HIGH, 0, 1);
    into.globalCompositeOperation = "copy";
    into.imageSmoothingQuality = "high";
    into.drawImage(this.#canvas, 0, 0, width, height, ROOM, ROOM, width * k, height * k);
    into.globalCompositeOperation = "source-in";
    into.fillStyle = "#0c101c";
    into.fillRect(0, 0, SHADE + 2 * ROOM, SHADE + 2 * ROOM);
    const grown = 1 / k / density, off = unit * (0.12 + 0.42 * high);
    this.#shadow.style.filter = `blur(${(1.2 + 2.2 * high).toFixed(2)}px)`;
    this.#shadow.style.transform = `translate(${x + left / density - ROOM * grown + off * 0.25}px, ${y + top / density - ROOM * grown + off}px) scale(${grown})`;
  }
}
