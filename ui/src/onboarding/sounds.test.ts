// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bridge } from "../shared/index.ts";
import { type Moment, tell } from "./moments.ts";
import { playTour } from "./sounds.ts";

describe("what is heard of the tour", () => {
  let heard: Moment[] = [], stop = (): void => {}, hidden = false;
  const show = (visible: boolean): void => {
    hidden = !visible;
    document.dispatchEvent(new Event("visibilitychange"));
  };
  beforeEach(() => {
    vi.useFakeTimers();
    heard = [];
    vi.spyOn(bridge, "moment").mockImplementation((moment) => { heard.push(moment); return Promise.resolve(); });
    vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
    stop = playTour();
  });
  afterEach(() => {
    stop();
    tell({ type: "over" });
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it("is the page and not the button that turned it", () => {
    tell({ type: "button" });
    vi.advanceTimersByTime(8);
    tell({ type: "climb", way: "up", from: "start", to: "settling" });
    vi.advanceTimersByTime(100);
    expect(heard.map((m) => m.type)).toEqual(["climb"]);
    tell({ type: "button" });
    vi.advanceTimersByTime(30);
    expect(heard.map((m) => m.type)).toEqual(["climb", "button"]);
  });

  it("stops in a window that was put away, and goes on where the tour is by then", () => {
    tell({ type: "stop", stop: "settling" });
    show(false);
    vi.advanceTimersByTime(19_000);
    show(true);
    vi.advanceTimersByTime(60_000);
    expect(heard).toEqual([{ type: "stop", stop: "settling" }]);
    show(false);
    vi.advanceTimersByTime(20_000);
    tell({ type: "stop", stop: "permissions" });
    expect(heard.slice(1)).toEqual([{ type: "over" }]);
    show(true);
    expect(heard.slice(2)).toEqual([{ type: "stop", stop: "permissions" }]);
  });

  it("ends with the tour, and the leap is told at once", () => {
    tell({ type: "button" });
    tell({ type: "leap" });
    tell({ type: "over" });
    vi.advanceTimersByTime(60_000);
    expect(heard.map((m) => m.type)).toEqual(["leap", "over"]);
    stop();
    tell({ type: "stop", stop: "start" });
    expect(heard).toHaveLength(2);
  });

  it("does not play on when the page goes away", () => {
    tell({ type: "stop", stop: "hello" });
    stop();
    stop = () => {};
    expect(heard.map((m) => m.type)).toEqual(["stop", "over"]);
  });
});
