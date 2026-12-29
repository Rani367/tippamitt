import type { Words } from "../shared/words.ts";

/** Every vowel twice makes a text about 40% longer, as German can be. Gaps stay as they are. */
export const longer = (english: string): string => english.replace(/\{\w+\}|[aeiouy]/gi, (c) => (c.startsWith("{") ? c : c + c.toLowerCase()));

/** A language that does not exist, for finding places that are too tight: ?lang=long. */
export const LONG: Words = new Proxy({} as Words, {
  get: (_, key) => (typeof key === "string" ? longer(key) : undefined),
  getOwnPropertyDescriptor: (_, key) => (typeof key === "string" ? { value: longer(key), enumerable: true, configurable: true } : undefined),
});
