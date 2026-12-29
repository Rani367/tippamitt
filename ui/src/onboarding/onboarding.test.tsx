import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Model, Permissions } from "../shared/bridge.ts";
import { clampStop } from "./climb.ts";
import { LATE_MS, viewOf } from "./permission.ts";
import { curve, Interrupted, Pointer } from "./pointer.ts";
import { missing, Permission } from "./stops.tsx";
import { GAP, half, SEATS, STOPS } from "./tree.ts";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const none: Permissions = { microphone: "unknown", screen: "unknown", control: "unknown", control_name: "System & App Protection Override", per_app_control: true };

describe("the saved step", () => {
  it("always leads to a stop that exists", () => {
    expect([0, 5, 8, 40, -3, Number.NaN].map(clampStop)).toEqual([0, 5, 8, 8, 0, 0]);
    expect(SEATS).toHaveLength(STOPS);
  });
});

describe("the tree", () => {
  it("gets thinner upwards and never turns inside out", () => {
    for (let y = 100; y > -(STOPS - 1) * GAP; y -= 50) expect(half(y)).toBeGreaterThan(8);
    expect(half(-7 * GAP)).toBeLessThan(half(-GAP));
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

  describe("moving on by itself", () => {
    beforeEach(() => void vi.useFakeTimers());
    afterEach(() => void vi.useRealTimers());
    const show = (first: Permissions, current = true) => {
      const next = vi.fn();
      const root = createRoot(document.createElement("div"));
      const draw = (permissions: Permissions, here = current): void => act(() => root.render(<Permission kind="microphone" permissions={permissions} current={here} onNext={next} />));
      draw(first);
      return { next, draw, end: () => act(() => root.unmount()) };
    };
    it("happens once a grant arrives", () => {
      const { next, draw, end } = show(none);
      draw({ ...none, microphone: "granted" });
      expect(next).not.toHaveBeenCalled();
      act(() => void vi.advanceTimersByTime(5000));
      expect(next).toHaveBeenCalledTimes(1);
      end();
    });
    it("does not happen for a grant from before", () => {
      const { next, end } = show({ ...none, microphone: "granted" });
      act(() => void vi.advanceTimersByTime(5000));
      expect(next).not.toHaveBeenCalled();
      end();
    });
    it("does not happen after the person has gone on", () => {
      const { next, draw, end } = show(none);
      draw({ ...none, microphone: "granted" });
      draw({ ...none, microphone: "granted" }, false);
      act(() => void vi.advanceTimersByTime(5000));
      expect(next).not.toHaveBeenCalled();
      end();
    });
  });
});

describe("what is still missing at the end", () => {
  const model = (state: Model["state"]): Model => ({ id: "m", kind: "agent", name: "M", source: "", license: "", download_bytes: 1, memory_gb: 1, recommended: true, fits: true, note: "", state, active: false });
  it("counts a download on its way, but not one that failed", () => {
    const all: Permissions = { ...none, microphone: "granted", screen: "granted", control: "some_apps" };
    expect(missing([model("downloading")], all, true)).toEqual([]);
    expect(missing([model("failed")], all, true).map((m) => m.stop)).toEqual([2]);
    expect(missing([model("ready")], none, true).map((m) => m.stop)).toEqual([3, 4, 5]);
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
