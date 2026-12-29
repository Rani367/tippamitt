import { describe, expect, it } from "vitest";
import type { DownloadProgress, HistoryItem, Model } from "../shared/bridge.ts";
import { advice, byDay, dayName, dayOf, downloadWords, facts, lastRun, list, rhythm, size, timeLeft, week } from "./format.ts";

const model: Model = { kind: "agent", id: "m", name: "M", source: "s/x", license: "MIT", download_bytes: 19.6e9, memory_gb: 21, recommended: true, fits: true, note: "", state: "downloading", active: false };
const progress = (patch: Partial<DownloadProgress>): DownloadProgress => ({ id: "m", state: "downloading", done_bytes: 7.4e9, total_bytes: 19.6e9, bytes_per_second: 86e6, error: null, ...patch });
const item = (patch: Partial<HistoryItem>): HistoryItem => ({ id: "1", at: 0, request: "", summary: "", outcome: "done", steps: [{ label: "a", ok: true, approved: false }], seconds: 9, ...patch });

describe("downloads", () => {
  it("writes sizes as Finder does", () => {
    expect([19.6e9, 6.1e9, 412e9, 86e6, 1e12, 0].map(size)).toEqual(["19.6 GB", "6.1 GB", "412 GB", "86 MB", "1 TB", "0 bytes"]);
  });
  it("only gives a time when there is a rate", () => {
    expect(timeLeft(0, 100, 0)).toBeNull();
    expect(timeLeft(0, 100, Number.NaN)).toBeNull();
    expect(timeLeft(100, 100, 5)).toBeNull();
    expect(timeLeft(0, 30, 1)).toBe("less than a minute left");
    expect(timeLeft(0, 61, 1)).toBe("about 1 minute left");
    expect(timeLeft(0, 3600, 1)).toBe("about 1 hour left");
    expect(timeLeft(0, 3 * 3600 + 24 * 60, 1)).toBe("about 3 hours 20 minutes left");
    expect(timeLeft(0, 2 * 3600 - 60, 1)).toBe("about 2 hours left");
  });
  it("says when nothing is coming in, and gives the reason of a failure", () => {
    expect(downloadWords(model, progress({}))).toBe("7.4 GB of 19.6 GB at 86 MB a second, about 2 minutes left");
    expect(downloadWords(model, progress({ bytes_per_second: 0 }))).toContain("waiting for the connection");
    expect(downloadWords({ ...model, state: "failed" }, progress({ error: "The disk is full." }))).toBe("The disk is full.");
    expect(downloadWords({ ...model, state: "failed" }, undefined)).toContain("stopped");
  });
});

describe("activity", () => {
  const now = new Date(2026, 11, 28, 0, 30);
  const at = (...d: [number, number, number, number]): number => new Date(...d).getTime() / 1000;
  it("goes by the calendar day and not by 24 hours", () => {
    expect(dayOf(at(2026, 11, 28, 0), now)).toBe("Today");
    expect(dayOf(at(2026, 11, 27, 23), now)).toBe("Yesterday");
    expect(dayOf(at(2026, 11, 25, 12), now)).toBe("Friday");
    expect(dayOf(at(2026, 11, 1, 12), now)).toMatch(/December/);
    expect(dayOf(at(2025, 11, 1, 12), now)).toMatch(/2025/);
  });
  it("puts the newest first", () => {
    const days = byDay([item({ id: "old", at: at(2026, 11, 27, 9) }), item({ id: "new", at: at(2026, 11, 28, 0) }), item({ id: "mid", at: at(2026, 11, 27, 20) })], now);
    expect(days.map((d) => [d.name, d.items.map((i) => i.id)])).toEqual([["Today", ["new"]], ["Yesterday", ["mid", "old"]]]);
  });
  it("calls only a confirmed result checked", () => {
    expect(facts(item({}))).toBe("1 step, checked, 9 seconds");
    for (const outcome of ["unverified", "stopped", "stuck"] as const) {
      expect(facts(item({ outcome }))).not.toMatch(/, checked/);
      expect(advice(item({ outcome }))).toBeTruthy();
    }
    expect(advice(item({}))).toBeNull();
  });
  it("joins names", () => expect([[], ["a"], ["a", "b"], ["a", "b", "c"]].map(list)).toEqual(["", "a", "a and b", "a, b and c"]));
});

describe("routines", () => {
  const now = new Date(2026, 11, 29, 21, 0);
  const at = (day: number): number => new Date(2026, 11, day, 16).getTime() / 1000;
  it("says when, in the order of the week", () => {
    expect(rhythm({ days: [4], at: "16:00" })).toMatch(/^Fridays at (4:00\sPM|16:00)$/);
    expect(rhythm({ days: [0, 4], at: "09:30" })).toMatch(/^Mondays and Fridays at 0?9:30/);
    expect(rhythm({ days: [0, 1, 2, 3, 4, 5, 6], at: "09:30" })).toMatch(/^Every day at/);
    expect([...week()].sort()).toEqual([0, 1, 2, 3, 4, 5, 6]);
    expect([dayName(0, "long"), dayName(6, "long")]).toEqual(["Monday", "Sunday"]);
  });
  it("says how the last run ended, and calls only a checked one checked", () => {
    expect(lastRun({ at: at(25), end: "checked" }, now)).toBe("Last run on Friday, checked");
    expect(lastRun({ at: at(29), end: "not_checked" }, now)).toBe("Last run today, not checked");
    expect(lastRun({ at: at(28), end: "missed" }, now)).toBe("Did not run yesterday: the Mac was busy or asleep");
    for (const end of ["not_checked", "stopped", "stuck", "missed"] as const) expect(lastRun({ at: at(28), end }, now)).not.toMatch(/, checked/);
  });
});
