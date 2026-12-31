import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bridge, type DownloadProgress, type FlightNews, type Hardware, type Model, type PermissionKind, type Permissions, type UiEvent } from "../shared/index.ts";
import { type Act, clampStop, Climb } from "./climb.ts";
import Onboarding from "./index.tsx";
import { type Moment, onMoment, tell } from "./moments.ts";
import { LATE_MS, nextOf, viewOf } from "./permission.ts";
import { curve, Interrupted, Pointer } from "./pointer.ts";
import { Practice } from "./practice.tsx";
import { ACORNS, acornsOf, type Facts, type Known, settle, type Settle, type Settling, useSettle } from "./settle.ts";
import { Hello, Home, missing, PermissionStop, SettlingIn } from "./stops.tsx";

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
      vi.spyOn(bridge, "showMainWindow");
    });
    afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
    const show = (first: Permissions, off = false) => {
      const next = vi.fn();
      let isOff = off, last = first;
      const host = document.createElement("div");
      const root = createRoot(host);
      const draw = (permissions: Permissions, current = true): void => {
        last = permissions;
        act(() => root.render(<PermissionStop climb={null} permissions={permissions} isOff={isOff} onType={type} current={current} onNext={next} />));
      };
      const type = async (): Promise<void> => {
        isOff = true;
        draw(last);
      };
      draw(first);
      const press = (words: string): void => act(() => [...host.querySelectorAll("button")].find((b) => b.textContent === words)!.click());
      const wait = (ms: number): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
      return { host, next, draw, press, wait, end: () => act(() => root.unmount()) };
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
      const { host, next, draw, press, wait, end } = show(none);
      press("Let’s do it");
      await wait(1000);
      draw({ ...none, microphone: "denied" });
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen"]);
      vi.mocked(bridge.showMainWindow).mockClear();
      draw({ ...all, microphone: "denied" });
      await wait(100);
      expect(host.querySelector("h1")!.textContent).toBe("Thank you");
      expect(host.textContent).toContain("No microphone? That’s fine.");
      expect(bridge.showMainWindow).toHaveBeenCalledTimes(1);
      await wait(5000);
      expect(next).toHaveBeenCalledTimes(1);
      end();
    });
    it("speaks of the small window of macOS until it is taking long", async () => {
      const { host, draw, press, wait, end } = show({ ...none, microphone: "granted" });
      press("Carry on");
      await wait(100);
      // From the question on macOS counts as asked, and that looks like a no.
      draw({ ...none, microphone: "granted", screen: "denied" });
      await wait(1000);
      expect(host.textContent).toContain("Your Mac is asking you now, in a small window.");
      expect(host.textContent).not.toContain("Open me again");
      await wait(LATE_MS);
      expect(host.textContent).toContain("Open me again");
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
      const { host, next, press, wait, end } = show({ ...all, microphone: "denied" });
      press("Let’s do it");
      await wait(1000);
      expect(opened).toEqual(["microphone"]);
      expect(host.textContent).toContain("When it’s on, we go on.");
      await wait(5000);
      expect(host.textContent).not.toContain("No microphone?");
      expect(next).not.toHaveBeenCalled();
      end();
    });
    it("takes the way through System Settings where macOS would not ask again", async () => {
      const { host, press, wait, end } = show({ ...all, screen: "denied" });
      press("Carry on");
      await wait(1000);
      expect(asked).toEqual([]);
      expect(opened).toEqual(["screen"]);
      expect(host.textContent).toContain("Open me again");
      end();
    });
    it("stays when everything was on before", async () => {
      const { next, wait, end } = show(all);
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      end();
    });
    it("has a plain way past the microphone, and then never asks about it", async () => {
      const { host, draw, press, wait, next, end } = show(none);
      expect(host.querySelector("input")).toBeNull();
      expect(host.textContent).toContain("so I can hear you");
      press("I’d rather type");
      expect(host.textContent).toContain("My microphone stays off until you press its button.");
      expect(host.textContent).toContain("about two things");
      expect(host.textContent).not.toMatch(/so I can hear you|I’d rather type/);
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
    it("goes past it also while macOS is asking", async () => {
      const { press, wait, end } = show(none);
      press("Let’s do it");
      await wait(1000);
      press("I’d rather type");
      await wait(1000);
      expect(asked).toEqual(["microphone", "screen"]);
      end();
    });
    it("never leaves by itself because one thing less is asked for", async () => {
      const { host, press, wait, next, end } = show({ ...all, microphone: "denied" });
      press("I’d rather type");
      expect(host.querySelector("h1")!.textContent).toBe("Thank you");
      await wait(5000);
      expect(next).not.toHaveBeenCalled();
      end();
    });
    it("offers no way past a microphone that is there already", () => {
      const { host, end } = show({ ...none, microphone: "granted" });
      expect(host.textContent).not.toContain("I’d rather type");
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
    expect(missing(none)).toBe("I still need your yes for the screen and your apps.");
    // Whoever keeps it from him types.
    expect(missing({ ...all, microphone: "denied" })).toBeNull();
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
    expect(settle(facts("downloading", { known: some(10e9, 35e6) }))).toEqual({ state: "coming", share: 0.5, left: "about 5 minutes left", cut: false, later: false });
    for (const trouble of ["broken", "refused"] as const) expect(settle(facts("failed", { known: some(10e9, 0, trouble) }))).toMatchObject({ state: "coming", cut: false });
    expect(settle(facts("failed", { known: some(10e9, 0, "offline") }))).toMatchObject({ state: "coming", cut: true });
    expect(settle(facts("failed", { known: some(10e9), cut: true }))).toMatchObject({ state: "coming", cut: true });
  });
  it("does not blame the internet when something else is in the way", () => {
    const now = settle(facts("failed", { known: some(10e9, 0, "refused"), cut: true }));
    expect(now).toMatchObject({ state: "coming", cut: false, later: true });
    const host = document.createElement("div"), root = createRoot(host);
    act(() => root.render(<SettlingIn settling={{ ...quiet, now }} onNext={() => {}} />));
    expect(host.textContent).toContain("That did not work just now. I’ll try again later.");
    expect(host.textContent).not.toContain("internet");
    act(() => root.unmount());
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
    // What is here already is read again first, which takes a while.
    await report("queued", 0);
    expect(seen.current!.now.state).toBe("coming");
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
    act(() => root.render(<Hello climb={climb} microphone current onNext={() => {}} />));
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
    act(() => root.render(<Hello climb={climb} microphone current onNext={() => {}} />));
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
  let send!: (event: UiEvent) => void, sent: object[], acts: string[], host: HTMLElement, root: ReturnType<typeof createRoot>;
  const draw = (microphone: boolean): void => {
    const climb = { act: ({ phase }: Act) => void acts.push(phase), tip: { play: async () => {}, setSignal: () => {}, lookAt: () => {} } } as unknown as Climb;
    act(() => root.render(<Hello climb={climb} microphone={microphone} current onNext={() => {}} />));
  };
  const write = (text: string): void => act(() => {
    const input = host.querySelector("input")!;
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), "value")!.set!.call(input, text);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const practice = (listening: boolean, committed = ""): void => act(() => send({ type: "practice", listening, committed, tentative: "", done: false }));
  beforeEach(() => {
    sent = [];
    acts = [];
    vi.spyOn(bridge, "onEvent").mockImplementation((handler) => { send = handler; return () => {}; });
    vi.spyOn(bridge, "send").mockImplementation(async (command) => void sent.push(command));
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);
  });
  afterEach(() => { act(() => root.unmount()); host.remove(); vi.restoreAllMocks(); });

  it("works without a microphone, at once and with the shortcut", () => {
    draw(false);
    const input = host.querySelector("input")!;
    expect(document.activeElement, "at once").toBe(input);
    input.blur();
    practice(true);
    practice(false);
    expect(document.activeElement, "and with the shortcut").toBe(input);
    write("Hello Tip");
    act(() => host.querySelector("form")!.requestSubmit());
    expect(host.textContent).toContain("Hello to you, too.");
    expect([sent, acts.includes("listening")]).toEqual([[], false]);
  });

  it("has the button that turns the microphone on, and nothing calls a missing one a problem", () => {
    draw(false);
    expect(host.querySelector("[role=status]")!.textContent).toBe("");
    const button = host.querySelector<HTMLButtonElement>(".mic")!;
    expect([button.getAttribute("aria-label"), button.title]).toEqual(["Microphone, off", "Turn it on, and talk to me"]);
    act(() => button.click());
    expect(sent).toEqual([{ type: "microphone", on: true }]);
    draw(true);
    act(() => send({ type: "microphone", open: true }));
    practice(true);
    expect(acts.at(-1)).toBe("listening");
    expect(host.querySelector(".mic")).toBeNull();
  });

  it("closes the microphone with the first letter, and half a sentence leads to nothing", () => {
    draw(true);
    act(() => send({ type: "microphone", open: true }));
    practice(true, "Hel");
    write("H");
    expect(sent).toEqual([{ type: "stop" }]);
    expect(host.querySelector("input")!.value).toBe("H");
    practice(false);
    act(() => send({ type: "microphone", open: false }));
    expect(host.querySelector("[role=status]")!.textContent).toBe("");
    expect(acts.at(-1)).toBe("resting");
  });
});

describe("the last stop", () => {
  const show = (now: Settling["now"], keys: string | null, handsFree = false, before: string | null = null, isOff = false) => {
    const host = document.createElement("div"), root = createRoot(host), went: string[] = [];
    act(() => root.render(<Home shortcut="ctrl+shift+space" before={before} handsFree={handsFree} isOff={isOff} notch settling={{ ...quiet, now, begin: () => went.push("begin") }} keys={keys} current onGo={(stop) => went.push(stop)} onFinish={() => went.push("finish")} />));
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
  it("speaks of typing while the microphone is off", () => {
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

describe("stopping him in the practice window", () => {
  let host: HTMLDivElement, root: Root;
  const poses: (string | undefined)[] = [];
  const climb = { still: true, at: { x: 0, y: 0 }, act: ({ phase }: { phase?: string }) => void poses.push(phase), perch: () => {}, show: () => {} } as unknown as Climb;
  const pass = async (ms: number): Promise<void> => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
  const press = async (name: string): Promise<void> => act(async () => [...host.querySelectorAll<HTMLElement>("button")].find((b) => b.textContent === name)!.click());
  const key = async (code: string): Promise<void> => act(async () => void dispatchEvent(new KeyboardEvent("keydown", { code, key: code })));
  const packed = (): number => host.querySelectorAll(".play-pack li[data-done]").length;

  beforeEach(async () => {
    vi.useFakeTimers();
    host = document.body.appendChild(document.createElement("div"));
    const over = { current: document.body.appendChild(document.createElement("div")) };
    root = createRoot(host);
    act(() => root.render(<Practice climb={climb} over={over} current onNext={() => {}} />));
    await press("Show me");
    await pass(9_000);
    expect(host.textContent).toContain("press Esc twice, or press Stop");
    await press("Pack the basket");
    await pass(1_200);
  });
  afterEach(() => { act(() => root.unmount()); document.body.replaceChildren(); vi.useRealTimers(); });

  it("goes on while the mouse moves and keys are pressed, as he does on the desktop", async () => {
    const before = packed();
    for (const x of [10, 200, 500]) await act(async () => void dispatchEvent(new MouseEvent("pointermove", { clientX: x, clientY: x })));
    await key("KeyA");
    await key("Escape");
    expect(host.textContent).toContain("Now twice, quickly.");
    await pass(1_000);
    expect(packed()).toBeGreaterThan(before);
  });

  it("answers a single Esc during the heads-up as well, and sends nothing after the second", async () => {
    await press("Stop");
    await press("Start again");
    while (!host.textContent!.includes("I show it to you for two seconds")) await pass(100);
    await key("Escape");
    expect(host.textContent).toContain("Now twice, quickly.");
    await key("Escape");
    await pass(5_000);
    expect(host.textContent).toContain("You stopped me, so nothing was sent.");
  });

  it("stops at once with Esc twice, or with Stop", async () => {
    await key("Escape");
    await pass(200);
    await key("Escape");
    const then = packed();
    await pass(5_000);
    expect([packed(), poses.at(-1)]).toEqual([then, "yielded"]);
    expect(host.textContent).toContain("I stopped at once");
    await press("Start again");
    await pass(9_000);
    await press("Pack the basket");
    expect(document.activeElement?.textContent).toBe("Stop");
    await press("Stop");
    await pass(5_000);
    expect(packed()).toBe(0);
  });
});

describe("leaving the practice window in the middle of it", () => {
  let host: HTMLDivElement, over: { current: HTMLDivElement }, root: Root;
  const did: string[] = [];
  const climb = { still: false, at: { x: 0, y: 0 }, act: ({ phase }: Act) => void did.push(phase), perch: (spot: object | null) => void did.push(spot ? "out" : "in"), show: (is: boolean) => void did.push(is ? "seen" : "hidden") } as unknown as Climb;
  const draw = (current = true): void => act(() => root.render(<Practice climb={climb} over={over} current={current} onNext={() => {}} />));
  const pass = (ms: number): Promise<void> => act(async () => void await vi.advanceTimersByTimeAsync(ms));
  const press = (name: string): void => act(() => [...host.querySelectorAll("button")].find((b) => b.textContent === name)!.click());
  const escape = (): KeyboardEvent => {
    const e = new KeyboardEvent("keydown", { code: "Escape", cancelable: true });
    act(() => void dispatchEvent(e));
    return e;
  };
  /** Until he carries the picnic. */
  const carried = async (): Promise<void> => {
    for (let i = 0; i < 200 && !host.querySelector<HTMLElement>(".play-event")!.style.transform; i++) await pass(20);
    expect(host.querySelector<HTMLElement>(".play-event")!.style.transform).not.toBe("");
  };
  beforeEach(() => {
    vi.useFakeTimers();
    did.length = 0;
    host = document.body.appendChild(document.createElement("div"));
    over = { current: document.body.appendChild(document.createElement("div")) };
    root = createRoot(host);
    draw();
    press("Show me");
  });
  afterEach(() => { act(() => root.unmount()); document.body.replaceChildren(); vi.useRealTimers(); });

  it("takes him along, and nothing goes on behind the next stop", async () => {
    for (let i = 0; i < 100 && !over.current.querySelector(".practice-notice"); i++) await pass(100);
    expect(over.current.querySelector(".practice-notice")).not.toBeNull();
    draw(false);
    const then = did.length;
    expect(did.slice(-3).sort()).toEqual(["in", "resting", "seen"]);
    await pass(5_000);
    expect(did).toHaveLength(then);
    expect(over.current.querySelector(".practice-notice, .is-on")).toBeNull();
    expect(escape().defaultPrevented).toBe(false);
    draw();
    expect([...host.querySelectorAll("button")].map((b) => b.textContent)).toEqual(["Show me"]);
  });
  it("puts the picnic back where it was", async () => {
    await carried();
    draw(false);
    await pass(1_000);
    expect(host.querySelector<HTMLElement>(".play-event")!.style.transform).toBe("");
  });
  it("stops him with Esc twice during the first job as well, and stays in full screen", async () => {
    await carried();
    expect(document.activeElement?.textContent).toBe("Stop");
    expect(escape().defaultPrevented).toBe(true);
    expect(host.textContent).toContain("Now twice, quickly.");
    escape();
    await pass(9_000);
    expect(host.textContent).toContain("I stopped at once");
    expect(host.textContent).not.toContain("Sent.");
    expect(host.querySelector<HTMLElement>(".play-event")!.style.transform).toBe("");
    expect(escape().defaultPrevented).toBe(false);
  });
});

describe("the end of the tour", () => {
  let root: Root, host: HTMLElement;
  const log: string[] = [];
  const note = (what: string) => async (): Promise<void> => void log.push(what);
  const listeners = new Set<(news: FlightNews) => void>();
  /** As on the owner's Mac. */
  const readyAfter = 500;
  /** `hurry`: how long after the window has opened somebody presses, in milliseconds. */
  const open = async (step = 5, hurry = 2_000): Promise<void> => {
    void bridge.saveSettings({ onboarding_step: step });
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);
    await act(async () => root.render(<Onboarding onLeave={() => log.push("app loads")} onHome={() => log.push("app is ready")} onDone={() => log.push("app opens")} />));
    // The tree comes first, and whatever waits for it begins after that.
    await act(async () => void await vi.advanceTimersByTimeAsync(20));
    await act(async () => void await vi.advanceTimersByTimeAsync(hurry));
  };
  const press = (words: string): Promise<void> => act(async () => { [...host.querySelectorAll("button")].find((b) => b.textContent === words)!.click(); await vi.advanceTimersByTimeAsync(5); });
  beforeEach(() => {
    vi.useFakeTimers();
    log.length = 0;
    listeners.clear();
    vi.spyOn(bridge, "onFlight").mockImplementation((handler) => { listeners.add(handler); return () => void listeners.delete(handler); });
    vi.spyOn(bridge, "prepareFlight").mockImplementation(async () => { log.push("layer made"); setTimeout(() => { for (const listener of listeners) listener({ type: "ready" }); }, readyAfter); });
    for (const [name, what] of [["endFlight", "layer gone"], ["welcome", "waves"], ["finishOnboarding", "saved"]] as const) vi.spyOn(bridge, name).mockImplementation(note(what));
  });
  afterEach(() => { act(() => root.unmount()); host.remove(); vi.useRealTimers(); vi.restoreAllMocks(); });

  it("is saved first, then he leaves and waves from the notch, and only then the app opens", async () => {
    vi.spyOn(Climb.prototype, "leave").mockImplementation(async () => { log.push("leaves"); return 400; });
    await open();
    expect(log).toEqual(["layer made"]);
    await press("Finish");
    expect(log).toEqual(["layer made", "saved", "app loads", "leaves", "app is ready"]);
    await act(async () => void await vi.advanceTimersByTimeAsync(390));
    expect(log).not.toContain("waves");
    await act(async () => void await vi.advanceTimersByTimeAsync(20));
    expect(log.at(-1)).toBe("waves");
    await act(async () => void await vi.advanceTimersByTimeAsync(1_000));
    expect(log).not.toContain("app opens");
    await act(async () => void await vi.advanceTimersByTimeAsync(1_000));
    expect(log.at(-1)).toBe("app opens");
  });
  it("opens the app at once for whoever clicks into the window when he is home", async () => {
    vi.spyOn(Climb.prototype, "leave").mockResolvedValue(150);
    await open();
    await press("Finish");
    expect(log).not.toContain("app opens");
    await act(async () => { dispatchEvent(new MouseEvent("pointerdown", { bubbles: true })); await vi.advanceTimersByTimeAsync(5); });
    expect(log.at(-1)).toBe("app opens");
    await act(async () => void await vi.advanceTimersByTimeAsync(200));
    expect(log.slice(-2)).toEqual(["app opens", "waves"]);
  });
  it("does not begin when it cannot be saved, and begins with the next press", async () => {
    const leave = vi.spyOn(Climb.prototype, "leave").mockResolvedValue(0);
    vi.mocked(bridge.finishOnboarding).mockRejectedValueOnce("full");
    await open();
    await press("Finish");
    expect(host.textContent).toContain("That did not work. Try again.");
    expect(leave).not.toHaveBeenCalled();
    await press("Finish");
    expect(leave).toHaveBeenCalledTimes(1);
  });
  it("leaves once however often somebody presses, and Escape cuts it short", async () => {
    const leave = vi.spyOn(Climb.prototype, "leave").mockImplementation((skip) => new Promise((done) => skip.addEventListener("abort", () => done(0))));
    await open();
    await press("Finish");
    await press("Finish");
    expect(leave).toHaveBeenCalledTimes(1);
    expect(log).not.toContain("app opens");
    await act(async () => { dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); await vi.advanceTimersByTimeAsync(5); });
    expect(log.slice(-3)).toEqual(["app is ready", "app opens", "waves"]);
  });
  it("takes the layer away with the tour, and only then", async () => {
    await open();
    expect(log).toEqual(["layer made"]);
    await press("Back");
    await act(async () => void await vi.advanceTimersByTimeAsync(4_000));
    expect(log).toEqual(["layer made"]);
    act(() => root.unmount());
    expect(log).toEqual(["layer made", "layer gone"]);
    expect(listeners.size).toBe(0);
    root = createRoot(host);
  });
  // The owner clicked a quarter of a second after the last stop. There was no layer yet, and he vanished at the edge of the window.
  it("waits for his layer when somebody is quicker than it", async () => {
    const leave = vi.spyOn(Climb.prototype, "leave").mockResolvedValue(150);
    await open(5, 20);
    expect(log).toEqual([]);
    await press("Finish");
    expect(log).toContain("layer made");
    await act(async () => void await vi.advanceTimersByTimeAsync(readyAfter - 50));
    expect(leave).not.toHaveBeenCalled();
    await act(async () => void await vi.advanceTimersByTimeAsync(60));
    expect(leave).toHaveBeenCalledTimes(1);
  });
  it("does not wait for ever, nor for a layer that cannot be had", async () => {
    const leave = vi.spyOn(Climb.prototype, "leave").mockResolvedValue(150);
    vi.mocked(bridge.prepareFlight).mockResolvedValue();
    await open(5, 20);
    await press("Finish");
    await act(async () => void await vi.advanceTimersByTimeAsync(1_900));
    expect(leave).not.toHaveBeenCalled();
    await act(async () => void await vi.advanceTimersByTimeAsync(150));
    expect(leave).toHaveBeenCalledTimes(1);
    act(() => root.unmount());
    root = createRoot(host);
    vi.mocked(bridge.prepareFlight).mockRejectedValue("no");
    await open(5, 20);
    await press("Finish");
    expect(leave).toHaveBeenCalledTimes(2);
  });
  it("has another layer if the first one has gone during the tour", async () => {
    await open();
    for (const listener of [...listeners]) listener({ type: "over" });
    vi.spyOn(Climb.prototype, "leave").mockResolvedValue(150);
    await press("Finish");
    expect(log.filter((what) => what === "layer made")).toHaveLength(2);
  });
  it("keeps nothing from the menu that somebody presses once he is home", async () => {
    vi.spyOn(Climb.prototype, "leave").mockResolvedValue(150);
    await open();
    await press("Finish");
    const close = new KeyboardEvent("keydown", { key: "w", metaKey: true, cancelable: true });
    await act(async () => { dispatchEvent(close); await vi.advanceTimersByTimeAsync(5); });
    expect(close.defaultPrevented).toBe(false);
    expect(log).toContain("app opens");
  });
  it("has his layer from the first stop on, and none with Reduce Motion", async () => {
    await open(0);
    expect(log).toContain("layer made");
    act(() => root.unmount());
    log.length = 0;
    root = createRoot(host);
    const real = window.matchMedia.bind(window);
    vi.spyOn(window, "matchMedia").mockImplementation((query) => (query.includes("reduced-motion") ? Object.assign(new EventTarget(), { matches: true, media: query }) as unknown as MediaQueryList : real(query)));
    await open();
    expect(log).not.toContain("layer made");
    await press("Finish");
    await act(async () => void await vi.advanceTimersByTimeAsync(400));
    expect(log.slice(-3)).toEqual(["app loads", "app is ready", "waves"]);
    await act(async () => void await vi.advanceTimersByTimeAsync(2_000));
    expect(log.at(-1)).toBe("app opens");
  });
});
