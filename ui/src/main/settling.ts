import type { DownloadProgress, EngineStatus, Hardware, Model } from "../shared/bridge.ts";
import { t } from "../shared/words.ts";
import { share, size, timeLeft } from "./format.ts";

/** What the person sees of everything that Tip needs before he can think. No names, no parts, no choices. */
export interface Settling {
  title: string;
  words: string;
  /** From 0 to 1, while something is on its way. */
  share: number | null;
  /** The one thing that helps: fetch it, or start it again. */
  action: { label: string; does: "fetch" | "start"; id: string } | null;
}

export interface Parts {
  models: readonly Model[] | null;
  progress: ReadonlyMap<string, DownloadProgress>;
  engine: EngineStatus | null;
  mac: Hardware | null;
}

const upperFirst = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/** Null when Tip has all he needs, or when nothing is known yet. */
export function settling({ models, progress, engine, mac }: Parts): Settling | null {
  if (!models) return null;
  const agents = models.filter((m) => m.kind === "agent");
  const active = agents.find((m) => m.active);
  if (active) {
    if (engine?.state !== "failed") return null;
    return { title: t("Out of action"), words: t("Tip can’t think right now. This usually helps:"), share: null, action: { label: t("Wake him up"), does: "start", id: active.id } };
  }
  if (mac && !mac.supported) return { title: t("Not on this Mac"), words: mac.expectation, share: null, action: null };
  const mine = agents.find((m) => ["queued", "downloading", "checking", "paused", "failed"].includes(m.state)) ?? agents.find((m) => m.state === "ready") ?? agents.find((m) => m.recommended);
  if (!mine) return null;
  const now = progress.get(mine.id);
  const missing = (mine.download_bytes - (now?.done_bytes ?? 0)) / 1e9 - (mac?.free_disk_gb ?? Infinity);
  const fetch = (label: string): Settling["action"] => ({ label, does: "fetch", id: mine.id });
  if (missing > 0 && mine.state !== "checking" && mine.state !== "ready") {
    return { title: t("Your disk is full"), words: t("Make {size} of room, and Tip carries on.", { size: size(Math.ceil(missing + 1) * 1e9) }), share: null, action: fetch(t("Try again")) };
  }
  switch (mine.state) {
    case "queued":
    case "downloading": {
      const left = now && timeLeft(now.done_bytes, now.total_bytes, now.bytes_per_second);
      return { title: t("Settling in"), words: left ? `${upperFirst(left)}.` : t("This takes a few minutes."), share: now ? share(now) : 0, action: null };
    }
    case "checking": return { title: t("Settling in"), words: t("Nearly there."), share: 1, action: null };
    case "paused": return { title: t("Taking a break"), words: t("Tip isn’t quite settled in yet."), share: now ? share(now) : 0, action: fetch(t("Carry on")) };
    case "failed": return { title: t("Settling in stopped"), words: t("Tip carries on from where he was."), share: now ? share(now) : 0, action: fetch(t("Carry on")) };
    case "ready": return { title: t("Nearly there."), words: t("Tip has everything he needs."), share: null, action: { label: t("Wake him up"), does: "start", id: mine.id } };
    case "available": return { title: t("New here"), words: t("Tip needs {size} of room and a few minutes to settle in.", { size: size(mine.download_bytes) }), share: null, action: fetch(t("Settle in")) };
  }
}
