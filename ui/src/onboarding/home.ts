import { Flight, FLIGHT, LATEST, OFF, OVER, type Start } from "../flight/flight.ts";
import { bridge } from "../shared/index.ts";
import { tell } from "./moments.ts";

/*
 * The order of things when Tip leaves the tour. The shell has a clear layer over the display, on which he flies home. For a
 * moment he is there and in his tree, at the same place in the same pose. Then he is only there. Whatever goes wrong, he
 * leaves the window by himself, nobody waits for him, and the layer is taken away.
 */

/** How long the shell may take to say whether there is a layer, in milliseconds. */
const ANSWERS = 120;
/** The flight begins so long after the click, in milliseconds. By then both pages know everything, and until then he keeps still in both, so there is never a moment in which one is ahead of the other. */
const SOON = 50;
/** In seconds: the music begins so long before he pushes off (`UPBEAT` in crates/sound, and a hundredth to get there), and so long after the flight he looks out of the notch. */
const UPBEAT = 0.17, BREATH = 0.15;
/** From when he looks out until he has waved, in milliseconds. */
export const WAVES = 1350;

/** Tip in his tree, as far as he has to do with it. */
export interface Tree {
  /** How he stands there now. From here on he keeps still until the flight moves him. */
  start(): Start;
  /** He is led by this flight, which began at this time, or by nobody. */
  leads(flight: Flight | null, began: number): void;
  /** He is seen on the display, and no longer here. */
  hides(): void;
  /** Somebody would rather have him home at once, so he fades out if he is still here. */
  fades(): void;
  /** The leaves stir behind him. */
  stirs(): void;
  /** Up and out of the window without a layer. Resolves as soon as he is out of sight. */
  leaps(skip: AbortSignal): Promise<void>;
}

/** Waits, or until somebody would rather not. */
export const pause = (ms: number, skip: AbortSignal): Promise<void> => new Promise((resolve) => {
  if (skip.aborted || ms <= 0) return resolve();
  const done = (): void => { clearTimeout(timer); skip.removeEventListener("abort", done); resolve(); }, timer = setTimeout(done, ms);
  skip.addEventListener("abort", done);
});

/**
 * He goes home. Resolves when nothing of him is left outside of the notch, with the milliseconds until he looks out of it.
 * `skip`: somebody would rather have him there at once.
 */
export async function goHome(tree: Tree, skip: AbortSignal): Promise<number> {
  const start = tree.start(), began = Date.now() + SOON, at = (seconds: number): Promise<void> => pause(began + seconds * 1000 - Date.now(), skip);
  const ends = (): Promise<void> => bridge.endFlight().catch(() => {});
  /** He pushes off in so many seconds, or half a moment after the music has begun. */
  const leaps = async (off = UPBEAT): Promise<number> => {
    void ends();
    const lands = Date.now() + (off + FLIGHT + BREATH) * 1000;
    tree.leads(null, began);
    await tree.leaps(skip);
    return Math.max(0, lands - Date.now());
  };
  const cut = async (): Promise<number> => {
    tell({ type: "cut" });
    tree.fades();
    await bridge.endFlight(true).catch(() => {});
    return 0;
  };
  let isSeen = false, isOver = (): void => {};
  /** Also earlier than planned: something went wrong there, or somebody has called him to the notch. */
  const over = new Promise<void>((resolve) => { isOver = resolve; });
  const off = bridge.onFlight((news) => {
    if (news.type === "over") return isOver();
    if (news.type !== "seen" || isSeen) return;
    isSeen = true;
    tree.hides();
  });
  try {
    const way = await Promise.race([bridge.fly({ began, start }).catch(() => null), pause(ANSWERS, skip).then(() => null)]);
    if (skip.aborted) return await cut();
    if (!way) {
      off();
      tell({ type: "leap" });
      const left = await leaps();
      return skip.aborted ? await cut() : left;
    }
    tree.leads(new Flight(start, way), began);
    await at(OFF - UPBEAT);
    if (!skip.aborted) tell({ type: "leap" });
    await at(LATEST);
    if (!isSeen && !skip.aborted) {
      off();
      const left = await leaps(OFF - LATEST);
      return skip.aborted ? await cut() : left;
    }
    await at(OFF);
    if (!skip.aborted) tree.stirs();
    await Promise.race([at(OVER), over]);
    return skip.aborted ? await cut() : BREATH * 1000;
  } finally {
    off();
  }
}
