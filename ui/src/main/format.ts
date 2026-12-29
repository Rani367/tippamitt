import type { DownloadProgress, HistoryItem, Model, Routine, Schedule } from "../shared/bridge.ts";
import { duration } from "../companion/state.ts";
import { locale, t, tongue } from "../shared/words.ts";

/** Sizes as Finder shows them, in powers of ten. */
export function size(bytes: number): string {
  const units: [number, string][] = [[1e12, "TB"], [1e9, "GB"], [1e6, "MB"], [1e3, "KB"]];
  for (const [unit, name] of units) {
    if (bytes < unit) continue;
    const value = bytes / unit;
    return `${value.toLocaleString(locale(), { maximumFractionDigits: value >= 100 ? 0 : 1 })} ${name}`;
  }
  return t("{n} bytes", { n: Math.max(0, Math.round(bytes)) });
}

/** Memory, which Rust already gives in GB. */
export const gigabytes = (gb: number): string => size(gb * 1e9);

/** Null when there is no rate to work it out from. */
export function timeLeft(done: number, total: number, perSecond: number): string | null {
  if (!(perSecond > 0) || !(total > 0) || done >= total) return null;
  const seconds = (total - done) / perSecond;
  if (seconds < 50) return t("less than a minute left");
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return minutes === 1 ? t("about 1 minute left") : t("about {n} minutes left", { n: minutes });
  if (minutes >= 48 * 60) return t("about {n} days left", { n: Math.round(minutes / 1440) });
  // Longer waits are guesses, so they are rounded like guesses.
  const tens = Math.round(minutes / 10) * 10;
  const h = Math.floor(tens / 60);
  const m = tens % 60;
  if (h === 1) return m ? t("about 1 hour {m} minutes left", { m }) : t("about 1 hour left");
  return m ? t("about {n} hours {m} minutes left", { n: h, m }) : t("about {n} hours left", { n: h });
}

export const share = (p: Pick<DownloadProgress, "done_bytes" | "total_bytes">): number =>
  p.total_bytes > 0 ? Math.min(1, Math.max(0, p.done_bytes / p.total_bytes)) : 0;

export function downloadWords(model: Model, progress: DownloadProgress | undefined): string {
  const done = progress?.done_bytes ?? 0;
  const total = progress?.total_bytes || model.download_bytes;
  const amount = t("{done} of {total}", { done: size(done), total: size(total) });
  switch (model.state) {
    case "queued": return t("Waiting to start");
    case "downloading": {
      const rate = progress?.bytes_per_second ?? 0;
      const left = timeLeft(done, total, rate);
      return rate > 0 && left ? t("{amount} at {rate} a second, {left}", { amount, rate: size(rate), left }) : t("{amount}, waiting for the connection", { amount });
    }
    case "paused": return t("Paused at {amount}", { amount });
    case "checking": return t("Downloaded. Checking the file");
    case "failed": return progress?.error ?? t("The download stopped halfway.");
    case "ready": return t("On this Mac");
    case "available": return t("{size} to download", { size: size(model.download_bytes) });
  }
}

/** The same in a few words, for the corner of the window. */
export function shortWords(model: Model, progress: DownloadProgress | undefined): string {
  const done = progress?.done_bytes ?? 0;
  const total = progress?.total_bytes || model.download_bytes;
  switch (model.state) {
    case "downloading": return `${t("{done} of {total}", { done: size(done), total: size(total) })}, ${timeLeft(done, total, progress?.bytes_per_second ?? 0) ?? t("waiting for the connection")}`;
    case "checking": return t("Checking the file");
    case "failed": return t("Stopped at {size}. It can carry on from there", { size: size(done) });
    default: return downloadWords(model, progress);
  }
}

const midnight = (d: Date): number => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

const daysAgo = (then: Date, now: Date): number => Math.round((midnight(now) - midnight(then)) / 86_400_000);
const weekday = (d: Date): string => d.toLocaleDateString(locale(), { weekday: "long" });
const date = (d: Date, now: Date): string => d.toLocaleDateString(locale(), { day: "numeric", month: "long", ...(d.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }) });

/** The heading a moment in the past belongs under. */
export function dayOf(unix: number, now = new Date()): string {
  const then = new Date(unix * 1000);
  const days = daysAgo(then, now);
  if (days <= 0) return t("Today");
  if (days === 1) return t("Yesterday");
  return days < 7 ? weekday(then) : date(then, now);
}

/** The same inside a sentence: "today", "on Friday", "on 3 December". */
export function whenOf(unix: number, now = new Date()): string {
  const then = new Date(unix * 1000);
  const days = daysAgo(then, now);
  if (days <= 0) return t("today");
  if (days === 1) return t("yesterday");
  return days < 7 ? t("on {day}", { day: weekday(then) }) : t("on {date}", { date: date(then, now) });
}

export const clock = (unix: number): string => new Date(unix * 1000).toLocaleTimeString(locale(), { hour: "numeric", minute: "2-digit" });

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

/** Only a result that was read back is called checked. */
function ended(outcome: HistoryItem["outcome"]): string {
  switch (outcome) {
    case "done": return t("checked");
    case "unverified": return t("not checked");
    case "stopped": return t("stopped early");
    case "stuck": return t("not finished");
  }
}

/** "4 steps, checked, 9 seconds" */
export function facts(item: HistoryItem): string {
  const n = item.steps.length;
  return [...(n === 0 ? [] : [n === 1 ? t("1 step") : t("{n} steps", { n })]), ended(item.outcome), duration(item.seconds)].join(", ");
}

/** What the outcome means for the person, where it needs saying. */
export function advice(item: HistoryItem): string | null {
  if (item.outcome === "unverified") return t("I couldn’t read the result back, so have a quick look.");
  if (item.outcome === "stopped") return t("What was done up to there stays done.");
  if (item.outcome === "stuck") return t("This is as far as I got.");
  return null;
}

/** "a", "a and b", "a, b and c" */
export const list = (words: readonly string[]): string => new Intl.ListFormat(tongue() === "en" ? "en-GB" : locale(), { type: "conjunction" }).format(words);

/** The days of the week in the order of this Mac. Monday is 0, as in a schedule. */
export function week(): number[] {
  const place = new Intl.Locale(locale()) as Intl.Locale & { getWeekInfo?: () => { firstDay: number }; weekInfo?: { firstDay: number } };
  const first = (place.getWeekInfo?.() ?? place.weekInfo)?.firstDay ?? 1;
  return Array.from({ length: 7 }, (_, i) => (first - 1 + i) % 7);
}

/** The third of January 2000 was a Monday. */
export const dayName = (day: number, width: "short" | "long"): string => new Date(2000, 0, 3 + day).toLocaleDateString(locale(), { weekday: width });

const often = (day: number): string => [t("Mondays"), t("Tuesdays"), t("Wednesdays"), t("Thursdays"), t("Fridays"), t("Saturdays"), t("Sundays")][day] ?? "";

/** "Fridays at 16:00" */
export function rhythm({ days, at }: Pick<Schedule, "days" | "at">): string {
  const [h, m] = at.split(":").map(Number);
  const time = new Date(2000, 0, 3, h, m).toLocaleTimeString(locale(), { hour: "numeric", minute: "2-digit" });
  if (days.length === 7) return t("Every day at {time}", { time });
  return t("{days} at {time}", { days: list(week().filter((d) => days.includes(d)).map(often)), time });
}

/** "Last run on Friday, checked" */
export function lastRun(last: NonNullable<Routine["last"]>, now = new Date()): string {
  const when = whenOf(last.at, now);
  switch (last.end) {
    case "checked": return t("Last run {when}, checked", { when });
    case "not_checked": return t("Last run {when}, not checked", { when });
    case "stopped": return t("Last run {when}, stopped early", { when });
    case "stuck": return t("Last run {when}, not finished", { when });
    case "missed": return t("Did not run {when}: the Mac was busy or asleep", { when });
  }
}
