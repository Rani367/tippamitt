import { describe, expect, it } from "vitest";
import type { Settle } from "../onboarding/settle.ts";
import { settling } from "./settling.ts";

const ready = { state: "ready", name: "Splash", detail: "" } as const;
const failed = { state: "failed", name: "Splash", detail: "exit status 1" } as const;

describe("settling in, under Tip", () => {
  it("says nothing while Tip has what he needs, or before anything is known", () => {
    expect(settling({ state: "unknown" }, null)).toBeNull();
    expect(settling({ state: "here" }, ready)).toBeNull();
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
