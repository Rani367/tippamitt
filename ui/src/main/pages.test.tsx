import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type AppEntry, bridge, type Memory, type Permissions, type Routine, type UiCommand, type UiEvent } from "../shared/index.ts";
import { putWords } from "../shared/words.ts";
import Main from "./index.tsx";
import { newest, put } from "./memory.tsx";
import { appsOf, firstSchedule, toggled } from "./routines.tsx";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const weekly: Routine = {
  id: "r1", name: "Weekly report", say: ["send the weekly report to ", 0], gaps: ["Sam"], steps: ["Open Mail", "Click “Send”"],
  schedule: { days: [4], at: "16:00", values: ["Sam"] }, next: null, last: null, stumbled: 2,
};
const tidy: Routine = { id: "r2", name: "Tidy up", say: ["tidy up"], gaps: [], steps: ["Open Finder"], schedule: null, next: null, last: null, stumbled: null };

let memory: Memory;
let routines: Routine[];
let sent: UiCommand[];
let end: () => void = () => {};
let host: HTMLElement;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  memory = { instructions: "Keep mails short.", notes: [{ id: "a", text: "I use Fantastical", at: 100 }, { id: "b", text: "Sam means Sam Okafor", at: 200 }] };
  routines = [weekly, tidy];
  sent = [];
  vi.spyOn(bridge, "memory").mockImplementation(async () => memory);
  vi.spyOn(bridge, "saveMemory").mockImplementation(async (next) => {
    if (next.notes.some((n) => n.text.includes("password"))) throw "I never keep passwords.";
    return (memory = next);
  });
  vi.spyOn(bridge, "routines").mockImplementation(async () => routines);
  vi.spyOn(bridge, "saveRoutine").mockImplementation(async (id, name, schedule) => {
    routines = routines.map((r) => (r.id === id ? { ...r, name, schedule } : r));
    return routines.find((r) => r.id === id)!;
  });
  vi.spyOn(bridge, "removeRoutine").mockImplementation(async (id) => { routines = routines.filter((r) => r.id !== id); });
  vi.spyOn(bridge, "restoreRoutine").mockImplementation(async (id) => {
    const back = [weekly, tidy].find((r) => r.id === id)!;
    routines = [back, ...routines];
    return back;
  });
  vi.spyOn(bridge, "send").mockImplementation(async (command) => void sent.push(command));
});
afterEach(() => {
  end();
  end = () => {};
  putWords("en", {});
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const settle = (ms = 100): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
async function open(page: string, greets = false): Promise<void> {
  location.hash = `#${page}`;
  host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  act(() => root.render(<Main greets={greets} onRestart={() => {}} />));
  end = () => { act(() => root.unmount()); host.remove(); };
  await settle(400);
}
const button = (name: string, at = 0): HTMLButtonElement => {
  const all = [...host.querySelectorAll("button")].filter((b) => b.textContent!.startsWith(name) && !b.closest("dialog:not([open])"));
  if (!all[at]) throw new Error(`no button “${name}”`);
  return all[at];
};
const press = async (name: string, at = 0): Promise<void> => { await act(async () => button(name, at).click()); await settle(0); };
async function write(field: HTMLInputElement | HTMLTextAreaElement, text: string): Promise<void> {
  await act(async () => {
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value")!.set!.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}
const field = (label: string): HTMLInputElement => {
  const words = [...host.querySelectorAll("label")].find((l) => l.textContent === label)!;
  return document.getElementById(words.htmlFor) as HTMLInputElement;
};

describe("Tip beside the pages", () => {
  const isAway = (): boolean => host.querySelector(".resident-tip")!.hasAttribute("data-out");
  /** What the shell tells of him. */
  let say: (event: UiEvent) => void;
  beforeEach(() => {
    const heard = new Set<(event: UiEvent) => void>();
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { heard.add(handler); return () => void heard.delete(handler); });
    say = (event) => act(() => heard.forEach((handler) => handler(event)));
  });

  it("is not here before, while and until he has said hello at the notch, also if the page has missed his wave", async () => {
    for (const isHeard of [true, false]) {
      await open("activity", true);
      expect(isAway()).toBe(true);
      expect(host.querySelector(".resident-title")!.textContent).toBe("Home");
      say({ type: "phase", phase: "done", epoch: 1 });
      if (isHeard) say({ type: "hello" });
      await settle(14_000);
      expect(isAway()).toBe(true);
      say({ type: "phase", phase: "resting", epoch: 1 });
      await settle(50);
      expect(isAway()).toBe(false);
      end();
    }
  });
  it("does not stay away if he never looks out, and is here for everybody who just opens the window", async () => {
    await open("activity", true);
    await settle(3_000);
    expect(isAway()).toBe(false);
    end();
    await open("activity");
    expect(isAway()).toBe(false);
  });
});

describe("Memory", () => {
  it("shows the newest first, and puts a note back where its time says", () => {
    expect(newest(memory.notes).map((n) => n.id)).toEqual(["b", "a"]);
    expect(put([memory.notes[1]!], memory.notes[0]!).map((n) => n.id)).toEqual(["a", "b"]);
    expect(put([memory.notes[0]!], memory.notes[1]!).map((n) => n.id)).toEqual(["a", "b"]);
  });

  it("erases at once, and brings it back", async () => {
    await open("memory");
    await press("Erase Sam means");
    expect(memory.notes.map((n) => n.id)).toEqual(["a"]);
    expect(host.textContent).toContain("Erased.");
    await press("Undo");
    expect(memory.notes.map((n) => n.id)).toEqual(["a", "b"]);
    expect(document.activeElement?.getAttribute("data-erase")).toBe("b");
  });

  it("adds a note on top of what Tip was told in the meantime", async () => {
    await open("memory");
    memory = { ...memory, notes: [...memory.notes, { id: "said", text: "Mum is Ruth", at: 300 }] };
    await write(field("Something to remember"), "  My desk is 4B ");
    await press("Add");
    expect(memory.notes.map((n) => n.text)).toEqual(["I use Fantastical", "Sam means Sam Okafor", "Mum is Ruth", "My desk is 4B"]);
    expect(field("Something to remember").value).toBe("");
  });

  it("says why something was not kept, and leaves the words there", async () => {
    await open("memory");
    await write(field("Something to remember"), "my password is hunter2");
    await press("Add");
    expect(host.textContent).toContain("I never keep passwords.");
    expect(field("Something to remember").value).toBe("my password is hunter2");
    expect(memory.notes).toHaveLength(2);
  });

  it("changes a note, and gives the focus back", async () => {
    await open("memory");
    await press("Edit Sam means");
    await write(field("Change this"), "Sam means Sam Rivera");
    await press("Save");
    expect(memory.notes[1]).toMatchObject({ id: "b", text: "Sam means Sam Rivera", at: 200 });
    expect(document.activeElement?.getAttribute("data-edit")).toBe("b");
  });

  it("saves how Tip should work by itself, also when the page is left at once", async () => {
    await open("memory");
    await write(field("How Tip should work"), "Be brief.");
    expect(memory.instructions).toBe("Keep mails short.");
    await settle(900);
    expect([memory.instructions, host.textContent!.includes("Saved")]).toEqual(["Be brief.", true]);
    await write(field("How Tip should work"), "Be kind.");
    end();
    end = () => {};
    await settle(0);
    expect(memory.instructions).toBe("Be kind.");
  });
});

describe("the apps of a routine", () => {
  const app = (name: string, icon: string | null): AppEntry => ({ bundle_id: name, name, icon_png_base64: icon, rule: "allow", allowed_by_macos: true });
  it("are those it opens, once each, and only with a real icon", () => {
    const steps = ["Open Mail", "Click “Send”", "Open Notes", "Open Mail", "Open Figma"];
    expect(appsOf({ steps }, [app("Mail", "a"), app("Figma", null), app("Notes", "b")]).map((a) => a.name)).toEqual(["Mail", "Notes"]);
  });
});

describe("Routines", () => {
  it("starts repeating at the next full hour, and stops without a day", () => {
    expect(firstSchedule(["Sam"], new Date(2026, 11, 29, 21, 14))).toEqual({ days: [1], at: "22:00", values: ["Sam"] });
    expect(firstSchedule([], new Date(2026, 11, 29, 23, 14))).toEqual({ days: [2], at: "00:00", values: [] });
    const friday = { days: [4], at: "16:00", values: [] };
    expect(toggled(friday, 0)?.days).toEqual([0, 4]);
    expect(toggled(friday, 4)).toBeNull();
  });

  it("asks only for what is missing before it runs", async () => {
    await open("routines");
    await press("Run Tidy up");
    expect(sent).toEqual([{ type: "run", routine: "r2", values: [] }]);
    await press("Run Weekly");
    const gap = host.querySelector<HTMLInputElement>("dialog[open] input")!;
    expect([gap.value, gap.getAttribute("aria-label")]).toEqual(["Sam", "send the weekly report to"]);
    const go = host.querySelector<HTMLButtonElement>('dialog[open] button[type="submit"]')!;
    await write(gap, " ");
    expect(go.disabled).toBe(true);
    await write(gap, "Dana");
    await act(async () => go.form!.requestSubmit());
    expect(sent.at(-1)).toEqual({ type: "run", routine: "r1", values: ["Dana"] });
  });

  it("saves each change of the time, and keeps the last full sentence", async () => {
    await open("routines");
    await act(async () => host.querySelector<HTMLInputElement>('[aria-label="Monday"]')!.click());
    expect(routines[0]!.schedule).toEqual({ days: [0, 4], at: "16:00", values: ["Sam"] });
    const gap = host.querySelector<HTMLInputElement>(".when .fill input")!;
    await write(gap, "");
    await settle(1000);
    expect(routines[0]!.schedule!.values).toEqual(["Sam"]);
    await write(gap, "Dana");
    await settle(1000);
    expect(routines[0]!.schedule!.values).toEqual(["Dana"]);
  });

  it("is erased at once, and can be brought back as it was", async () => {
    await open("routines");
    await press("Erase");
    expect(routines.map((r) => r.id)).toEqual(["r2"]);
    expect(host.textContent).toContain("Erased.");
    await press("Undo");
    expect(routines[0]).toEqual(weekly);
    expect(host.textContent).not.toContain("Erased.");
    expect(host.textContent).toContain("Weekly report");
    vi.mocked(bridge.removeRoutine).mockRejectedValueOnce("Your disk is full.");
    await press("Erase");
    expect(host.textContent).toContain("Your disk is full.");
    expect(host.textContent).toContain("Weekly report");
  });

  it("says where Tip had to find another way", async () => {
    await open("routines");
    expect(host.textContent!.match(/another way at step 2 last time/g)).toHaveLength(1);
  });
});

describe("the window", () => {
  it("shows no machinery on any page, and an old way to the models leads to the first page", async () => {
    for (const page of ["activity", "routines", "memory", "apps", "settings", "models"]) {
      await open(page);
      const { textContent } = host;
      expect(textContent!.length, page).toBeGreaterThan(80);
      expect(textContent, page).not.toMatch(/\d+B\b|GGUF|Splash|llama|token|licen[cs]e|huggingface|\bmodels?\b|engine/i);
      if (page === "models") expect(host.querySelector("h1")?.textContent).toBe("Activity");
      end();
      end = () => {};
    }
  });

  it("has credits in one place, and details only with the Option key", async () => {
    await open("settings");
    await press("About Tippamitt");
    const about = (): string => host.querySelector("dialog[open]")?.textContent ?? "";
    await settle();
    expect(about()).toContain("Apache-2.0");
    expect(about()).toContain("Version 1.0.0");
    expect(about()).not.toContain("macOS 27");
    await press("Close");
    await act(async () => void button("About Tippamitt").dispatchEvent(new MouseEvent("click", { altKey: true, bubbles: true })));
    await settle(400);
    expect(about()).toContain("macOS 27");
  });

  it("shows About over Settings when the menu asks for it", async () => {
    for (const [page, knows] of [["about", false], ["support", true]] as const) {
      await open(page);
      expect(host.querySelector("h1")?.textContent).toBe("Settings");
      expect(host.querySelector("dialog[open]")!.textContent).toContain("Apache-2.0");
      expect(host.querySelector("dialog[open]")!.textContent!.includes("macOS 27")).toBe(knows);
      end();
    }
    end = () => {};
  });

  it("forgets notes, routines and activity together, after asking once", async () => {
    const cleared = vi.spyOn(bridge, "clearHistory").mockResolvedValue();
    await open("settings");
    await press("Forget everything");
    expect(memory.notes).toHaveLength(2);
    await press("Forget everything", 1);
    await settle();
    expect([memory, routines, cleared.mock.calls.length]).toEqual([{ instructions: "", notes: [] }, [], 1]);
    expect(host.textContent).toContain("Forgotten.");
  });

  it("changes its language while it is open", async () => {
    await open("settings");
    await act(async () => putWords("he", { Settings: "הגדרות" }));
    expect(host.querySelector("h1")?.textContent).toBe("הגדרות");
  });

  it("keeps names and steps of other apps apart from the words around them", async () => {
    await open("activity");
    for (const row of host.querySelectorAll(".task-title, .task-more li span")) expect(row.querySelector("bdi"), row.textContent!).not.toBeNull();
    end();
    await open("routines");
    for (const row of host.querySelectorAll(".task-title, .steps li")) expect(row.querySelector("bdi"), row.textContent!).not.toBeNull();
    await open("memory");
    for (const row of host.querySelectorAll(".note-words p:first-child")) expect(row.querySelector("bdi"), row.textContent!).not.toBeNull();
  });
});

describe("the microphone", () => {
  const turn = async (microphone_off: boolean): Promise<void> => {
    await act(async () => void bridge.saveSettings({ microphone_off }));
    await settle();
  };
  const allow = (microphone: Permissions["microphone"]): void => {
    const now: Permissions = { microphone, screen: "granted", control: "granted", control_name: "Accessibility", per_app_control: false };
    vi.spyOn(bridge, "permissions").mockImplementation(async () => now);
    vi.spyOn(bridge, "onPermissions").mockImplementation((handler) => { handler(now); return () => {}; });
  };
  afterEach(() => void bridge.saveSettings({ microphone_off: false }));

  it("is no choice in Settings, and what is about speaking is always there", async () => {
    for (const off of [true, false]) {
      await turn(off);
      await open("settings");
      const talking = [...host.querySelectorAll(".group")].find((g) => g.querySelector("h2")!.textContent === "Talking to Tip")!;
      expect(talking.querySelector("input[type=radio]")).toBeNull();
      expect(talking.textContent).toContain("Talk or type, whichever you like.");
      expect(field("Keep listening").checked).toBe(true);
      expect(host.textContent).toContain("Tip understands");
      end();
      end = () => {};
    }
  });

  it("is never called a problem, on no page", async () => {
    for (const state of ["denied", "unknown"] as const) {
      allow(state);
      for (const page of ["activity", "routines", "memory", "apps", "settings"]) {
        await open(page);
        expect(host.textContent, page).not.toMatch(/holding Tip back|can’t hear|needs your yes/);
        end();
        end = () => {};
      }
    }
  });

  it("shows him reading while it is off, and listening once it is open", async () => {
    const handlers: ((event: UiEvent) => void)[] = [];
    const tell = (event: UiEvent): void => handlers.forEach((handler) => handler(event));
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { handlers.push(handler); return () => {}; });
    const words = (): string => host.querySelector(".resident")!.textContent!;
    await turn(true);
    await open("memory");
    expect(words()).toContain("Asleep");
    await act(async () => tell({ type: "phase", phase: "listening", epoch: 2 }));
    expect(words()).toContain("Reading along");
    await turn(false);
    await act(async () => tell({ type: "microphone", open: true }));
    expect(words()).toContain("The microphone is on.");
    end();
    end = () => {};
    // macOS keeps it from him, so he cannot be listening either.
    allow("denied");
    handlers.length = 0;
    await open("memory");
    await act(async () => tell({ type: "phase", phase: "listening", epoch: 3 }));
    expect(words()).toContain("Reading along");
  });
});

describe("Tip in the sidebar", () => {
  it("leads to System Settings when macOS has taken something away", async () => {
    const opened: string[] = [];
    const asked: string[] = [];
    vi.spyOn(bridge, "openPermissionSettings").mockImplementation(async (kind) => void opened.push(kind));
    vi.spyOn(bridge, "requestPermission").mockImplementation(async (kind) => void asked.push(kind));
    const all = { microphone: "granted", screen: "denied", control: "granted", control_name: "Accessibility", per_app_control: false } as const;
    vi.spyOn(bridge, "permissions").mockImplementation(async () => all);
    let tell: (p: Permissions) => void = () => {};
    vi.spyOn(bridge, "onPermissions").mockImplementation((handler) => { tell = handler; handler(all); return () => {}; });
    await open("activity");
    expect(host.querySelector(".resident")!.textContent).toContain("Tip needs your yes");
    await press("Turn on");
    expect([opened, asked]).toEqual([["screen"], []]);
    await act(async () => tell({ ...all, screen: "granted" }));
    expect(host.querySelector(".resident")!.textContent).not.toContain("Tip needs your yes");
  });
});
