import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Models } from "../main/data.ts";
import { bridge, type Hardware, type Model, type PermissionKind, type Permissions } from "../shared/index.ts";
import { clampStop } from "./climb.ts";
import { LATE_MS, nextOf, viewOf } from "./permission.ts";
import { curve, Interrupted, Pointer } from "./pointer.ts";
import { earsFor, Home, missing, ModelStop, PermissionStop } from "./stops.tsx";
import { GAP, half, SEATS, STOPS } from "./tree.ts";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const none: Permissions = { microphone: "unknown", screen: "unknown", control: "unknown", control_name: "System & App Protection Override", per_app_control: true };
const all: Permissions = { ...none, microphone: "granted", screen: "granted", control: "granted" };

describe("the saved step", () => {
  it("always leads to a stop that exists", () => {
    expect([0, 5, 6, 40, -3, Number.NaN].map(clampStop)).toEqual([0, 5, 6, 6, 0, 0]);
    expect(SEATS).toHaveLength(STOPS);
  });
});

describe("the tree", () => {
  it("gets thinner upwards and never turns inside out", () => {
    for (let y = 100; y > -(STOPS - 1) * GAP; y -= 50) expect(half(y)).toBeGreaterThan(8);
    expect(half(-5 * GAP)).toBeLessThan(half(-GAP));
  });
});

describe("permissions", () => {
  it("goes from asking to late help, and any grant wins", () => {
    expect(viewOf("unknown", false, 0)).toBe("ask");
    expect(viewOf("denied", false, 0)).toBe("denied");
    expect(viewOf("denied", true, 0)).toBe("waiting");
    expect(viewOf("unknown", true, LATE_MS)).toBe("late");
    expect(viewOf("some_apps", true, LATE_MS)).toBe("on");
    expect(viewOf("granted", false, 0)).toBe("on");
  });

  it("walks through what is left, in order", () => {
    expect(nextOf(none, [])).toBe("microphone");
    expect(nextOf(none, ["microphone"])).toBe("screen");
    expect(nextOf({ ...none, microphone: "granted", screen: "granted" }, [])).toBe("control");
    expect(nextOf(all, [])).toBeNull();
  });

  describe("one button", () => {
    let asked: PermissionKind[];
    let opened: PermissionKind[];
    beforeEach(() => {
      vi.useFakeTimers();
      asked = [];
      opened = [];
      vi.spyOn(bridge, "requestPermission").mockImplementation(async (kind) => void asked.push(kind));
      vi.spyOn(bridge, "openPermissionSettings").mockImplementation(async (kind) => void opened.push(kind));
    });
    afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
    const show = (first: Permissions) => {
      const next = vi.fn();
      const host = document.createElement("div");
      const root = createRoot(host);
      const draw = (permissions: Permissions, current = true): void => act(() => root.render(<PermissionStop climb={null} permissions={permissions} current={current} onNext={next} />));
      draw(first);
      const press = (words: string): void => act(() => [...host.querySelectorAll("button")].find((b) => b.textContent === words)!.click());
      const wait = (ms: number): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
      return { host, next, draw, press, wait, end: () => act(() => root.unmount()) };
    };

    it("asks for all three, one after the other, and climbs on", async () => {
      const { host, next, draw, press, wait, end } = show(none);
      await wait(5000);
      expect(asked).toEqual([]);
      press("Let’s do it");
      await wait(1000);
      expect(asked).toEqual(["microphone"]);
      draw({ ...none, microphone: "granted" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen"]);
      draw({ ...none, microphone: "granted", screen: "granted" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen", "control"]);
      expect(opened).toEqual(["control"]);
      expect(host.textContent).toContain("Override System Protections");
      expect(next).not.toHaveBeenCalled();
      draw(all);
      await wait(5000);
      expect(next).toHaveBeenCalledTimes(1);
      end();
    });
    it("goes on without the microphone when the person turns it down", async () => {
      const { draw, press, wait, end } = show(none);
      press("Let’s do it");
      await wait(1000);
      draw({ ...none, microphone: "denied" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen"]);
      end();
    });
    it("takes the way through System Settings where macOS would not ask again", async () => {
      const { press, wait, end } = show({ ...all, screen: "denied" });
      press("Carry on");
      await wait(1000);
      expect(asked).toEqual([]);
      expect(opened).toEqual(["screen"]);
      end();
    });
    it("stays when everything was on before", async () => {
      const { next, wait, end } = show(all);
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      end();
    });
    it("stays when the person has gone on by themselves", async () => {
      const { next, draw, wait, end } = show(none);
      draw(all);
      draw(all, false);
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      end();
    });
  });
});

describe("what is still missing at the end", () => {
  const model = (state: Model["state"]): Model => ({ id: "m", kind: "agent", name: "M", source: "", license: "", download_bytes: 1, memory_gb: 1, recommended: true, fits: true, note: "", state, active: false });
  it("counts a download on its way, but not one that failed", () => {
    expect(missing([model("downloading")], { ...all, control: "some_apps" }, true)).toEqual([]);
    expect(missing([model("failed")], all, true).map((m) => m.stop)).toEqual([2]);
    expect(missing([model("ready")], none, true)).toMatchObject([{ stop: 3, words: "I still need the microphone, the screen and your apps." }]);
  });
});

describe("the model for listening", () => {
  const model = (id: string, kind: Model["kind"], patch: Partial<Model> = {}): Model => ({ id, kind, name: id, source: "", license: "Free", download_bytes: kind === "agent" ? 20e9 : 1e9, memory_gb: 1, recommended: kind === "agent", fits: true, note: "", state: "available", active: false, ...patch });
  const mac: Hardware = { chip: "Apple M5", memory_gb: 32, free_disk_gb: 400, macos: "27.3", supported: true, engine_modes: true, expectation: "" };
  const show = (ears: Model | undefined, thinker = model("thinker", "agent"), hardware = mac) => {
    const host = document.createElement("div");
    const root = createRoot(host);
    const models: Models = { models: [thinker], progress: new Map(), slow: false, failed: false, reload: () => {}, error: null, run: async (action) => { await action(); return true; } };
    act(() => root.render(<ModelStop models={models} ears={ears} machine={{ value: hardware, failed: false, reload: () => {} }} onNext={() => {}} />));
    const press = (words: string): Promise<void> => act(async () => [...host.querySelectorAll<HTMLElement>("button, input")].find((b) => (b.textContent || b.closest(".switch")?.textContent || "").includes(words))!.click());
    return { host, press, end: () => act(() => root.unmount()) };
  };
  let asked: string[];
  beforeEach(() => {
    asked = [];
    vi.spyOn(bridge, "downloadModel").mockImplementation(async (id) => void asked.push(id));
  });
  afterEach(() => { vi.restoreAllMocks(); });

  it("comes with the model that thinks, on one button", async () => {
    const { press, end } = show(model("ears", "voice"));
    await press("Download 21 GB");
    expect(asked).toEqual(["ears", "thinker"]);
    end();
  });
  it("can be left out", async () => {
    const { press, end } = show(model("ears", "voice"));
    await press("With better ears");
    await press("Download 20 GB");
    expect(asked).toEqual(["thinker"]);
    end();
  });
  it("counts when the disk is nearly full", () => {
    const { host, end } = show(model("ears", "voice"), undefined, { ...mac, free_disk_gb: 20 });
    expect(host.textContent).toContain("This needs 21 GB");
    end();
  });
  it("can still be had when the other one is here", async () => {
    const { press, end } = show(model("ears", "voice"), model("thinker", "agent", { state: "ready" }));
    await press("Get better ears");
    expect(asked).toEqual(["ears"]);
    end();
  });
  it("is offered only where it fits and helps", () => {
    const all = [model("thinker", "agent"), model("ears", "voice")];
    expect(earsFor(all, "en-GB")?.id).toBe("ears");
    expect(earsFor(all, "de-DE")).toBeUndefined();
    expect(earsFor([model("ears", "voice", { fits: false })], "en-US")).toBeUndefined();
    expect(earsFor(null, "en-US")).toBeUndefined();
  });
});

describe("the words about waking Tip", () => {
  it("say what the setting does", () => {
    const words = (handsFree: boolean): string => {
      const host = document.createElement("div");
      const root = createRoot(host);
      act(() => root.render(<Home shortcut="ctrl+opt+space" handsFree={handsFree} notch left={[]} current={false} onGo={() => {}} onFinish={() => {}} />));
      const text = host.textContent ?? "";
      act(() => root.unmount());
      return text;
    };
    expect(words(true)).toContain("Then just talk");
    expect(words(false)).toContain("Hold it while you speak");
  });
});

describe("the practice pointer", () => {
  it("starts and ends exactly, and bends upwards on the way", () => {
    const from = { x: 0, y: 0 };
    const to = { x: 200, y: 0 };
    expect(curve(from, to, 0)).toEqual(from);
    expect(curve(from, to, 1).x).toBeCloseTo(200);
    expect(curve(from, to, 1).y).toBeCloseTo(0);
    expect(curve(from, to, 0.5).y).toBeLessThan(-10);
    expect(curve(to, from, 0.5).y).toBeLessThan(-10);
  });
  it("lets go at once: the script ends and the mitt is off", async () => {
    const layer = document.createElement("div");
    const pointer = new Pointer(layer, false);
    const run = pointer.begin();
    pointer.appear({ x: 10, y: 10 });
    const step = pointer.wait(run, 10_000);
    pointer.stop();
    await expect(step).rejects.toBeInstanceOf(Interrupted);
    expect(layer.querySelector(".is-on")).toBeNull();
    await expect(pointer.to(run, layer, "late")).rejects.toBeInstanceOf(Interrupted);
  });
});
