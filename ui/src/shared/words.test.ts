import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { onTongue, OFFERED, putWords, setTongue, t, tongue, tongueFor, type Words } from "./words.ts";

afterEach(() => putWords("en", {}));

describe("t", () => {
  it("fills in values and leaves everything else alone", () => {
    expect(t("Settings")).toBe("Settings");
    expect(t("Clicked “{name}” in {app}", { name: "Join {app}", app: "Zoom" })).toBe("Clicked “Join {app}” in Zoom");
    expect(t("{n} steps, {unknown}", { n: 2 })).toBe("2 steps, {unknown}");
  });

  it("picks the form by the number, and shows English for what is missing", () => {
    putWords("he", { "{n} steps": { one: "צעד אחד", two: "שני צעדים", other: "{n} צעדים" } });
    expect([1, 2, 7].map((n) => t("{n} steps", { n }))).toEqual(["צעד אחד", "שני צעדים", "7 צעדים"]);
    expect(t("Settings")).toBe("Settings");
  });

  it("keeps a name in another direction to itself", () => {
    expect(t("Allow {app}", { app: "Figma" })).toBe("Allow Figma");
    expect(t("Allow {app}", { app: "פתקים" })).toBe("Allow \u2068פתקים\u2069");
    putWords("he", {});
    expect(t("Allow {app}", { app: "Figma" })).toBe("Allow \u2068Figma\u2069");
  });
});

describe("the language", () => {
  it("is what the person chose, or the first of theirs that is ready", () => {
    expect(tongueFor(null, ["he-IL", "en-IL"], ["en", "he"])).toBe("he");
    expect(tongueFor(null, ["iw", "en"], ["en", "he"])).toBe("he");
    expect(tongueFor("en", ["he-IL"], ["en", "he"])).toBe("en");
    expect(tongueFor(null, ["pt-BR", "de-AT"], ["en", "de"])).toBe("de");
    expect(tongueFor(null, ["pt-BR"], ["en", "de"])).toBe("en");
  });

  it("is never one that nobody has read", () => {
    expect(OFFERED).toEqual(["en"]);
    expect(tongueFor("he", ["he-IL"])).toBe("en");
  });

  it("turns the page around, tells who draws it, and the last choice wins", async () => {
    let told = 0;
    const off = onTongue(() => told++);
    await Promise.all([setTongue("ja"), setTongue("he")]);
    expect([tongue(), told, document.documentElement.lang, document.documentElement.dir]).toEqual(["he", 1, "he", "rtl"]);
    await setTongue("en");
    expect([document.documentElement.dir, t("Settings")]).toEqual(["ltr", "Settings"]);
    off();
  });
});

/** Everything that is put together from what Rust sends, so that no search for `t("…")` finds it. */
const VERBS = ["Send", "Publish", "Submit", "Pay", "Delete", "Share", "Install", "Run", "Upload", "Use", "Click", "Type", "Press", "Scroll", "Drag", "Set", "Choose", "Open"];
const VERBS_WITH_MORE = ["Go ahead", "Select in", "Point at", "Switch to"];
const PUT_TOGETHER = [
  ...VERBS.map((v) => `${v} this?`), ...VERBS_WITH_MORE.map((v) => `${v}?`),
  ...[...VERBS, ...VERBS_WITH_MORE].flatMap((v) => [v, `Don’t ${v.charAt(0).toLowerCase()}${v.slice(1)}`]),
  "Sending to {name}", "Sharing with {name}", "Deleting {name}", "Running {name}", "Uploading {name}", "Pressing {name}",
  "To", "Subject", "Text", "Attached", "File", "Address", "Command line", "First use",
  "This sends something to someone else.", "Other people will be able to see this.", "This submits what is on screen.", "This spends money or places an order.",
  "This deletes something for good.", "This gives others access.", "This installs software.", "This runs a program or command.", "This sends a file off this Mac.", "This can be undone.",
  "Microphone", "Screen & System Audio Recording", "System & App Protection Override", "Accessibility",
];

describe("the files", () => {
  const ui = join(import.meta.dirname, "..");
  const root = join(ui, "../..");
  const found = (folder: string, ends: RegExp, call: RegExp): string[] =>
    readdirSync(folder, { recursive: true, encoding: "utf8" }).filter((f) => ends.test(f) && !/\.test\.|(^|\/)(gallery|target|tests)\//.test(f))
      .flatMap((f) => [...readFileSync(join(folder, f), "utf8").matchAll(call)].map((m) => JSON.parse(`"${m[1]}"`) as string));
  const web = new Set([...found(ui, /\.tsx?$/, /\bt\(\s*"((?:[^"\\]|\\.)*)"/g), ...PUT_TOGETHER]);
  const rust = new Set(found(join(root, "crates"), /\.rs$/, /\bsay!\(\s*"((?:[^"\\\n]|\\["\\n])*)"/g));
  const gaps = (text: string): string[] => [...new Set([...text.matchAll(/\{\w+\}/g)].map((m) => m[0]))].sort();
  const read = (code: string): Words => JSON.parse(readFileSync(join(root, `assets/words/${code}.json`), "utf8")) as Words;

  it("finds the texts at all", () => expect(web.size).toBeGreaterThan(250));

  it.each(["he"])("has every text of the interface in %s", (code) => {
    const words = read(code);
    expect([...web].filter((key) => !Object.hasOwn(words, key))).toEqual([]);
  });

  // Rust shows English for what is missing, so this only has to hold once somebody can choose the language.
  it.each(OFFERED.filter((code) => code !== "en"))("has every text of the whole program in %s", (code) => {
    const words = read(code);
    expect([...web, ...rust].filter((key) => !Object.hasOwn(words, key))).toEqual([]);
  });

  it.each(["he", "es", "fr", "de", "ja"])("has the same gaps and nothing left over in %s", (code) => {
    for (const [key, entry] of Object.entries(read(code))) {
      expect(web.has(key) || rust.has(key), `nobody says “${key}”`).toBe(true);
      if (typeof entry === "string") expect(gaps(entry), key).toEqual(gaps(key));
      else {
        expect(gaps(entry.other ?? ""), key).toEqual(gaps(key));
        // "One step" and "two steps" may do without the number, and without nothing else.
        for (const form of Object.values(entry)) expect([...new Set([...gaps(form), "{n}"])].sort(), key).toEqual(gaps(key));
      }
    }
  });
});
