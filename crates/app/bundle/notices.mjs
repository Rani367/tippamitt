#!/usr/bin/env node
// Writes the licences of everything that is compiled into the app: the Rust crates, the web packages and the fonts.
//
//   node notices.mjs DIR   DIR is the `licences` folder. What fetch.sh put there is taken into the same text.
//
// Stops at a package whose licence text it cannot find, so nothing new is ever given away without one.
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../../..");
const out = process.argv[2] && resolve(process.argv[2]);
if (!out) fail("usage: notices.mjs DIR");
const NOTICES = "THIRD-PARTY-NOTICES.txt";

const MIT = (holder) => `MIT License

Copyright (c) ${holder}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
`;

/** Crates that were published without their text. It is the one of this other crate, from the same project or under the same licence. */
const TEXT_IS_WITH = { "alloc-stdlib": "alloc-no-stdlib", "pulp-wasm-simd-flag": "pulp", selectors: "cssparser", "sonora-aec3": "sonora" };
/** The same, where no crate of the project has the text. */
const OBJC2 = MIT("Mads Marquart and the other authors of objc2");
const TEXT_IS = { block2: OBJC2, objc2: OBJC2, "objc2-encode": OBJC2, "objc2-foundation": OBJC2 };

const IS_TEXT = /^(un)?licen[cs]e|^copying|^copyright|^notice|^third.party/i;
const IS_CODE = /\.(rs|swift|c|h|cpp|py|js|ts)$/i;

function fail(words) {
  console.error(words);
  process.exit(1);
}

const run = (program, ...args) => execFileSync(program, args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
const read = (file) => readFileSync(file, "utf8").replaceAll("\r\n", "\n").replace(/^\s*\n/, "").trimEnd();

/** The licence texts in a package, also those of what it brings along. */
function textsIn(folder, all = false) {
  return readdirSync(folder, { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1)).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return entry.name === "node_modules" ? [] : textsIn(path, all || /^\.?licen[cs]es$/i.test(entry.name));
    return (all || IS_TEXT.test(entry.name)) && !IS_CODE.test(entry.name) ? [read(path)] : [];
  });
}

function crates() {
  const target = "aarch64-apple-darwin";
  const known = new Map(JSON.parse(run("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target)).packages
    .map((p) => [`${p.name} v${p.version}`, p]));
  const tree = run("cargo", "tree", "--locked", "-p", "app", "-p", "engine", "-e", "normal", "--target", target, "--prefix", "none", "--no-dedupe", "--format", "{p}");
  const shipped = [...new Set(tree.split("\n").filter(Boolean).map((line) => line.split(" ").slice(0, 2).join(" ")))].sort().map((id) => known.get(id));
  const theirs = shipped.filter((p) => p.source);
  const folder = (p) => dirname(p.manifest_path);
  return theirs.map((p) => {
    let texts = textsIn(folder(p));
    if (!texts.length && p.license?.includes("Apache-2.0")) texts = [read(join(root, "LICENSE"))];
    if (!texts.length && TEXT_IS[p.name]) texts = [TEXT_IS[p.name].trimEnd()];
    if (!texts.length) texts = theirs.filter((other) => other.name === TEXT_IS_WITH[p.name]).flatMap((other) => textsIn(folder(other)));
    return { name: p.name, version: p.version, licence: p.license ?? "see its text", home: p.repository ?? p.homepage ?? "", texts };
  });
}

function webPackages() {
  const { packages } = JSON.parse(read(join(root, "ui/package-lock.json")));
  return Object.entries(packages).filter(([path, p]) => path && !p.dev).map(([path, p]) => {
    const folder = join(root, "ui", path);
    const { homepage = "" } = JSON.parse(read(join(folder, "package.json")));
    return { name: path.replace(/^.*node_modules\//, ""), version: p.version, licence: p.license, home: homepage, texts: textsIn(folder) };
  });
}

const parts = [...webPackages(), ...crates()];
const without = parts.filter((p) => !p.texts.length);
if (without.length) fail(`No licence text was found for ${without.map((p) => `${p.name} ${p.version} (${p.licence})`).join(", ")}. Say in ${basename(import.meta.filename)} where it is.`);

mkdirSync(out, { recursive: true });
rmSync(join(out, NOTICES), { force: true });
const own = "Tippamitt-LICENSE.txt";
const rust = "rust-COPYRIGHT.html";
copyFileSync(join(root, "LICENSE"), join(out, own));
copyFileSync(join(run("rustc", "--print", "sysroot").trim(), "share/doc/rust/COPYRIGHT-library.html"), join(out, rust));

const users = new Map();
for (const { name, version, texts } of parts) for (const text of new Set(texts)) users.set(text, [...(users.get(text) ?? []), `${name} ${version}`]);
const beside = readdirSync(out).filter((file) => file.endsWith(".txt") && file !== own).sort();
const line = "=".repeat(80);
const chapter = (title, text) => `${line}\n${title}\n${line}\n\n${text}\n`;

writeFileSync(join(out, NOTICES), [
  "Tippamitt is made with the work of many others. Thank you.\n",
  "Tippamitt itself is under the Apache License 2.0, which is the first text below. After it come the engines and voice\nmodels inside the app, then a list of all other parts, and then their texts.\n",
  `The standard library of Rust is part of the app too, under the MIT License or the Apache License 2.0. Its notices are\nin ${rust}, beside this file.\n`,
  chapter("Tippamitt", read(join(root, "LICENSE"))),
  ...beside.map((file) => chapter(file.replace(/\.txt$/, ""), read(join(out, file)))),
  chapter("All other parts", parts.map((p) => [`${p.name} ${p.version}`, p.licence, p.home].filter(Boolean).join(", ")).join("\n")),
  ...[...users].map(([text, names]) => chapter(names.join(", ").replace(/(.{1,78})(?: |$)/g, "$1\n").trim(), text)),
].join("\n"));
// Whoever opens it from the app must not be able to change it by accident, because that would break the app's signature.
chmodSync(join(out, NOTICES), 0o444);
console.log(`The licences of ${parts.length} parts are in ${join(out, NOTICES)}`);
