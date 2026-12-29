/** The stops of the tour, bottom to top. */
export const TOUR = ["start", "settling", "permissions", "hello", "try", "home"] as const;
export type StopName = (typeof TOUR)[number];

/** What the tour is doing, for music and sounds. Nothing plays yet: whatever does will only listen here. */
export type Moment =
  /** The camera rests at a stop. Also told to a new listener, so that music can begin in the right place. */
  | { type: "stop"; stop: StopName }
  | { type: "climb"; way: "up" | "down"; from: StopName; to: StopName }
  /** Tip's feet touch the branch, a little before the camera rests. */
  | { type: "landed"; stop: StopName }
  /** He leaps out of the window and goes home. */
  | { type: "leap" }
  | { type: "button" }
  /** An acorn drops into the store. There are ten. */
  | { type: "acorn"; count: number }
  /** Everything that Tip needs is on this Mac. */
  | { type: "settled" }
  /** The tour is off the screen. */
  | { type: "over" };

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
