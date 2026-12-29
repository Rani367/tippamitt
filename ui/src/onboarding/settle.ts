import { useCallback, useEffect, useRef, useState } from "react";
import { useLoaded, useModels } from "../main/data.ts";
import { size, timeLeft } from "../main/format.ts";
import { bridge, type DownloadProgress, type Hardware, type Model } from "../shared/index.ts";

/** Where Tip is with everything that he needs before he can think. No names and no parts: the person never hears of those. */
export type Settle =
  /** Nothing is known yet. */
  | { state: "unknown" }
  /** He can never think on this Mac. `old`: it has another kind of chip. Otherwise it is too small. */
  | { state: "unfit"; old: boolean }
  /** Not begun. `room` is what it takes, in words such as "22 GB". */
  | { state: "new"; room: string }
  /** The disk is too full by this much. */
  | { state: "full"; missing: string }
  /** On its way. `left` is the time in words, when it is known. `cut`: there is no internet at the moment. */
  | { state: "coming"; share: number; left: string | null; cut: boolean }
  | { state: "here" };

export interface Facts {
  models: readonly Model[] | null;
  /** Bytes that are here and bytes a second, by id. */
  done: ReadonlyMap<string, { bytes: number; rate: number }>;
  mac: Hardware | null;
  /** The person said yes in this window. */
  begun: boolean;
  /** Nothing has arrived for a while, or this Mac is offline. */
  cut: boolean;
}

/** Rust leaves this much free for macOS, as `DISK_RESERVE` in crates/engine/src/hardware.rs. */
const RESERVE = 10 * 2 ** 30;
const GB = 1e9;
export const ACORNS = 10;

/** What thinks: the one in use, else the one that is on its way or here, else the best for this Mac. */
export function mind(models: readonly Model[]): Model | undefined {
  const agents = models.filter((m) => m.kind === "agent");
  return agents.find((m) => m.active) ?? agents.find((m) => m.state === "ready") ?? agents.find((m) => m.state !== "available") ?? agents.find((m) => m.recommended && m.fits);
}

const here = (m: Model, done: Facts["done"]): number => (m.state === "ready" || m.state === "checking" ? m.download_bytes : Math.min(m.download_bytes, done.get(m.id)?.bytes ?? 0));
const left = (m: Model, done: Facts["done"]): number => m.download_bytes - here(m, done);

/** How much room is missing for these, in bytes. */
function lacking(parts: readonly Model[], { done, mac }: Pick<Facts, "done" | "mac">): number {
  const need = parts.reduce((sum, m) => sum + left(m, done), 0);
  return mac && need > 0 ? Math.max(0, need + RESERVE - mac.free_disk_gb * GB) : 0;
}

/** Files that make listening better. They come along when there is room, and nobody is told when there is not. */
export function ears(facts: Facts): Model[] {
  const main = facts.models && mind(facts.models);
  if (!main) return [];
  const voices = facts.models!.filter((m) => m.kind === "voice" && m.fits);
  return voices.some((m) => m.state === "available") && lacking([main, ...voices], facts) > 0 ? voices.filter((m) => m.state !== "available") : voices;
}

const whole = (bytes: number): string => size(Math.ceil(bytes / GB) * GB);

export function settle(facts: Facts): Settle {
  const { models, done, mac, begun, cut } = facts;
  if (!models || !mac) return { state: "unknown" };
  const main = mind(models);
  if (main?.active || main?.state === "ready") return { state: "here" };
  // Rust could not look at this Mac. That says nothing about the Mac.
  if (!mac.memory_gb) return { state: "unknown" };
  if (!mac.supported) return { state: "unfit", old: !/^Apple/i.test(mac.chip) };
  if (!main) return { state: "unknown" };
  const short = main.state === "downloading" || main.state === "queued" || main.state === "checking" ? 0 : lacking([main], facts);
  if (short > 0) return { state: "full", missing: whole(short) };
  const parts = [main, ...ears(facts)], total = parts.reduce((sum, m) => sum + m.download_bytes, 0);
  if (main.state === "available" && !begun) return { state: "new", room: whole(total) };
  const got = parts.reduce((sum, m) => sum + here(m, done), 0), rate = parts.reduce((sum, m) => sum + (m.state === "downloading" ? done.get(m.id)?.rate ?? 0 : 0), 0);
  return { state: "coming", share: total > 0 ? got / total : 0, left: timeLeft(got, total, rate), cut: cut && rate === 0 && main.state !== "checking" };
}

/** The first acorn goes in at once, and the last one when everything is here. */
export function acornsOf(now: Settle): number {
  return now.state === "here" ? ACORNS : now.state === "coming" ? 1 + Math.floor(Math.min(1, now.share) * (ACORNS - 1) * 0.999) : 0;
}

/** How long to wait before trying again, in milliseconds. Bytes that arrive start this over. */
const WAITS = [800, 4000, 12_000, 30_000, 60_000] as const;
/** After so long without a byte there is no internet, whatever macOS says. */
const SILENCE = 15_000;
/** How often to look again at what the person or the Mac may have put right meanwhile. */
const LOOK = 5000;

export interface Settling { now: Settle; begin: () => void }

/** Follows the way of everything that Tip needs, and puts right what goes wrong on it without a word. */
export function useSettle(): Settling {
  const { models, progress, failed, reload, run } = useModels();
  const mac = useLoaded(() => bridge.hardware());
  const [begun, setBegun] = useState(false);
  const [online, setOnline] = useState(() => navigator.onLine !== false);
  const [silent, setSilent] = useState(false);
  const known = useRef(new Map<string, { bytes: number; rate: number }>());
  const tries = useRef(0);

  // While what is here is being read again nothing is known about it, so the last word on it counts.
  const done = known.current;
  for (const [id, p] of progress as ReadonlyMap<string, DownloadProgress>) if (p.state !== "queued") done.set(id, { bytes: p.done_bytes, rate: p.bytes_per_second });
  const facts: Facts = { models, done, mac: mac.value, begun, cut: !online || silent }, now = settle(facts);
  const main = models ? mind(models) : undefined, bytes = main ? done.get(main.id)?.bytes ?? 0 : 0;

  useEffect(() => {
    const look = (): void => setOnline(navigator.onLine !== false);
    addEventListener("online", look);
    addEventListener("offline", look);
    addEventListener("focus", mac.reload);
    return () => { removeEventListener("online", look); removeEventListener("offline", look); removeEventListener("focus", mac.reload); };
  }, [mac.reload]);

  const waits = now.state === "coming" && main?.state !== "checking";
  useEffect(() => {
    setSilent(false);
    tries.current = 0;
    if (!waits) return;
    const timer = setTimeout(() => setSilent(true), SILENCE);
    return () => clearTimeout(timer);
  }, [bytes, waits]);

  // What is missing and not on its way. Room on the disk was looked at in `settle`.
  const wanted = now.state === "coming" || now.state === "here" ? [main!, ...ears(facts)].filter((m) => !m.active && ["available", "paused", "failed"].includes(m.state)).map((m) => m.id).join(" ") : "";
  useEffect(() => {
    if (!wanted) return;
    const fetch = (): void => {
      tries.current++;
      for (const id of wanted.split(" ")) void run(() => bridge.downloadModel(id), "");
    };
    // The first time at once. After that a little later each time, and right away when the internet is back.
    let timer = 0;
    const next = (): void => { timer = window.setTimeout(() => { fetch(); next(); }, tries.current === 0 ? 0 : WAITS[Math.min(tries.current, WAITS.length) - 1]); };
    next();
    return () => clearTimeout(timer);
  }, [wanted, online, run]);

  // It is all here, and nobody has told him to use it.
  const idle = main && !main.active && main.state === "ready" && !models!.some((m) => m.kind === "agent" && m.active) ? main.id : "";
  useEffect(() => {
    if (!idle) return;
    const timer = setTimeout(() => void run(() => bridge.activateModel(idle), ""), WAITS[1]);
    return () => clearTimeout(timer);
  }, [idle, run]);

  const unread = failed || mac.failed, look = useCallback(() => { reload(); mac.reload(); }, [reload, mac.reload]);
  useEffect(() => {
    if (!unread && now.state !== "full") return;
    const timer = setInterval(look, LOOK);
    return () => clearInterval(timer);
  }, [unread, now.state, look]);

  return { now, begin: useCallback(() => setBegun(true), []) };
}
