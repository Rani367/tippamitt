import { add, axesOf, type Bark, between, type Body, dot, mix, placeAbove, placeAt, placeOf, project, type View, view, WAIST } from "../shared/forest/index.ts";
import type { Tip } from "../shared/tip/index.ts";
import type { Touch } from "../shared/tip/limbs.ts";
import { PARAMS, REST } from "../shared/tip/pose.ts";
import { Springs } from "../shared/tip/spring.ts";
import { between as steps } from "../shared/forest/numbers.ts";
import { Climber, plant, STEP, type Step } from "./climber.ts";
import { stanceAt } from "./stances.ts";

/** Seconds that are none. */
const NONE = 1e-6;

/** Springs: where the camera should be, which softens every bound, and the camera itself, both in places of the forest, how far his tail reaches up and down, in units, and how far the trunk moves over, as a share of the width. */
const AIM = 0, CAMERA = 1, OVER = 2, UNDER = 3, ASIDE = 4;
/** The camera looks as far ahead of him as he comes in this many seconds, and at least so many units. There is less room below him than above. */
const AHEAD = { up: 0.12, down: 0.2 }, LEAST = 0.4;

/** So far he reaches from his middle over his head, below his feet and to the side, his tail beyond the last of its points, and to the right while it swings, in units. */
const HEAD = 1.32, FEET = 0.9, SIDE = 0.8, TIP = 0.3, STREAMS = 2.3;
/** This share of the picture stays free above and below him, and the camera feels it so much earlier. */
const EDGE = 0.035, FEELS = 0.065;
/** What is missing at an edge that leaves so much free. It comes in softly. */
const lacks = (free: number): number => { const n = EDGE - free; return n < -FEELS ? 0 : n > FEELS ? n : (n + FEELS) ** 2 / (4 * FEELS); };

/** All of him with his tail streaming behind him: so many units across, around a point so far below his middle. */
const WHOLE = 4.8, BELOW = 0.5;

/** How things are after a step. */
interface Moment { body: Body; camera: number; aside: number; holds: Climber["holds"] }

/** The way from one place of the forest to another: Tip climbs, and the camera follows him. A new goal can be given at any moment. */
export class Travel {
  readonly #springs: Springs;
  readonly climber: Climber;
  /** A picture is drawn between two steps. How far it is on the way from the one before the last to the last, and how things were before that. */
  #share = 1;
  #camera: number;
  #aside = 0;
  #before: Moment;
  #moving = { tip: false, camera: false };
  #steps: Step[] = [];
  /** Width over height of the window. */
  aspect = 1.5;
  /** So far the trunk always stands to the right of its usual place, for each place of the forest, as a share of the width. The app has more words than the tour. */
  over: readonly number[] = [];

  constructor(place: number) {
    this.#springs = new Springs([place, place, 0, 0, 0]);
    this.#springs.tune(AIM, 110, 21);
    this.#springs.tune(CAMERA, 60, 15.5);
    for (const side of [OVER, UNDER]) this.#springs.tune(side, 220, 29.7);
    this.#springs.tune(ASIDE, 60, 15.5);
    this.climber = new Climber(place, (at) => { const pose = { ...REST, ...stanceAt(at)?.pose }; return PARAMS.map((name) => pose[name]); });
    this.#camera = place;
    this.#before = this.#now;
  }

  set bark(bark: Bark) { this.climber.bark = bark; }
  get goal(): number { return this.climber.goal; }
  get camera(): number { return mix(this.#before.camera, this.#camera, this.#share); }
  /** How far the trunk moves over to make room for him, as a share of the width. */
  get aside(): number { return mix(this.#before.aside, this.#aside, this.#share) + this.#over(this.camera); }
  #over(place: number): number { const [i, f] = steps(place); return mix(this.over[i] ?? 0, this.over[i + 1] ?? 0, f); }
  /** What the camera sees now. `sway`: how far the eye has moved to the right and up. */
  view(sway: readonly [number, number] = [0, 0]): View { return view(this.camera, this.aspect, sway, this.aside); }
  get body(): Body {
    const { body } = this.climber, { at, turn } = this.#before.body, t = this.#share;
    return t === 1 ? body : { at: [mix(at[0], body.at[0], t), mix(at[1], body.at[1], t), mix(at[2], body.at[2], t)], turn: between(turn, body.turn, t) };
  }
  /** Which mitts and feet hold on, and where. In between two steps only what holds on before and after. */
  get holds(): (Touch | null)[] { return this.climber.holds.map((on, i) => (this.#share === 1 || on === this.#before.holds[i] ? on : null)); }
  /** He is on the seat where he should be, or has just touched it. */
  get there(): boolean { return this.climber.there; }
  /** Three rows of four numbers that put Tip where he is. */
  get place(): number[] { return placeOf(this.body); }

  /** The square of the picture that holds all of him while he climbs: its middle and its side, as shares of the height. */
  frame(seen: View): { x: number; y: number; side: number } {
    const { x, y, unit } = project(seen, add(this.body.at, axesOf(this.body.turn)[2], -BELOW));
    return { x, y, side: unit * WHOLE };
  }

  to(place: number): void {
    const { climber } = this, { value, velocity } = this.#springs, before = climber.way;
    climber.to(place);
    // If he turns round, the camera does so with him and goes no further ahead, or he would leave the picture.
    if (climber.way !== before) { value[AIM] = value[CAMERA]!; velocity[AIM] = 0; }
  }
  /** What has happened since the last time. */
  steps(): Step[] {
    const all = this.#steps;
    this.#steps = [];
    return all;
  }

  /** Goes on by so many seconds and draws Tip there. Tells whether he and whether the camera still moves. */
  step(dt: number, tip: Pick<Tip, "lead" | "show">): { tip: boolean; camera: boolean } {
    let left = dt - (1 - this.#share) * STEP;
    for (; left > NONE; left -= STEP) {
      this.#before = this.#now;
      this.#moving = this.#step(tip);
      if (!this.#moving.tip && !this.#moving.camera) left = STEP;
    }
    this.#share = left < -NONE ? 1 + left / STEP : 1;
    if (this.#moving.tip) tip.show(this.#share, (pose) => plant(pose, this.place, this.holds));
    return this.#moving;
  }

  get #now(): Moment { return { body: this.climber.body, camera: this.#camera, aside: this.#aside, holds: this.climber.holds }; }

  #step(led: Pick<Tip, "lead">): { tip: boolean; camera: boolean } {
    const { climber } = this, { target, value } = this.#springs;
    climber.eye = view(this.#camera, this.aspect, [0, 0], this.#over(this.#camera)).eye;
    const tip = climber.step();
    // His limbs and the place where he is belong to the same moment, or his mitts would slip on the bark.
    if (tip) led.lead(STEP, climber.aim(), (pose) => climber.hold(pose));
    this.#steps.push(...climber.steps());
    const ahead = placeAt(climber.next + climber.way * (LEAST + (climber.way > 0 ? AHEAD.up : AHEAD.down) * climber.pace)), { goal, way } = climber;
    target[AIM] = way > 0 ? Math.min(ahead, goal) : Math.max(ahead, goal);
    target[CAMERA] = this.#sees(value[AIM]!);
    const camera = this.#springs.step(STEP, 0.0004);
    this.#camera = this.#sees(value[CAMERA]!);
    const seen = view(this.#camera, this.aspect, [0, 0], this.#over(this.#camera)), { at, turn } = climber.body, { x, y, unit } = project(seen, at), leans = Math.max(0, dot(axesOf(turn)[2], seen.across));
    const tail = climber.tail.map((p) => project(seen, p)), far = (way: (p: { x: number; y: number }) => number): number => Math.max(0, ...tail.map(way)) / unit;
    target[OVER] = far((p) => y - p.y);
    target[UNDER] = far((p) => p.y - y);
    const aside = (reach: number): number => -lacks(this.aspect - x - reach * unit) / this.aspect, body = mix(SIDE, HEAD, leans);
    target[ASIDE] = aside(climber.there ? body : STREAMS);
    this.#aside = Math.min(aside(body), value[ASIDE]!);
    return { tip, camera };
  }

  /** The place of the camera, moved so far that all of him and his tail is in the picture, whatever he does. */
  #sees(place: number): number {
    const { at, turn } = this.climber.body, { y, unit } = project(view(place, this.aspect), at), up = axesOf(turn)[2][2], { value } = this.#springs;
    const over = mix(FEET, HEAD, (1 + up) / 2), under = Math.max(mix(HEAD, FEET, (1 + up) / 2), this.climber.sole + FEET - WAIST);
    const units = (lacks(y - Math.max(over, value[OVER]! + TIP) * unit) - lacks(1 - y - Math.max(under, value[UNDER]! + TIP) * unit)) / unit;
    return units ? placeAbove(place, units) : place;
  }

  /** Everything is where it was going. */
  settle(): void {
    this.climber.settle();
    this.#springs.target.set([this.goal, this.goal, 0, 0, 0]);
    this.#springs.settle();
    this.#camera = this.goal;
    this.#aside = 0;
    this.#share = 1;
    this.#steps = [];
  }
}
