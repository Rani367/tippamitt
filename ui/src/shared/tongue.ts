import type { Settings, Tongue } from "./bridge.ts";
import { bridge } from "./index.ts";
import { putWords, setTongue, TONGUES, tongueFor } from "./words.ts";

/** Rust puts the language into the address, so that nothing flashes in English. In a browser it shows unfinished ones, too. */
const address = new URLSearchParams(typeof location === "undefined" ? "" : location.search).get("lang");
export const forced = (): Tongue | null => (import.meta.env.DEV && address !== null && Object.hasOwn(TONGUES, address) ? (address as Tongue) : null);

/** Keeps this page in the language of the settings, whichever window changes it. Resolves once the first words are there. */
export async function followTongue(): Promise<() => void> {
  if (import.meta.env.DEV && address === "long") {
    putWords("en", (await import("../gallery/long.ts")).LONG);
    return () => {};
  }
  const preferred = [...(address ? [address] : []), ...navigator.languages];
  // Without the file the page stays as it is, and English always works.
  const apply = (s: Pick<Settings, "language">): Promise<void> => setTongue(forced() ?? tongueFor(s.language, preferred)).catch(() => {});
  const off = bridge.onSettings((s) => void apply(s));
  await bridge.settings().then(apply, () => apply({ language: null }));
  return off;
}
