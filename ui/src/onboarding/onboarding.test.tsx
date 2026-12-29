import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bridge, type Model, type PermissionKind, type Permissions } from "../shared/index.ts";
import { clampStop } from "./climb.ts";
import { LATE_MS, nextOf, viewOf } from "./permission.ts";
import { curve, Interrupted, Pointer } from "./pointer.ts";
import { missing, PermissionStop } from "./stops.tsx";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const none: Permissions = { microphone: "unknown", screen: "unknown", control: "unknown", control_name: "System & App Protection Override", per_app_control: true };
const all: Permissions = { ...none, microphone: "granted", screen: "granted", control: "granted" };

describe("the saved step", () => {
  it("always leads to a stop that exists", () => {
    expect([0, 5, 6, 40, -3, Number.NaN].map(clampStop)).toEqual([0, 5, 6, 6, 0, 0]);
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
    it("never puts a second prompt on top of the first when the microphone was off before", async () => {
      const { press, wait, end } = show({ ...none, microphone: "denied" });
      press("Let’s do it");
      await wait(3000);
      expect(opened).toEqual([]);
      expect(asked).toEqual(["screen"]);
      end();
    });
    it("goes to the microphone when nothing else is missing", async () => {
      const { press, wait, end } = show({ ...all, microphone: "denied" });
      press("Let’s do it");
      await wait(1000);
      expect(opened).toEqual(["microphone"]);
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
