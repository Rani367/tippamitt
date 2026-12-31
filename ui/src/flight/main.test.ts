import { beforeEach, expect, it, vi } from "vitest";

const { told, open } = vi.hoisted(() => ({ told: [] as string[], open: vi.fn() }));
vi.mock("./layer.ts", () => ({ Layer: { open } }));
vi.mock("../shared/index.ts", () => ({ bridge: { flightIs: async (state: string) => void told.push(state), onFlight: () => () => {} } }));
beforeEach(() => { told.length = 0; vi.resetModules(); });

it("is ready when it can draw", async () => {
  open.mockResolvedValue({});
  await import("./main.ts");
  expect(told).toEqual(["ready"]);
});
it("says at once that there is no layer where nothing can be drawn", async () => {
  open.mockResolvedValue(null);
  await import("./main.ts");
  expect(told).toEqual(["over"]);
});
it("says so as well when something cannot be loaded", async () => {
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  open.mockRejectedValue(new Error("no model"));
  await import("./main.ts");
  expect(told).toEqual(["over"]);
  warn.mockRestore();
});
