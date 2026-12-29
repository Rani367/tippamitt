import { beforeEach, expect, it, vi } from "vitest";
import { mockBridge } from "./bridge-mock.ts";
import { applyTextSize, followTextSize, onTextSize, setTextSize, sizeForKey, textSize } from "./text-size.ts";

const key = (k: string, metaKey = true) => ({ key: k, metaKey, ctrlKey: false, altKey: false });

beforeEach(async () => { vi.restoreAllMocks(); applyTextSize("normal"); await mockBridge.saveSettings({ text_size: "normal" }); });

it("steps up and down with the usual keys and stops at the ends", () => {
  expect(sizeForKey(key("="), "normal")).toBe("large");
  expect(sizeForKey(key("+"), "larger")).toBe("larger");
  expect(sizeForKey(key("-"), "normal")).toBe("normal");
  expect(sizeForKey(key("0"), "larger")).toBe("normal");
  expect(sizeForKey(key("=", false), "normal")).toBeNull();
  expect(sizeForKey(key("a"), "normal")).toBeNull();
});

it("changes the page, saves the choice and tells whoever listens once", async () => {
  const heard = vi.fn();
  const off = onTextSize(heard);
  await setTextSize("larger");
  await setTextSize("larger");
  expect(textSize()).toBe("larger");
  expect(document.documentElement.style.fontSize).toBe("150%");
  expect((await mockBridge.settings()).text_size).toBe("larger");
  expect(heard).toHaveBeenCalledTimes(1);
  off();
  await setTextSize("normal");
  expect(document.documentElement.style.fontSize).toBe("");
  expect(heard).toHaveBeenCalledTimes(1);
});

it("follows a change that the other window saved", async () => {
  await mockBridge.saveSettings({ text_size: "large" });
  const off = await followTextSize();
  expect(document.documentElement.style.fontSize).toBe("125%");
  await mockBridge.saveSettings({ text_size: "larger" });
  expect(document.documentElement.style.fontSize).toBe("150%");
  off();
});

it("goes back when the choice cannot be saved", async () => {
  vi.spyOn(mockBridge, "saveSettings").mockRejectedValueOnce("The disk is full.");
  await expect(setTextSize("large")).rejects.toBe("The disk is full.");
  expect(textSize()).toBe("normal");
});
