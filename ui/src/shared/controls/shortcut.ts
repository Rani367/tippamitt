/** Shortcuts are written "Control+Option+Shift+Command+K". Rust reads any case and the short names, such as "ctrl+opt+space". */
export const MODIFIERS = ["Control", "Option", "Shift", "Command"] as const;
export type Modifier = (typeof MODIFIERS)[number];

const SIGN: Record<string, string> = {
  Control: "⌃", Option: "⌥", Shift: "⇧", Command: "⌘",
  Up: "↑", Down: "↓", Left: "←", Right: "→",
};

export interface Pressed { ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean; code: string; key?: string }

const NAMED: Record<string, string> = {
  Space: "Space", Enter: "Return", Tab: "Tab",
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
  Comma: ",", Period: ".", Slash: "/", Semicolon: ";", Quote: "'", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Backquote: "`", Minus: "-", Equal: "=",
};

/** The key on the keyboard, not the character: Option turns letters into other characters. */
export function keyOf(code: string): string | null {
  return NAMED[code] ?? /^Key([A-Z])$/.exec(code)?.[1] ?? /^Digit(\d)$/.exec(code)?.[1] ?? /^F([1-9]|1\d)$/.exec(code)?.[0] ?? null;
}

export const heldBy = (e: Pressed): Modifier[] =>
  MODIFIERS.filter((m) => ({ Control: e.ctrlKey, Option: e.altKey, Shift: e.shiftKey, Command: e.metaKey })[m]);

export type Reading = { ok: true; shortcut: string } | { ok: false; why: string } | null;

/** Shortcuts that macOS or nearly every app already uses for something people rely on. */
const TAKEN: Record<string, string> = {
  "Command+Space": "Spotlight", "Command+Tab": "switching apps", "Command+Q": "quitting apps", "Command+W": "closing windows", "Command+H": "hiding apps", "Command+M": "minimising windows",
  "Command+C": "Copy", "Command+V": "Paste", "Command+X": "Cut", "Command+Z": "Undo", "Command+A": "Select all", "Command+S": "Save", "Command+N": "new windows", "Command+T": "new tabs", "Command+F": "Find", "Command+P": "Print",
  "Command+,": "app settings", "Control+Space": "switching the keyboard language", "Option+Command+Escape": "Force Quit",
  "Shift+Command+3": "screenshots", "Shift+Command+4": "screenshots", "Shift+Command+5": "screenshots",
};

/** Reads a key press as a shortcut. Null while only modifiers are down. */
export function read(e: Pressed): Reading {
  if (/^(Control|Alt|AltGraph|Shift|Meta|OS|Fn|CapsLock|Dead)$/.test(e.key ?? "") && !keyOf(e.code)) return null;
  if (/^(Control|Alt|Shift|Meta|OS)(Left|Right)?$|^(Fn|CapsLock)$/.test(e.code)) return null;
  const key = keyOf(e.code);
  if (!key) return { ok: false, why: "That key can’t be part of a shortcut. Try a letter, a number or Space." };
  const held = heldBy(e);
  const shortcut = [...held, key].join("+");
  const plain = held.length === 0 || (held.length === 1 && held[0] === "Shift");
  if (plain && !/^F\d+$/.test(key)) return { ok: false, why: "Add Control, Option or Command, so that normal typing doesn’t start Tip." };
  const use = TAKEN[shortcut];
  if (use) return { ok: false, why: `${shortcut.replaceAll("+", " ")} is already used for ${use}. Try another one.` };
  return { ok: true, shortcut };
}

const ALIAS: Record<string, string> = { alt: "Option", opt: "Option", cmd: "Command", meta: "Command", super: "Command", ctrl: "Control" };

/** The keys of a shortcut, as they are printed on a keyboard. */
export const partsOf = (shortcut: string): string[] =>
  shortcut.split("+").map((p) => p.trim().toLowerCase()).filter(Boolean).map((p) => ALIAS[p] ?? p.charAt(0).toUpperCase() + p.slice(1));

/** For a screen reader and for running text: "Option Space". */
export const spoken = (shortcut: string): string => partsOf(shortcut).join(" ");

export const signOf = (part: string): string | null => SIGN[part] ?? null;

export function matches(e: Pressed, shortcut: string): boolean {
  const key = keyOf(e.code);
  return key !== null && [...heldBy(e), key].join("+") === [...MODIFIERS.filter((m) => partsOf(shortcut).includes(m)), partsOf(shortcut).at(-1)].join("+");
}
