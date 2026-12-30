import { type Gesture, type PlayOptions, type Side } from "./gestures.ts";
import type { Prop, TipPhase } from "./pose.ts";

/**
 * Pictures of Tip, taken from the same model by assets/tip/source/studio. They stand in while the model
 * loads, where there is no WebGL, and always below this size, where they are drawn closer and bolder.
 */
export const SMALL = 48;

const LARGE_URLS = import.meta.glob<string>("./stills/large/*.webp", { eager: true, query: "?url", import: "default" });
const SMALL_URLS = import.meta.glob<string>("./stills/small/*.webp", { eager: true, query: "?url", import: "default" });

export type StillName = TipPhase | `hold-${Prop}` | `up-${Prop}-${Side}` | `wave-${Side}` | "climb" | "peek";

const BUSY: ReadonlySet<TipPhase> = new Set(["driving", "yielded", "asleep", "stuck", "done"]);

/** The picture for what Tip is doing. */
export function stillFor(phase: TipPhase, given: Prop | null, act?: { gesture: Gesture; options: PlayOptions } | null): StillName {
  const side = act?.options.side ?? "right";
  switch (act?.gesture) {
    case "clap": return "done";
    case "wave": return `wave-${side}`;
    case "climb": return "climb";
    case "peek": return "peek";
    case "let_go": return "yielded";
    case "hold_up": return act.options.prop ? `up-${act.options.prop}-${side}` : `wave-${side}`;
    default:
      if (phase === "reading") return `hold-${given ?? "card"}`;
      return given && !BUSY.has(phase) && !(given === "acorn" && phase === "thinking") ? `hold-${given}` : phase;
  }
}

/** The address of a picture. Small ones exist for the phases only: nothing else can be told apart there, and nor can a sheet. */
export function stillUrl(name: StillName, phase: TipPhase, size: number): string {
  const url = size < SMALL ? SMALL_URLS[`./stills/small/${phase === "reading" ? "resting" : phase}.webp`] : LARGE_URLS[`./stills/large/${name}.webp`];
  if (!url) throw new Error(`there is no still "${name}"`);
  return url;
}
