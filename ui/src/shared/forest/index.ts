import { openStage } from "../tip/figure.ts";
import type { Forest } from "./forest.ts";
import type { Scheme } from "./numbers.ts";

export type { Cut, Forest, Look, Placed } from "./forest.ts";
export { add, axesOf, between, type Body, clamp, dot, facing, mix, placeOf, RAD, smooth, sub, UP, unit, type V3, WAIST } from "../space.ts";
export { LAST, NUMBERS, project, type Scheme, STOPS, trunkAt, unproject, view, type View } from "./numbers.ts";
export { type Bark, deepIn, type Hold, RIM, SMOOTH } from "./bark.ts";
export { bodyOn, type Cling, clingAt, doorOf, grainAt, gripNear, heightAfter, lineAt, LOOKOUTS, placeAbove, placeAt, SEATS, wayTo } from "./path.ts";

/** Where the tour stops, as places of the climb. Nobody stops at 1, the burrow. */
export const PLACES = [0, 2, 3, 4, 5, 6] as const;

/** The forest without Tip, one picture for each of these places and each scheme. Taken from the live scene with take-stills.ts. */
const STILLS = import.meta.glob<string>("./stills/*.webp", { eager: true, query: "?url", import: "default" });
export const forestStill = (place: number, scheme: Scheme): string => STILLS[`./stills/${scheme}-${place}.webp`] ?? "";

/** Loads the forest into the page's one drawing context, or gives null where there is no WebGL. */
export async function openForest(): Promise<Forest | null> {
  const stage = await openStage();
  if (!stage) return null;
  try {
    const { Forest: Made } = await import("./forest.ts");
    return await Made.open(stage);
  } catch (cause) {
    console.warn("The forest is shown as still pictures.", cause);
    return null;
  }
}
