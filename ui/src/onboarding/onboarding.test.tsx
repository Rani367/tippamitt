import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PLACES, project, view } from "../shared/forest/index.ts";
import { bridge, type DownloadProgress, type Hardware, type Model, type PermissionKind, type Permissions, type UiEvent } from "../shared/index.ts";
import { type Act, clampStop, type Climb } from "./climb.ts";
import { type Moment, onMoment, tell } from "./moments.ts";
import { LATE_MS, nextOf, viewOf } from "./permission.ts";
import { curve, Interrupted, Pointer } from "./pointer.ts";
import { ACORNS, acornsOf, type Facts, type Known, settle, type Settle, type Settling, useSettle } from "./settle.ts";
import { Hello, Home, missing, PermissionStop, SettlingIn } from "./stops.tsx";
import { Travel } from "./travel.ts";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const none: Permissions = { microphone: "unknown", screen: "unknown", control: "unknown", control_name: "System & App Protection Override", per_app_control: true };
const all: Permissions = { ...none, microphone: "granted", screen: "granted", control: "granted" };

describe("the saved step", () => {
  it("always leads to a stop that exists", () => {
    expect([0, 4, 5, 6, 40, -3, Number.NaN].map(clampStop)).toEqual([0, 4, 5, 5, 5, 0, 0]);
  });
});

describe("permissions", () => {
  it("goes from asking to late help, and any grant wins", () => {
    expect(viewOf("unknown", false, 0)).toBe("ask");
    expect(viewOf("denied", false, 0)).toBe("denied");
    expect(viewOf("denied", true, 0)).toBe("waiting");
    expect(viewOf("unknown", true, LATE_MS)).toBe("late");
    expect(viewOf("some_apps", true, LATE_MS)).toBe("on");
    expect(viewOf("granted", false, 0)).toBe("on");
  });

  it("walks through what is left, in order", () => {
    expect(nextOf(none, [])).toBe("microphone");
    expect(nextOf(none, ["microphone"])).toBe("screen");
    expect(nextOf({ ...none, microphone: "granted", screen: "granted" }, [])).toBe("control");
    expect(nextOf(all, [])).toBeNull();
  });

  describe("one button", () => {
    let asked: PermissionKind[];
    let opened: PermissionKind[];
    beforeEach(() => {
      vi.useFakeTimers();
      asked = [];
      opened = [];
      vi.spyOn(bridge, "requestPermission").mockImplementation(async (kind) => void asked.push(kind));
      vi.spyOn(bridge, "openPermissionSettings").mockImplementation(async (kind) => void opened.push(kind));
    });
    afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
    const show = (first: Permissions, typing = false) => {
      const next = vi.fn();
      let typesOnly = typing, last = first;
      const host = document.createElement("div");
      const root = createRoot(host);
      const draw = (permissions: Permissions, current = true): void => {
        last = permissions;
        act(() => root.render(<PermissionStop climb={null} permissions={permissions} typesOnly={typesOnly} onChoose={choose} current={current} onNext={next} />));
      };
      const choose = async (on: boolean): Promise<void> => {
        typesOnly = on;
        draw(last);
      };
      /** As the arrow keys and a click do. */
      const pick = (words: string): Promise<void> => act(async () => [...host.querySelectorAll("label")].find((l) => l.textContent === words)!.querySelector("input")!.click());
      draw(first);
      const press = (words: string): void => act(() => [...host.querySelectorAll("button")].find((b) => b.textContent === words)!.click());
      const wait = (ms: number): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
      return { host, next, draw, press, pick, wait, end: () => act(() => root.unmount()) };
    };

    it("asks for all three, one after the other, and climbs on", async () => {
      const { host, next, draw, press, wait, end } = show(none);
      await wait(5000);
      expect(asked).toEqual([]);
      press("Let’s do it");
      await wait(1000);
      expect(asked).toEqual(["microphone"]);
      draw({ ...none, microphone: "granted" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen"]);
      draw({ ...none, microphone: "granted", screen: "granted" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen", "control"]);
      expect(opened).toEqual(["control"]);
      expect(host.textContent).toContain("Override System Protections");
      expect(next).not.toHaveBeenCalled();
      draw(all);
      await wait(5000);
      expect(next).toHaveBeenCalledTimes(1);
      end();
    });
    it("goes on without the microphone when the person turns it down", async () => {
      const { draw, press, wait, end } = show(none);
      press("Let’s do it");
      await wait(1000);
      draw({ ...none, microphone: "denied" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen"]);
      end();
    });
    it("never puts a second prompt on top of the first when the microphone was off before", async () => {
      const { press, wait, end } = show({ ...none, microphone: "denied" });
      press("Let’s do it");
      await wait(3000);
      expect(opened).toEqual([]);
      expect(asked).toEqual(["screen"]);
      end();
    });
    it("goes to the microphone when nothing else is missing", async () => {
      const { press, wait, end } = show({ ...all, microphone: "denied" });
      press("Let’s do it");
      await wait(1000);
      expect(opened).toEqual(["microphone"]);
      end();
    });
    it("takes the way through System Settings where macOS would not ask again", async () => {
      const { press, wait, end } = show({ ...all, screen: "denied" });
      press("Carry on");
      await wait(1000);
      expect(asked).toEqual([]);
      expect(opened).toEqual(["screen"]);
      end();
    });
    it("stays when everything was on before", async () => {
      const { next, wait, end } = show(all);
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      end();
    });
    it("offers typing as an equal choice, and then never asks about the microphone", async () => {
      const { host, draw, press, pick, wait, next, end } = show(none);
      const ways = [...host.querySelectorAll<HTMLInputElement>("input[type=radio]")];
      expect(ways.map((w) => [w.closest("label")!.textContent, w.checked])).toEqual([["I’ll speak", true], ["I’d rather type", false]]);
      expect(host.textContent).toContain("so I can hear you");
      await pick("I’d rather type");
      expect(host.textContent).toContain("won’t even ask");
      expect(host.textContent).toContain("about two things");
      expect(host.textContent).not.toContain("so I can hear you");
      press("Let’s do it");
      await wait(1000);
      expect(asked).toEqual(["screen"]);
      draw({ ...none, screen: "granted" });
      await wait(1000);
      expect(asked).toEqual(["screen", "control"]);
      draw({ ...none, screen: "granted", control: "granted" });
      expect(host.querySelector("h1")!.textContent).toBe("Thank you");
      await wait(5000);
      expect(next).toHaveBeenCalledTimes(1);
      end();
    });
    it("lets the person change their mind, and never leaves by itself for that", async () => {
      const { host, pick, wait, next, end } = show({ ...all, microphone: "denied" });
      await pick("I’d rather type");
      expect(host.querySelector("h1")!.textContent).toBe("Thank you");
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      await pick("I’ll speak");
      expect(host.querySelector("h1")!.textContent).toBe("I need your yes");
      end();
    });
    it("stays when the person has gone on by themselves", async () => {
      const { next, draw, wait, end } = show(none);
      draw(all);
      draw(all, false);
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      end();
    });
  });
});

describe("what is still missing at the end", () => {
  it("names the permissions that are off, and nothing else", () => {
    expect(missing({ ...all, control: "some_apps" })).toBeNull();
    expect(missing(none)).toBe("I still need your yes for the microphone, the screen and your apps.");
    expect(missing(none, true)).toBe("I still need your yes for the screen and your apps.");
    expect(missing({ ...all, microphone: "denied" }, true)).toBeNull();
  });
});

/** Nothing can be asked of it. */
const quiet: Omit<Settling, "now"> = { begin: () => {}, anyway: () => {}, wake: () => {}, failed: false };

describe("settling in", () => {
  const model = (state: Model["state"], more: Partial<Model> = {}): Model => ({ id: "a", kind: "agent", name: "Secret 35B", source: "secret.example", license: "Secret-1.0", download_bytes: 20e9, missing_bytes: 0, memory_gb: 20, recommended: true, fits: true, note: "secret", state, active: false, ...more });
  const voice = (state: Model["state"]): Model => model(state, { id: "v", kind: "voice", download_bytes: 1e9, recommended: false });
  const mac: Hardware = { chip: "Apple M5", memory_gb: 32, free_disk_gb: 400, macos: "27.3", supported: true };
  const facts = (state: Model["state"], more: Partial<Facts> = {}): Facts => ({ models: [model("available", { id: "b", recommended: false }), model(state), voice("available")], known: new Map(), mac, begun: false, cut: false, ...more });
  const some = (bytes: number, rate = 0, trouble: Known["trouble"] = null): Facts["known"] => new Map([["a", { bytes, rate, trouble }]]);

  it("asks once, with the room for what he needs", () => {
    expect(settle(facts("available"))).toEqual({ state: "new", room: "20 GB" });
    expect(settle(facts("available", { begun: true }))).toMatchObject({ state: "coming", share: 0 });
    expect(settle({ ...facts("available"), models: null })).toEqual({ state: "unknown" });
  });
  it("says how long it takes, and goes on in silence after a break or a broken file", () => {
    expect(settle(facts("downloading", { known: some(10e9, 35e6) }))).toEqual({ state: "coming", share: 0.5, left: "about 5 minutes left", cut: false });
    for (const trouble of ["broken", "refused"] as const) expect(settle(facts("failed", { known: some(10e9, 0, trouble) }))).toMatchObject({ state: "coming", cut: false });
    expect(settle(facts("failed", { known: some(10e9, 0, "offline") }))).toMatchObject({ state: "coming", cut: true });
    expect(settle(facts("failed", { known: some(10e9), cut: true }))).toMatchObject({ state: "coming", cut: true });
  });
  it("does not seem well while something that is in use has to come again", () => {
    const used = (state: Model["state"]): Settle => settle(facts(state, { models: [model(state, { active: true })], known: some(10e9, 35e6) }));
    expect(used("ready")).toEqual({ state: "here" });
    expect(used("downloading")).toMatchObject({ state: "coming", share: 0.5 });
  });
  it("says how much room is missing, in the words that Rust counted", () => {
    const tight = (state: Model["state"], missing_bytes: number): Settle => settle(facts(state, { models: [model(state, { missing_bytes })] }));
    expect(tight("available", 21.7e9)).toEqual({ state: "full", missing: "22 GB" });
    expect(tight("failed", 9.7e9)).toEqual({ state: "full", missing: "10 GB" });
    expect(tight("failed", 1e6)).toEqual({ state: "full", missing: "1 GB" });
    expect(tight("downloading", 5e9).state).toBe("coming");
  });
  it("does not spend somebody’s money without a yes, and says what is still to come", () => {
    expect(settle(facts("paused", { known: some(8.4e9, 0, "costly") }))).toEqual({ state: "costly", rest: "12 GB" });
    const host = document.createElement("div"), root = createRoot(host), anyway = vi.fn();
    act(() => root.render(<SettlingIn settling={{ ...quiet, now: { state: "costly", rest: "12 GB" }, anyway }} onNext={() => {}} />));
    act(() => [...host.querySelectorAll("button")].find((b) => b.textContent === "Use it anyway")!.click());
    expect(anyway).toHaveBeenCalledOnce();
    act(() => root.unmount());
  });
  it("knows a Mac that is too small from one that is too old", () => {
    const no = { models: [model("available", { recommended: false, fits: false })] };
    expect(settle(facts("available", { ...no, mac: { ...mac, supported: false, memory_gb: 8 } }))).toEqual({ state: "unfit", old: false });
    expect(settle(facts("available", { ...no, mac: { ...mac, supported: false, chip: "Intel Core i7" } }))).toEqual({ state: "unfit", old: true });
  });
  it("fills the store: one acorn at once, the last one when all is here", () => {
    const at = (share: number): number => acornsOf({ state: "coming", share, left: null, cut: false });
    expect([0, 0.5, 0.999, 1].map(at)).toEqual([1, 5, 9, 9]);
    expect(acornsOf(settle(facts("ready")))).toBe(ACORNS);
    expect(acornsOf({ state: "new", room: "" })).toBe(0);
  });
  it("shows one big button and never what is inside", () => {
    const host = document.createElement("div"), root = createRoot(host);
    const all = [facts("available"), facts("downloading", { known: some(1e9, 1e6) }), facts("ready"), facts("failed", { models: [model("failed", { missing_bytes: 1e9 })] }), facts("paused", { known: some(0, 0, "costly") }), facts("failed", { known: some(0, 0, "damaged") }), facts("available", { models: null }), facts("available", { mac: { ...mac, supported: false } })];
    expect(new Set(all.map((f) => settle(f).state)).size).toBe(all.length);
    for (const f of all) {
      act(() => root.render(<SettlingIn settling={{ ...quiet, now: settle(f) }} onNext={() => {}} />));
      expect(host.querySelectorAll("button.is-primary")).toHaveLength(1);
      expect(host.textContent).not.toMatch(/secret|35B|model|licen|download/i);
    }
    act(() => root.unmount());
  });
  it("never blames the Mac when nothing is known about it", () => {
    expect(settle(facts("available", { models: [], mac: { ...mac, chip: "Mac", memory_gb: 0, supported: false } }))).toEqual({ state: "unknown" });
  });
});

describe("getting everything here", () => {
  const mac: Hardware = { chip: "Apple M5", memory_gb: 32, free_disk_gb: 400, macos: "27.3", supported: true };
  let now: Model, asked: [string, boolean][], tell: (p: DownloadProgress) => void;
  beforeEach(() => {
    vi.useFakeTimers();
    asked = [];
    now = { id: "a", kind: "agent", name: "", source: "", license: "", download_bytes: 20e9, missing_bytes: 0, memory_gb: 20, recommended: true, fits: true, note: "", state: "available", active: false };
    vi.spyOn(bridge, "models").mockImplementation(async () => [now]);
    vi.spyOn(bridge, "hardware").mockImplementation(async () => mac);
    vi.spyOn(bridge, "downloadModel").mockImplementation(async (id, anyway) => { asked.push([id, anyway]); });
    vi.spyOn(bridge, "onDownload").mockImplementation((handler) => { tell = handler; return () => {}; });
  });
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
  const wait = (ms: number): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
  const report = async (state: Model["state"], done_bytes: number, bytes_per_second = 0, trouble: DownloadProgress["trouble"] = null): Promise<void> => {
    now = { ...now, state };
    act(() => tell({ id: "a", state, done_bytes, total_bytes: 20e9, bytes_per_second, trouble }));
    await wait(0);
  };
  const follow = async () => {
    const seen: { current: Settling | null } = { current: null };
    const Probe = (): null => { seen.current = useSettle(); return null; };
    const root = createRoot(document.createElement("div"));
    act(() => root.render(<Probe />));
    await wait(10);
    return { seen, end: () => act(() => root.unmount()) };
  };

  it("fetches nothing before the person says yes", async () => {
    const { seen, end } = await follow();
    await wait(60_000);
    expect(seen.current!.now.state).toBe("new");
    expect(asked).toEqual([]);
    act(() => seen.current!.begin());
    await wait(10);
    expect(asked).toEqual([["a", false]]);
    end();
  });
  it("leaves the trying again to Rust, and says that nothing comes only after a while", async () => {
    const { seen, end } = await follow();
    act(() => seen.current!.begin());
    await wait(10);
    await report("downloading", 5e9, 50e6);
    expect(seen.current!.now).toMatchObject({ state: "coming", cut: false });
    await report("failed", 5e9, 0, "refused");
    expect(seen.current!.now).toMatchObject({ state: "coming", cut: false });
    // Reading what is here starts at nothing, which is not news for the person.
    await report("queued", 0);
    expect(seen.current!.now).toMatchObject({ share: 0.25 });
    await wait(20_000);
    expect(seen.current!.now).toMatchObject({ state: "coming", cut: true });
    await report("downloading", 5.1e9, 50e6);
    expect(seen.current!.now).toMatchObject({ state: "coming", cut: false });
    expect(asked).toEqual([["a", false]]);
    end();
  });
  it("waits for Wi-Fi, unless the person says that it need not", async () => {
    const { seen, end } = await follow();
    act(() => seen.current!.begin());
    await wait(10);
    await report("paused", 0, 0, "costly");
    expect(seen.current!.now).toEqual({ state: "costly", rest: "20 GB" });
    act(() => seen.current!.anyway());
    await wait(10);
    expect(asked).toEqual([["a", false], ["a", true]]);
    end();
  });
  it("sees by itself when there is room", async () => {
    now = { ...now, missing_bytes: 3e9 };
    const { seen, end } = await follow();
    expect(seen.current!.now).toEqual({ state: "full", missing: "3 GB" });
    now = { ...now, missing_bytes: 0 };
    await wait(6000);
    expect(seen.current!.now.state).toBe("new");
    expect(asked).toEqual([]);
    end();
  });
  it("says so when the yes did not arrive", async () => {
    const { seen, end } = await follow();
    vi.spyOn(bridge, "downloadModel").mockRejectedValue("");
    act(() => seen.current!.begin());
    await wait(10);
    expect(seen.current).toMatchObject({ failed: true, now: { state: "new" } });
    end();
  });
});

describe("saying hello", () => {
  it("cups his ear only while the microphone is really open", () => {
    let send!: (event: UiEvent) => void;
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { send = handler; return () => {}; });
    vi.spyOn(bridge, "send").mockImplementation(async () => {});
    const acts: string[] = [], tip = { play: async () => {}, setSignal: () => {}, lookAt: () => {} };
    const climb = { act: ({ phase }: Act) => void acts.push(phase), tip } as unknown as Climb;
    const root = createRoot(document.createElement("div"));
    act(() => root.render(<Hello climb={climb} microphone typesOnly={false} current onNext={() => {}} />));
    const say = (committed: string, listening: boolean, done = false): void => act(() => send({ type: "practice", listening, committed, tentative: "", done }));
    say("", true);
    expect(acts).toEqual([]);
    act(() => send({ type: "microphone", open: true }));
    expect(acts).toEqual(["listening"]);
    act(() => send({ type: "microphone", open: false }));
    expect(acts).toEqual(["listening", "resting"]);
    say("Hello", false, true);
    // Open for something else, such as his name.
    act(() => send({ type: "microphone", open: true }));
    expect(acts).toEqual(["listening", "resting"]);
    act(() => root.unmount());
    vi.restoreAllMocks();
  });
});

describe("saying hello without luck", () => {
  let send!: (event: UiEvent) => void, sent: string[], host: HTMLElement, end: () => void;
  beforeEach(() => {
    sent = [];
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { send = handler; return () => {}; });
    vi.spyOn(bridge, "send").mockImplementation(async ({ type }) => void sent.push(type));
    const climb = { act: () => {}, tip: { play: async () => {}, setSignal: () => {}, lookAt: () => {} } } as unknown as Climb;
    host = document.createElement("div");
    document.body.append(host);
    const root = createRoot(host);
    act(() => root.render(<Hello climb={climb} microphone typesOnly={false} current onNext={() => {}} />));
    end = () => { act(() => root.unmount()); host.remove(); vi.restoreAllMocks(); };
  });
  const press = (words: string): void => act(() => [...host.querySelectorAll("button")].find((b) => b.textContent === words)!.click());
  const hear = (committed: string, listening: boolean, done = false): void => act(() => send({ type: "practice", listening, committed, tentative: "", done }));

  it("says so when nothing was heard, and reads nothing aloud into the open microphone", () => {
    press("Start talking");
    hear("", true);
    act(() => send({ type: "microphone", open: true }));
    expect(host.textContent).toContain("I’m listening");
    expect(host.querySelector("[role=status]")!.textContent).toBe("");
    hear("", false);
    expect(host.querySelector("[role=status]")!.textContent).toContain("I didn’t hear anything");
    end();
  });
  it("counts what was said before Stop was pressed", () => {
    press("Start talking");
    hear("Hello Tip", true);
    press("Stop");
    expect(sent).toEqual(["start_listening", "stop_listening"]);
    hear("Hello Tip", false, true);
    expect(host.textContent).toContain("Hello to you, too.");
    end();
  });
  it("leads to the field when there is nothing to send", () => {
    press("Send");
    expect(document.activeElement).toBe(host.querySelector("input"));
    end();
  });
});

describe("writing hello", () => {
  it("speaks of typing only, and opens nothing even where the microphone is allowed", () => {
    let send!: (event: UiEvent) => void;
    const sent: string[] = [], acts: string[] = [];
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { send = handler; return () => {}; });
    vi.spyOn(bridge, "send").mockImplementation(async ({ type }) => void sent.push(type));
    const climb = { act: ({ phase }: Act) => void acts.push(phase), tip: { play: async () => {}, setSignal: () => {}, lookAt: () => {} } } as unknown as Climb;
    const host = document.body.appendChild(document.createElement("div")), root = createRoot(host);
    act(() => root.render(<Hello climb={climb} microphone typesOnly current onNext={() => {}} />));
    expect(host.textContent).not.toMatch(/listen|\bsay\b|speak|microphone|talk/i);
    const input = host.querySelector("input")!;
    expect(document.activeElement, "at once").toBe(input);
    input.blur();
    const shortcut = (listening: boolean): void => act(() => send({ type: "practice", listening, committed: "", tentative: "", done: false }));
    shortcut(true);
    shortcut(false);
    expect(document.activeElement, "and with the shortcut").toBe(input);
    act(() => {
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), "value")!.set!.call(input, "Hello Tip");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    act(() => host.querySelector("form")!.requestSubmit());
    expect(host.textContent).toContain("Hello to you, too.");
    expect([sent, acts.includes("listening")]).toEqual([[], false]);
    act(() => root.unmount());
    host.remove();
    vi.restoreAllMocks();
  });
});

describe("a change of mind while saying hello", () => {
  it("leaves no half sentence and no complaint behind", () => {
    let send!: (event: UiEvent) => void;
    const acts: string[] = [];
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { send = handler; return () => {}; });
    vi.spyOn(bridge, "send").mockImplementation(async () => {});
    const climb = { act: ({ phase }: Act) => void acts.push(phase), tip: { play: async () => {}, setSignal: () => {}, lookAt: () => {} } } as unknown as Climb;
    const host = document.body.appendChild(document.createElement("div")), root = createRoot(host);
    const draw = (typesOnly: boolean): void => act(() => root.render(<Hello climb={climb} microphone typesOnly={typesOnly} current onNext={() => {}} />));
    const practice = (listening: boolean, committed = ""): UiEvent => ({ type: "practice", listening, committed, tentative: "", done: false });
    draw(false);
    act(() => { send({ type: "microphone", open: true }); send(practice(true, "Hel")); });
    expect(acts.at(-1)).toBe("listening");
    draw(true);
    act(() => { send(practice(false)); send({ type: "microphone", open: false }); });
    expect(host.textContent).not.toMatch(/listen|hear|One moment|microphone/i);
    expect(acts.at(-1)).toBe("resting");
    expect(document.activeElement).toBe(host.querySelector("input"));
    act(() => root.unmount());
    host.remove();
    vi.restoreAllMocks();
  });
});

describe("the last stop", () => {
  const show = (now: Settling["now"], keys: string | null, handsFree = false, before: string | null = null, typesOnly = false) => {
    const host = document.createElement("div"), root = createRoot(host), went: string[] = [];
    act(() => root.render(<Home shortcut="ctrl+shift+space" before={before} handsFree={handsFree} typesOnly={typesOnly} notch settling={{ ...quiet, now, begin: () => went.push("begin") }} keys={keys} current onGo={(stop) => went.push(stop)} onFinish={() => went.push("finish")} />));
    return { host, went, buttons: () => [...host.querySelectorAll<HTMLButtonElement>(".stop-actions button")], end: () => act(() => root.unmount()) };
  };
  const main = (buttons: HTMLButtonElement[]): string[] => buttons.filter((b) => b.classList.contains("is-primary")).map((b) => b.textContent!);

  it("puts what is still missing on the big button, one thing at a time", () => {
    const keys = missing(none);
    for (const [now, left, wanted] of [
      [{ state: "new", room: "22 GB" }, keys, "Settle in"],
      [{ state: "coming", share: 0.1, left: null, cut: false }, keys, "Turn on"],
      [{ state: "here" }, null, "Finish"],
    ] as const) {
      const { buttons, end } = show(now, left);
      expect(main(buttons())).toEqual([wanted]);
      expect(buttons().at(-1)!.textContent).toBe("Finish");
      end();
    }
  });
  it("teaches Esc at the speed that really stops", () => {
    vi.useFakeTimers();
    const { host, end } = show({ state: "here" }, null);
    const escape = (): void => act(() => void dispatchEvent(new KeyboardEvent("keydown", { code: "Escape" })));
    escape();
    expect(host.textContent).toContain("Now twice, quickly.");
    vi.advanceTimersByTime(600);
    escape();
    expect(host.textContent).not.toContain("I stop.");
    vi.advanceTimersByTime(200);
    escape();
    expect(host.textContent).toContain("I stop.");
    end();
    vi.useRealTimers();
  });
  it("says why the shortcut is not the usual one", () => {
    for (const before of ["ctrl+opt+space", null]) {
      const { host, end } = show({ state: "here" }, null, true, before);
      expect(host.textContent!.includes("Something else on this Mac uses Control Option Space")).toBe(before !== null);
      end();
    }
  });
  it("speaks of typing to somebody who types", () => {
    const { host, end } = show({ state: "here" }, null, true, null, true);
    expect(host.textContent).toContain("type “Open Photos”, and press Return");
    expect(host.textContent).not.toMatch(/\bsay\b|listen/i);
    act(() => void dispatchEvent(new KeyboardEvent("keydown", { code: "Space", key: " ", ctrlKey: true, shiftKey: true })));
    expect(host.textContent).toContain("Now you would type.");
    end();
  });
  it("says when to press the shortcut again", () => {
    for (const free of [true, false]) {
      const { host, end } = show({ state: "here" }, null, free);
      expect(host.textContent!.includes("press again")).toBe(!free);
      end();
    }
  });
});

describe("the climb", () => {
  it("keeps Tip inside the window on every way, in every window", () => {
    for (const [w, h] of [[860, 600], [1080, 720], [1720, 1080]] as const) for (const from of PLACES) for (const to of PLACES) {
      if (from === to) continue;
      const travel = new Travel(from);
      travel.aspect = w / h;
      travel.to(to);
      for (let n = 0; travel.step(1 / 60) && n < 900; n++) {
        const { at, grip } = travel.way, p = project(view(travel.camera, travel.aspect), at);
        expect(p.y - 2.15 * p.unit).toBeGreaterThan(0);
        expect(p.y + 0.4 * grip * p.unit).toBeLessThan(1);
        expect(p.x - 0.9 * p.unit).toBeGreaterThan(0);
        expect(p.x + 0.9 * p.unit).toBeLessThan(travel.aspect * 1.005);
      }
      expect([travel.camera, travel.tip]).toEqual([to, to]);
    }
  });
  it("can change its mind anywhere without a jump", () => {
    for (let after = 5; after < 150; after += 12) {
      const travel = new Travel(0);
      travel.to(5);
      for (let n = 0; n < after; n++) travel.step(1 / 60);
      let last = travel.way.at;
      travel.to(2);
      for (let n = 0; travel.step(1 / 60) && n < 900; n++) {
        const { at } = travel.way;
        expect(Math.hypot(at[0] - last[0], at[1] - last[1], at[2] - last[2])).toBeLessThan(2);
        last = at;
      }
      expect(travel.tip).toBe(2);
    }
  });
  it("tells what it is doing, and a late listener where it is", () => {
    const heard: Moment[] = [];
    tell({ type: "stop", stop: "hello" });
    tell({ type: "button" });
    const off = onMoment((m) => heard.push(m));
    tell({ type: "leap" });
    off();
    tell({ type: "over" });
    expect(heard).toEqual([{ type: "stop", stop: "hello" }, { type: "leap" }]);
  });
});

describe("the practice pointer", () => {
  it("starts and ends exactly, and bends upwards on the way", () => {
    const from = { x: 0, y: 0 };
    const to = { x: 200, y: 0 };
    expect(curve(from, to, 0)).toEqual(from);
    expect(curve(from, to, 1).x).toBeCloseTo(200);
    expect(curve(from, to, 1).y).toBeCloseTo(0);
    expect(curve(from, to, 0.5).y).toBeLessThan(-10);
    expect(curve(to, from, 0.5).y).toBeLessThan(-10);
  });
  it("lets go at once: the script ends and the mitt is off", async () => {
    const layer = document.createElement("div");
    const pointer = new Pointer(layer, false);
    const run = pointer.begin();
    pointer.appear({ x: 10, y: 10 });
    const step = pointer.wait(run, 10_000);
    pointer.stop();
    await expect(step).rejects.toBeInstanceOf(Interrupted);
    expect(layer.querySelector(".is-on")).toBeNull();
    await expect(pointer.to(run, layer, "late")).rejects.toBeInstanceOf(Interrupted);
  });
});
