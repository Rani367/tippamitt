import { openStage } from "../tip/figure.ts";
import type { Forest } from "./forest.ts";
import type { Scheme } from "./numbers.ts";

export type { Forest, Look, Placed } from "./forest.ts";
export { project, unproject, view, type Scheme, type V3, type View, LAST, NUMBERS, STOPS, clamp, mix, smooth } from "./numbers.ts";
export { placeOf, SEATED, wayAt } from "./path.ts";

/** The forest without Tip, one picture for each stop and scheme. Taken from the live scene with take-stills.ts. */
const STILLS = import.meta.glob<string>("./stills/*.webp", { eager: true, query: "?url", import: "default" });
export const forestStill = (stop: number, scheme: Scheme): string => STILLS[`./stills/${scheme}-${stop}.webp`] ?? "";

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
