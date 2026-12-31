import { describe, expect, it } from "vitest";
import { matches, partsOf, type Pressed, read, spoken } from "./shortcut.ts";

const press = (code: string, held: Partial<Pressed> = {}): Pressed => ({ ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...held, code });

describe("shortcuts", () => {
  it("waits while only modifiers are down", () => {
    for (const code of ["AltLeft", "MetaRight", "ShiftLeft", "ControlLeft"]) expect(read(press(code, { altKey: true }))).toBeNull();
  });
  it("reads the key and not the character it would type", () => {
    expect(read(press("KeyK", { altKey: true, metaKey: true }))).toEqual({ ok: true, shortcut: "Option+Command+K" });
    expect(read(press("Space", { shiftKey: true, ctrlKey: true }))).toEqual({ ok: true, shortcut: "Control+Shift+Space" });
    expect(read(press("F5"))).toEqual({ ok: true, shortcut: "F5" });
  });
  it("refuses what would get in the way of typing or of macOS, and says why", () => {
    for (const [p, why] of [[press("KeyA"), "typing"], [press("KeyA", { shiftKey: true }), "typing"], [press("Space", { metaKey: true }), "Spotlight"], [press("KeyC", { metaKey: true }), "Copy"], [press("Space", { ctrlKey: true, altKey: true }), "VoiceOver"], [press("VolumeUp"), "Try"]] as const) {
      const reading = read(p);
      expect(reading?.ok).toBe(false);
      expect(reading && !reading.ok && reading.why).toContain(why);
    }
  });
  it("understands the short names Rust uses", () => {
    expect(partsOf("ctrl+opt+space")).toEqual(["Control", "Option", "Space"]);
    // Everybody has this one at first, and Control twice does the same.
    expect(partsOf("ctrl+shift+space")).toEqual(["Control", "Control"]);
    expect(spoken("Control+Shift+Space")).toBe("Control twice");
    expect(spoken("cmd+shift+j")).toBe("Command Shift J");
  });
  it("recognises a press whatever the order it was written in", () => {
    expect(matches(press("Space", { ctrlKey: true, altKey: true }), "opt+ctrl+space")).toBe(true);
    expect(matches(press("Space", { altKey: true }), "opt+ctrl+space")).toBe(false);
    expect(matches(press("Space", { altKey: true, shiftKey: true }), "Option+Space")).toBe(false);
  });
});
