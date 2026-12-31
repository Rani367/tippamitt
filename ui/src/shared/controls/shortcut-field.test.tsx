import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Keys, ShortcutField } from "./shortcut.tsx";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let host: HTMLElement;
let root: ReturnType<typeof createRoot>;
beforeEach(() => {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
});
afterEach(() => { act(() => root.unmount()); host.remove(); });

describe("the drawing of a shortcut", () => {
  const seen = (shortcut: string): string[] => {
    act(() => root.render(<Keys shortcut={shortcut} />));
    return [...host.querySelectorAll('.keys > [aria-hidden="true"]')].map((part) => part.textContent!);
  };
  it("says twice instead of showing two keys that look held together", () => {
    expect(seen("ctrl+shift+space")).toEqual(["⌃Control", "twice"]);
    expect(host.querySelector(".sr-only")!.textContent).toBe("Control twice");
    expect(seen("Esc+Esc")).toEqual(["Esc", "twice"]);
    expect(seen("ctrl+opt+space")).toEqual(["⌃Control", "⌥Option", "Space"]);
  });
});

describe("choosing a shortcut", () => {
  const button = (name: string): HTMLButtonElement | undefined => [...host.querySelectorAll("button")].find((b) => b.textContent === name);
  const change = vi.fn(async () => null);
  const record = async (value: string): Promise<void> => {
    act(() => root.render(<ShortcutField label="Shortcut" value={value} onChange={change} />));
    await act(async () => button("Change")!.click());
  };
  beforeEach(() => void change.mockClear());

  it("has a way back to Control twice, which cannot be recorded", async () => {
    await record("Option+K");
    await act(async () => button("Use Control twice")!.click());
    expect(change.mock.calls).toEqual([["Control+Shift+Space"]]);
    expect(host.querySelector('[role="status"]')!.textContent).toBe("The shortcut is now Control twice.");
    expect(button("Change")).toBeDefined();
  });
  it("does not offer what is already there", async () => {
    await record("ctrl+shift+space");
    expect([button("Use Control twice"), button("Keep the old one") !== undefined]).toEqual([undefined, true]);
  });
  it("goes on while the keyboard moves to its buttons, and ends when it goes elsewhere", async () => {
    await record("Option+K");
    act(() => button("Use Control twice")!.focus());
    expect(document.activeElement?.textContent).toBe("Use Control twice");
    act(() => button("Use Control twice")!.blur());
    expect(button("Change")).toBeDefined();
  });
});
