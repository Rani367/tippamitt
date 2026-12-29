import { describe, expect, it } from "vitest";
import type { DownloadProgress, Hardware, Model } from "../shared/bridge.ts";
import { type Parts, settling } from "./settling.ts";

const model = (patch: Partial<Model> = {}): Model => ({ kind: "agent", id: "m", name: "Holo4 35B (IQ3_M)", source: "huggingface.co/x", license: "MIT", download_bytes: 20e9, memory_gb: 21, recommended: true, fits: true, note: "", state: "available", active: false, ...patch });
const mac: Hardware = { chip: "Apple M5", memory_gb: 32, free_disk_gb: 400, macos: "27.3", supported: true, engine_modes: true, expectation: "Fine." };
const at = (done: number): Parts["progress"] => new Map<string, DownloadProgress>([["m", { id: "m", state: "downloading", done_bytes: done, total_bytes: 20e9, bytes_per_second: 100e6, error: "HTTP 503 from huggingface.co" }]]);
const see = (parts: Partial<Parts>) => settling({ models: [model()], progress: new Map(), engine: null, mac, ...parts });

describe("settling in", () => {
  it("says nothing while Tip has what he needs, or before anything is known", () => {
    expect(see({ models: null })).toBeNull();
    expect(see({ models: [model({ state: "ready", active: true })], engine: { state: "stopped", name: "Splash", detail: "" } })).toBeNull();
  });

  it("starts with one button, and shows time and not parts", () => {
    expect(see({})).toMatchObject({ words: "Tip needs 20 GB of room and a few minutes to settle in.", action: { label: "Settle in", does: "fetch", id: "m" } });
    expect(see({ models: [model({ state: "downloading" })], progress: at(5e9) })).toMatchObject({ title: "Settling in", words: "About 3 minutes left.", share: 0.25, action: null });
  });

  it("names the one thing that helps", () => {
    expect(see({ models: [model({ state: "failed" })], progress: at(5e9) })?.action).toMatchObject({ label: "Carry on", does: "fetch" });
    expect(see({ models: [model({ state: "failed" })], progress: at(5e9), mac: { ...mac, free_disk_gb: 4 } })).toMatchObject({ title: "Your disk is full", words: "Make 12 GB of room, and Tip carries on." });
    expect(see({ models: [model({ state: "ready", active: true })], engine: { state: "failed", name: "Splash", detail: "exit status 1" } })?.action).toMatchObject({ does: "start", id: "m" });
    expect(see({ mac: { ...mac, supported: false, expectation: "This Mac has an Intel chip." } })).toMatchObject({ words: "This Mac has an Intel chip.", action: null });
  });

  it("never shows machinery, whatever happens", () => {
    for (const state of ["available", "queued", "downloading", "paused", "checking", "failed", "ready"] as const) {
      const shown = JSON.stringify({ ...see({ models: [model({ state })], progress: at(5e9) }), action: null });
      expect(shown).not.toMatch(/Holo|35B|huggingface|HTTP|Splash|model/i);
    }
  });
});
