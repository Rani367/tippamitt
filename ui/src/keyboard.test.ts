import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, it } from "vitest";

const files = readdirSync(import.meta.dirname, { recursive: true, encoding: "utf8" }).filter((f) => f.endsWith(".tsx") && !f.includes(".test."));

// See the note at the top of shared/controls/index.tsx.
it("puts every native control in reach of the Tab key in WebKit", () => {
  const missing = files.flatMap((file) =>
    [...readFileSync(join(import.meta.dirname, file), "utf8").matchAll(/<(?:button|input|select|textarea|a)(?=[ >])(?! tabIndex=)[^\n]{0,60}/g)].map((m) => `${file}: ${m[0]}`));
  expect(files.length).toBeGreaterThan(5);
  expect(missing).toEqual([]);
});
