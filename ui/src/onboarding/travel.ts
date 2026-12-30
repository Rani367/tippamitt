import { add, axesOf, type Bark, type Body, placeAt, placeOf, project, type View, view } from "../shared/forest/index.ts";
import { PARAMS, type Partly, REST } from "../shared/tip/pose.ts";
import { Springs } from "../shared/tip/spring.ts";
import { Climber, type Step } from "./climber.ts";
import { stanceAt } from "./stances.ts";

/** Springs, in places of the forest: where the camera should be, which softens every bound, and the camera itself. */
const AIM = 0, CAMERA = 1;
/** The camera looks as far ahead of him as he comes in this many seconds, and at least so many units. There is less room below him than above. */
const AHEAD = { up: 0.12, down: 0.2 }, LEAST = 0.4;

/** All of him with his tail streaming behind him: so many units across, around a point so far below his middle. */
const WHOLE = 4.8, BELOW = 0.5;

/** The way from one place of the forest to another: Tip climbs, and the camera follows him. A new goal can be given at any moment. */
export class Travel {
  readonly #springs: Springs;
  readonly climber: Climber;
  /** Width over height of the window. */
  aspect = 1.5;

  constructor(place: number) {
    this.#springs = new Springs([place, place]);
    this.#springs.tune(AIM, 110, 21);
    this.#springs.tune(CAMERA, 60, 15.5);
    this.climber = new Climber(place, (at) => { const pose = { ...REST, ...stanceAt(at)?.pose }; return PARAMS.map((name) => pose[name]); });
  }

  set bark(bark: Bark) { this.climber.bark = bark; }
  get goal(): number { return this.climber.goal; }
  get camera(): number { return this.#springs.value[CAMERA]!; }
  get body(): Body { return this.climber.body; }
  /** He is on the seat where he should be, or has just touched it. */
  get there(): boolean { return this.climber.there; }
  /** Three rows of four numbers that put Tip where he is. */
  get place(): number[] { return placeOf(this.climber.body); }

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
  steps(): Step[] { return this.climber.steps(); }
  aim(): Partly { return this.climber.aim(); }
  readonly hold = (pose: Float64Array): void => this.climber.hold(pose);

  /** Tells whether Tip and whether the camera still moves. */
  step(dt: number): { tip: boolean; camera: boolean } {
    const { climber } = this, { target, value } = this.#springs;
    climber.eye = view(this.camera, this.aspect).eye;
    const tip = climber.step(dt);
    const ahead = placeAt(climber.next + climber.way * (LEAST + (climber.way > 0 ? AHEAD.up : AHEAD.down) * climber.pace)), { goal, way } = climber;
    target[AIM] = way > 0 ? Math.min(ahead, goal) : Math.max(ahead, goal);
    target[CAMERA] = value[AIM]!;
    return { tip, camera: this.#springs.step(dt, 0.0004) };
  }

  /** Everything is where it was going. */
  settle(): void {
    this.climber.settle();
    this.#springs.target.fill(this.goal);
    this.#springs.settle();
  }
}
