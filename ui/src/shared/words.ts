import type { Tongue } from "./bridge.ts";

/** One text, or its forms by the number called `n`. */
type Entry = string | Partial<Record<Intl.LDMLPluralRule, string>>;
export type Words = Readonly<Record<string, Entry>>;

const FILES: Record<Exclude<Tongue, "en">, () => Promise<{ default: Words }>> = {
  he: () => import("../../../assets/words/he.json"),
  es: () => import("../../../assets/words/es.json"),
  fr: () => import("../../../assets/words/fr.json"),
  de: () => import("../../../assets/words/de.json"),
  ja: () => import("../../../assets/words/ja.json"),
};

/** Every language under its own name. */
export const TONGUES: Record<Tongue, string> = { en: "English", he: "עברית", es: "Español", fr: "Français", de: "Deutsch", ja: "日本語" };

/** The languages whose words a native reader has read. Only these are offered or picked. A half-right one looks worse than English. */
export const OFFERED: readonly Tongue[] = ["en"];

let now: Tongue = "en";
let words: Words = {};
let forms = new Intl.PluralRules("en");
let turn = 0;
const handlers = new Set<() => void>();

const isTongue = (code: string): code is Tongue => Object.hasOwn(TONGUES, code);

/** What the person chose, or else the first of their languages that we have. */
export function tongueFor(chosen: Tongue | null, preferred: readonly string[], offered: readonly Tongue[] = OFFERED): Tongue {
  if (chosen && offered.includes(chosen)) return chosen;
  for (const language of preferred) {
    const code = language.split(/[-_]/)[0]!.toLowerCase().replace(/^iw$/, "he");
    if (isTongue(code) && offered.includes(code)) return code;
  }
  return "en";
}

export const tongue = (): Tongue => now;

/** For dates, times and numbers: our language with the region of the Mac. */
export function locale(): string {
  const region = typeof navigator === "undefined" ? undefined : new Intl.Locale(navigator.language).region;
  return region ? `${now}-${region}` : now;
}

const isRtl = (code: Tongue): boolean => code === "he";

/** Puts a language on the page. Exported for the gallery, which also has one that does not exist. */
export function putWords(code: Tongue, next: Words): void {
  now = code;
  words = next;
  forms = new Intl.PluralRules(code);
  if (typeof document !== "undefined") {
    document.documentElement.lang = code;
    document.documentElement.dir = isRtl(code) ? "rtl" : "ltr";
  }
  for (const handler of [...handlers]) handler();
}

/** Loads one file and shows it. The last call wins, whichever file arrives first. */
export async function setTongue(code: Tongue): Promise<void> {
  const mine = ++turn;
  if (code === now) return;
  const next = code === "en" ? {} : (await FILES[code]()).default;
  if (mine === turn) putWords(code, next);
}

/** Runs after the language has changed on this page. */
export function onTongue(handler: () => void): () => void {
  handlers.add(handler);
  return () => void handlers.delete(handler);
}

const RTL = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc]/;

/** Keeps a name in another direction from pulling the words around it out of order. */
const isolated = (value: string): string => (isRtl(now) || RTL.test(value) ? `\u2068${value}\u2069` : value);

/**
 * Everything a person reads, in their language. The English sentence is the key, so the code stays readable, English
 * needs no file, and what is missing shows in English. Rust has the same in `contract::words`.
 */
export function t(english: string, values: Record<string, string | number> = {}): string {
  const entry = Object.hasOwn(words, english) ? words[english]! : english;
  const text = typeof entry === "string" ? entry : (entry[forms.select(Number(values.n))] ?? entry.other ?? english);
  // One pass, so that a value with braces in it is left alone.
  return text.replace(/\{(\w+)\}/g, (gap, name: string) => {
    if (!Object.hasOwn(values, name)) return gap;
    const value = values[name]!;
    return typeof value === "number" ? value.toLocaleString(locale()) : isolated(value);
  });
}

/** Whether there are words of our own for this, for texts that are put together from what Rust sends. */
export const knows = (english: string): boolean => Object.hasOwn(words, english);
