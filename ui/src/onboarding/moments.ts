/** The stops of the tour, bottom to top. */
export const TOUR = ["start", "settling", "permissions", "hello", "try", "home"] as const;
export type StopName = (typeof TOUR)[number];

/** Everything in the main window that can be heard. Most of it is the tour. `sounds.ts` passes it on, and Rust plays it. */
export type Moment =
  /** The camera rests at a stop. Also told to a new listener, so that music can begin in the right place. */
  | { type: "stop"; stop: StopName }
  | { type: "climb"; way: "up" | "down"; from: StopName; to: StopName }
  /** Tip's feet touch the branch, a little before the camera rests. */
  | { type: "landed"; stop: StopName }
  /** The music of his leap begins, and he pushes off on its first beat. */
  | { type: "leap" }
  /** Somebody would rather have him home at once, so nothing more of the leap is heard. */
  | { type: "cut" }
  | { type: "button" }
  /** An acorn drops into the store. There are ten. */
  | { type: "acorn"; count: number }
  /** Everything that Tip needs is on this Mac. */
  | { type: "settled" }
  /** The tour is off the screen. */
  | { type: "over" }
  /** He waves at whoever has just come. */
  | { type: "hello" }
  /** The pointer comes near him for the first time. */
  | { type: "curious" }
  /** On the way, at the moment when it happens: a mitten takes hold of the bark, and one brushes the leaves beside a branch. */
  | { type: "reach" }
  | { type: "leaf" }
  /** What he does in the practice window. */
  | { type: "practice"; what: "step" | "tick" | "heads_up" | "sent" | "stopped" | "pleased" }
  /** Somebody is about to press something that has a sound, which then comes at once. */
  | { type: "ready" }
  | { type: "switch"; on: boolean }
  /** He has curled up at the foot of the sidebar. */
  | { type: "asleep" };

const listeners = new Set<(moment: Moment) => void>();
let place: Moment | null = null;

/** Hears of every moment from now on, and first where the tour is. */
export function onMoment(listener: (moment: Moment) => void): () => void {
  listeners.add(listener);
  if (place) listener(place);
  return () => void listeners.delete(listener);
}

/** For the tour itself. */
export function tell(moment: Moment): void {
  if (moment.type === "stop" || moment.type === "climb") place = moment;
  if (moment.type === "over") place = null;
  for (const listener of [...listeners]) listener(moment);
}
