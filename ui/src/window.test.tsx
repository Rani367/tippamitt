import { act } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { MainProps, OnboardingProps } from "./window.tsx";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let tour: OnboardingProps, app: MainProps;
vi.mock("./onboarding/index.tsx", () => ({ default: (props: OnboardingProps) => { tour = props; return <p>tour</p>; } }));
vi.mock("./main/index.tsx", () => ({ default: (props: MainProps) => { app = props; return <p>app</p>; } }));

const root = document.createElement("div");
const pass = (ms = 5): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
const cover = (): HTMLElement | null => root.querySelector(".window-tour");

beforeEach(async () => {
  root.id = "root";
  document.body.append(root);
  const { bridge } = await import("./shared/index.ts");
  vi.spyOn(bridge, "settings").mockResolvedValue({ ...await bridge.settings(), onboarded: false });
  vi.useFakeTimers();
  await act(async () => void await import("./window.tsx"));
  await pass(50);
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

it("fades from the tour to the app, which is ready behind it, and never shows an empty window", async () => {
  expect(root.textContent).toBe("tour");
  act(() => tour.onLeave());
  await pass();
  expect(root.textContent).toBe("tour");
  act(() => tour.onHome());
  await pass(50);
  expect(root.textContent).toBe("apptour");
  expect(app.greets).toBe(true);
  expect(cover()!.previousElementSibling!.hasAttribute("inert")).toBe(true);
  expect(cover()!.dataset.fades).toBeUndefined();
  act(() => tour.onDone());
  await pass(130);
  expect(cover()!.dataset.fades).toBe("true");
  expect(cover()!.previousElementSibling!.hasAttribute("inert")).toBe(false);
  await pass(700);
  expect(root.textContent).toBe("app");

  // The tour can be repeated, and somebody can be in a hurry.
  act(() => app.onRestart());
  await pass(50);
  expect(root.textContent).toBe("tour");
  act(() => { tour.onHome(); tour.onDone(); });
  await pass(130);
  await pass(700);
  expect(root.textContent).toBe("app");
});
