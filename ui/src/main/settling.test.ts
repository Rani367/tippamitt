import { describe, expect, it } from "vitest";
import type { Settle } from "../onboarding/settle.ts";
import type { Permissions } from "../shared/bridge.ts";
import { locked, settling } from "./settling.ts";

const ready = { state: "ready", name: "Splash", detail: "" } as const;
const failed = { state: "failed", name: "Splash", detail: "exit status 1" } as const;

describe("settling in, under Tip", () => {
  it("says nothing while Tip has what he needs, or before anything is known", () => {
    expect(settling({ state: "unknown" }, null)).toBeNull();
    expect(settling({ state: "here" }, ready)).toBeNull();
  });

  it("does not mention what only makes him faster", () => {
    for (const state of ["stopped", "starting", "ready"] as const) expect(settling({ state: "costly", rest: "1 GB" }, { ...ready, state })).toBeNull();
    for (const engine of [null, failed, { ...ready, state: "no_model" as const }]) expect(settling({ state: "costly", rest: "1 GB" }, engine)?.title).toBe("Waiting for Wi-Fi");
  });

  it("offers no button when only a restart of the Mac helps", () => {
    expect(settling({ state: "here" }, { ...failed, state: "stuck" })).toMatchObject({ words: "Restart your Mac, and Tip is back.", action: null });
  });

  it("does not call it a problem when he rests or wakes up", () => {
    // He gives his memory back when nobody needs him, so this is how he is most of the day.
    for (const state of ["stopped", "starting"] as const) expect(settling({ state: "here" }, { state, name: "", detail: "Holo4" })).toBeNull();
  });

  it("starts with one button, and shows time and not parts", () => {
    expect(settling({ state: "new", room: "21 GB" }, null)).toMatchObject({ words: "Tip needs about 21 GB of room, and a while to settle in.", action: { label: "Settle in", does: "begin" } });
    expect(settling({ state: "coming", share: 0.25, left: "about 3 minutes left", cut: false }, null)).toMatchObject({ title: "Settling in", words: "About 3 minutes left.", share: 0.25, action: null });
    expect(settling({ state: "coming", share: 0.25, left: null, cut: true }, null)).toMatchObject({ words: "Waiting for the internet.", action: null });
  });

  it("names the one thing that helps", () => {
    expect(settling({ state: "full", missing: "12 GB" }, null)).toMatchObject({ words: "Make 12 GB of room, and Tip carries on.", action: { does: "storage" } });
    expect(settling({ state: "costly", rest: "21 GB" }, null)).toMatchObject({ title: "Waiting for Wi-Fi", action: { does: "anyway" } });
    expect(settling({ state: "here" }, failed)?.action).toMatchObject({ does: "wake" });
    expect(settling({ state: "damaged" }, null)?.words).toContain("Install it again");
  });

  it("never shows machinery, whatever happens", () => {
    const all: Settle[] = [{ state: "unfit", old: true }, { state: "new", room: "21 GB" }, { state: "full", missing: "2 GB" }, { state: "costly", rest: "21 GB" }, { state: "damaged" }, { state: "coming", share: 0.5, left: null, cut: false }, { state: "here" }];
    for (const now of all) expect(JSON.stringify(settling(now, failed))).not.toMatch(/Splash|exit|model|engine|download/i);
  });
});

describe("a permission that is missing or was taken away", () => {
  const all: Permissions = { microphone: "granted", screen: "granted", control: "granted", control_name: "System & App Protection Override", per_app_control: true };

  it("is one sentence and one button", () => {
    expect(locked({ ...all, control: "denied" })).toMatchObject({ words: "macOS doesn’t let Tip click and type for you at the moment.", action: { label: "Turn on", does: "control" } });
    expect(locked({ ...all, screen: "denied" })).toMatchObject({ words: "macOS doesn’t let Tip see the screen at the moment.", action: { does: "screen" } });
    expect(locked({ ...all, screen: "unknown", control: "unknown" })?.action?.does).toBe("control");
  });

  it("is not mentioned when Tip can work, or when somebody would rather type", () => {
    for (const fine of [null, all, { ...all, control: "some_apps" as const }, { ...all, microphone: "denied" as const }]) expect(locked(fine)).toBeNull();
  });
});
