import type { Settings, TextSize } from "./bridge.ts";
import { bridge } from "./index.ts";

/** The size of all text, in percent. Every length in the interface is in rem, so changing the root changes everything. */
export const TEXT_SIZES: Record<TextSize, number> = { normal: 100, large: 125, larger: 150 };
const ORDER = Object.keys(TEXT_SIZES) as TextSize[];

let current: TextSize = "normal";
const handlers = new Set<() => void>();

export const textSize = (): TextSize => current;

/** Puts a size on the page, and tells whoever has to measure again. */
export function applyTextSize(size: TextSize): void {
  if (size === current) return;
  current = size;
  const percent = TEXT_SIZES[size];
  document.documentElement.style.fontSize = percent === 100 ? "" : `${percent}%`;
  for (const handler of [...handlers]) handler();
}

/** Keeps this page at the size in the settings, whichever window changes it. Resolves once the first size is on the page. */
export async function followTextSize(): Promise<() => void> {
  const apply = (s: Settings): void => applyTextSize(s.text_size);
  const off = bridge.onSettings(apply);
  // Without settings the page simply stays at the normal size.
  await bridge.settings().then(apply, () => {});
  return off;
}

/** Shows the size at once and saves it. If it cannot be saved, the page goes back to the size from before. */
export async function setTextSize(size: TextSize): Promise<void> {
  const before = current;
  if (size === before) return;
  applyTextSize(size);
  try {
    await bridge.saveSettings({ text_size: size });
  } catch (cause) {
    applyTextSize(before);
    throw cause;
  }
}

/** Runs after the size has changed on this page. */
export function onTextSize(handler: () => void): () => void {
  handlers.add(handler);
  return () => void handlers.delete(handler);
}

/** Command with + , - and 0, as in every other Mac app. Returns the size to change to, or null. */
export function sizeForKey(e: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey">, now: TextSize): TextSize | null {
  if (!e.metaKey || e.ctrlKey || e.altKey) return null;
  const at = ORDER.indexOf(now);
  if (e.key === "+" || e.key === "=") return ORDER[Math.min(ORDER.length - 1, at + 1)]!;
  if (e.key === "-" || e.key === "_") return ORDER[Math.max(0, at - 1)]!;
  return e.key === "0" ? "normal" : null;
}
