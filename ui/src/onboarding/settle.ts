import { useCallback, useEffect, useRef, useState } from "react";
import { useLoaded, useModels } from "../main/data.ts";
import { size, timeLeft } from "../main/format.ts";
import { bridge, type DownloadProgress, type Hardware, type Model } from "../shared/index.ts";
import { t } from "../shared/words.ts";

/**
 * Where Tip is with everything that he needs before he can think, for the tour and for the main window. No names and no
 * parts: the person never hears of those.
 */
export type Settle =
  /** Nothing is known yet. */
  | { state: "unknown" }
  /** He can never think on this Mac. `old`: it has another kind of chip. Otherwise it is too small. */
  | { state: "unfit"; old: boolean }
  /** Not begun. `room` is what it takes, in words such as "22 GB". */
  | { state: "new"; room: string }
  /** The disk is too full by this much. */
  | { state: "full"; missing: string }
  /** Only a phone or a plan that counts leads to the internet, and so much is still to come. */
  | { state: "costly"; rest: string }
  /** This copy of the app is broken. */
  | { state: "damaged" }
  /** On its way. `left` is the time in words, when it is known. `cut`: there is no internet at the moment. `later`: something else is in the way, and he tries again by himself. */
  | { state: "coming"; share: number; left: string | null; cut: boolean; later?: boolean }
  | { state: "here" };

export interface Known { bytes: number; rate: number; trouble: DownloadProgress["trouble"] }

export interface Facts {
  models: readonly Model[] | null;
  /** The last word on each one, by id. */
  known: ReadonlyMap<string, Known>;
  mac: Hardware | null;
  /** The person said yes in this window. */
  begun: boolean;
  /** Nothing has arrived for a while, or this Mac is offline. */
  cut: boolean;
}

const GB = 1e9;
export const ACORNS = 10;

/** What thinks: the one in use, else the one that is on its way or here, else the best for this Mac. */
export function mind(models: readonly Model[]): Model | undefined {
  const agents = models.filter((m) => m.kind === "agent");
  return agents.find((m) => m.active) ?? agents.find((m) => m.state === "ready" && m.fits) ?? agents.find((m) => m.state !== "available") ?? agents.find((m) => m.recommended && m.fits);
}

/** One wording for room, everywhere: whole gigabytes, rounded up. */
const whole = (bytes: number): string => size(Math.max(1, Math.ceil(bytes / GB)) * GB);

export function settle({ models, known, mac, begun, cut }: Facts): Settle {
  if (!models || !mac) return { state: "unknown" };
  const main = mind(models);
  // One that is in use can be damaged or gone, and then it has to come again.
  if (main?.state === "ready") return { state: "here" };
  // Rust could not look at this Mac. That says nothing about the Mac.
  if (!mac.memory_gb) return { state: "unknown" };
  if (!mac.supported) return { state: "unfit", old: !/^Apple/i.test(mac.chip) };
  if (!main) return { state: "unknown" };
  const { bytes = 0, rate = 0, trouble = null } = known.get(main.id) ?? {};
  const total = main.download_bytes, got = main.state === "checking" ? total : Math.min(total, bytes);
  if (trouble === "damaged") return { state: "damaged" };
  if (trouble === "costly") return { state: "costly", rest: whole(total - got) };
  const moves = main.state === "downloading" || main.state === "queued" || main.state === "checking";
  if (!moves && main.missing_bytes > 0) return { state: "full", missing: whole(main.missing_bytes) };
  if (main.state === "available" && !begun) return { state: "new", room: whole(total) };
  return { state: "coming", share: total > 0 ? got / total : 0, left: main.state === "downloading" ? timeLeft(got, total, rate) : null, cut: (cut || trouble === "offline") && trouble !== "refused" && rate === 0 && main.state !== "checking", later: trouble === "refused" };
}

/** How far he is, in a few words that fit behind "Settling in:" as well as on their own. */
export const howFar = (now: Extract<Settle, { state: "coming" }>): string => (now.later ? t("trying again later") : now.cut ? t("waiting for the internet") : now.left ?? (now.share > 0.98 ? t("nearly there") : t("this takes a while")));

/** The first acorn goes in at once, and the last one when everything is here. */
export function acornsOf(now: Settle): number {
  return now.state === "here" ? ACORNS : now.state === "coming" ? 1 + Math.floor(Math.min(1, now.share) * (ACORNS - 1) * 0.999) : 0;
}

/** After so long without a byte there is no internet, whatever macOS says. */
const SILENCE = 15_000;
/** How often to look again at what the person or the Mac may have put right meanwhile. */
const LOOK = 5000;

export interface Settling {
  now: Settle;
  /** The one yes. */
  begin: () => void;
  /** Also through a phone. */
  anyway: () => void;
  /** Everything is here, and he did not start. */
  wake: () => void;
  /** The last thing that the person asked for did not reach Rust. */
  failed: boolean;
}

/** Follows the way of everything that Tip needs. Rust puts right what goes wrong on it, also when no window is open. */
export function useSettle(): Settling {
  const { models, progress, failed, reload, run } = useModels();
  const mac = useLoaded(() => bridge.hardware());
  const [begun, setBegun] = useState(false);
  const [lost, setLost] = useState(false);
  const [online, setOnline] = useState(() => navigator.onLine !== false);
  const [silent, setSilent] = useState(false);
  const memory = useRef(new Map<string, Known>());

  // While what is here is being read again it counts as it was. What was in the way before is over.
  const known = memory.current;
  for (const [id, p] of progress) known.set(id, p.state === "queued" ? { bytes: known.get(id)?.bytes ?? 0, rate: 0, trouble: null } : { bytes: p.done_bytes, rate: p.bytes_per_second, trouble: p.trouble });
  const now = settle({ models, known, mac: mac.value, begun, cut: !online || silent });
  const main = models ? mind(models) : undefined, bytes = main ? known.get(main.id)?.bytes ?? 0 : 0;

  useEffect(() => {
    const look = (): void => setOnline(navigator.onLine !== false);
    const again = (): void => { mac.reload(); reload(); };
    addEventListener("online", look);
    addEventListener("offline", look);
    addEventListener("focus", again);
    return () => { removeEventListener("online", look); removeEventListener("offline", look); removeEventListener("focus", again); };
  }, [mac.reload, reload]);

  const waits = now.state === "coming" && main?.state !== "checking";
  useEffect(() => {
    setSilent(false);
    if (!waits) return;
    const timer = setTimeout(() => setSilent(true), SILENCE);
    return () => clearTimeout(timer);
  }, [bytes, waits]);

  const unread = failed || mac.failed, look = useCallback(() => { reload(); mac.reload(); }, [reload, mac.reload]);
  useEffect(() => {
    if (!unread && now.state !== "full") return;
    const timer = setInterval(look, LOOK);
    return () => clearInterval(timer);
  }, [unread, now.state, look]);

  const fetch = async (anyway: boolean): Promise<void> => {
    if (!main) return;
    setLost(false);
    setBegun(true);
    if (await run(() => bridge.downloadModel(main.id, anyway), "")) return;
    setBegun(false);
    setLost(true);
  };
  const wake = async (): Promise<void> => {
    if (main) setLost(!(await run(() => bridge.activateModel(main.id), "")));
  };
  return { now, begin: () => void fetch(false), anyway: () => void fetch(true), wake: () => void wake(), failed: lost };
}
