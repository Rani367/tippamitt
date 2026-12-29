import type { DownloadProgress, HistoryItem, Model } from "../shared/bridge.ts";
import { duration } from "../companion/state.ts";

/** Sizes as Finder shows them, in powers of ten. */
export function size(bytes: number): string {
  const units: [number, string][] = [[1e12, "TB"], [1e9, "GB"], [1e6, "MB"], [1e3, "KB"]];
  for (const [unit, name] of units) {
    if (bytes < unit) continue;
    const value = bytes / unit;
    return `${value >= 100 ? Math.round(value) : Math.round(value * 10) / 10} ${name}`;
  }
  return `${Math.max(0, Math.round(bytes))} bytes`;
}

/** Memory, which Rust already gives in GB. */
export const gigabytes = (gb: number): string => size(gb * 1e9);

/** Null when there is no rate to work it out from. */
export function timeLeft(done: number, total: number, perSecond: number): string | null {
  if (!(perSecond > 0) || !(total > 0) || done >= total) return null;
  const seconds = (total - done) / perSecond;
  if (seconds < 50) return "less than a minute left";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `about ${minutes} ${minutes === 1 ? "minute" : "minutes"} left`;
  if (minutes >= 48 * 60) return `about ${Math.round(minutes / 1440)} days left`;
  const hours = Math.floor(minutes / 60);
  // Longer waits are guesses, so they are rounded like guesses.
  const rest = Math.round((minutes % 60) / 10) * 10;
  const h = rest === 60 ? hours + 1 : hours;
  return `about ${h} ${h === 1 ? "hour" : "hours"}${rest && rest < 60 ? ` ${rest} minutes` : ""} left`;
}

export const share = (p: Pick<DownloadProgress, "done_bytes" | "total_bytes">): number =>
  p.total_bytes > 0 ? Math.min(1, Math.max(0, p.done_bytes / p.total_bytes)) : 0;

export function downloadWords(model: Model, progress: DownloadProgress | undefined): string {
  const done = progress?.done_bytes ?? 0;
  const total = progress?.total_bytes || model.download_bytes;
  const amount = `${size(done)} of ${size(total)}`;
  switch (model.state) {
    case "queued": return "Waiting to start";
    case "downloading": {
      const rate = progress?.bytes_per_second ?? 0;
      const left = timeLeft(done, total, rate);
      return rate > 0 && left ? `${amount} at ${size(rate)} a second, ${left}` : `${amount}, waiting for the connection`;
    }
    case "paused": return `Paused at ${amount}`;
    case "checking": return "Downloaded. Checking that the file is exactly right";
    case "failed": return progress?.error ?? "The download stopped before it was complete.";
    case "ready": return "On this Mac";
    case "available": return `${size(model.download_bytes)} to download`;
  }
}

/** The same in a few words, for the corner of the window. */
export function shortWords(model: Model, progress: DownloadProgress | undefined): string {
  const done = progress?.done_bytes ?? 0;
  const total = progress?.total_bytes || model.download_bytes;
  switch (model.state) {
    case "downloading": return `${size(done)} of ${size(total)}, ${timeLeft(done, total, progress?.bytes_per_second ?? 0) ?? "waiting for the connection"}`;
    case "checking": return "Checking the file";
    case "failed": return `Stopped at ${size(done)}. It can carry on from there`;
    default: return downloadWords(model, progress);
  }
}

const midnight = (d: Date): number => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** The heading a moment in the past belongs under. */
export function dayOf(unix: number, now = new Date()): string {
  const then = new Date(unix * 1000);
  const days = Math.round((midnight(now) - midnight(then)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return then.toLocaleDateString("en", { weekday: "long" });
  return then.toLocaleDateString("en", { day: "numeric", month: "long", ...(then.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }) });
}

export const clock = (unix: number): string => new Date(unix * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

export interface Day { name: string; items: HistoryItem[] }

export function byDay(items: readonly HistoryItem[], now = new Date()): Day[] {
  const days: Day[] = [];
  for (const item of [...items].sort((a, b) => b.at - a.at)) {
    const name = dayOf(item.at, now);
    const last = days.at(-1);
    if (last?.name === name) last.items.push(item);
    else days.push({ name, items: [item] });
  }
  return days;
}

const OUTCOME: Record<HistoryItem["outcome"], string> = { done: "checked", unverified: "not checked", stopped: "stopped early", stuck: "not finished" };

/** "4 steps, checked, 9 seconds". Only a result that was read back is called checked. */
export function facts(item: HistoryItem): string {
  const steps = item.steps.length;
  return `${steps === 1 ? "1 step" : `${steps} steps`}, ${OUTCOME[item.outcome]}, ${duration(item.seconds)}`;
}

/** What the outcome means for the person, where it needs saying. */
export function advice(item: HistoryItem): string | null {
  if (item.outcome === "unverified") return "I could not read the result back. Take a look before you rely on it.";
  if (item.outcome === "stopped") return "What was already done has stayed done.";
  if (item.outcome === "stuck") return "I stopped at the step I could not do.";
  return null;
}

/** "a", "a and b", "a, b and c" */
export function list(words: readonly string[]): string {
  if (words.length < 2) return words[0] ?? "";
  return `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`;
}
