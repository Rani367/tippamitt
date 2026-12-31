import { Companion } from "../companion/companion.ts";
import type { Bridge, Phase } from "../shared/bridge.ts";
import { MockAgent, mockBridge, type TaskScene } from "../shared/bridge-mock.ts";
import { type Gesture, type PlayOptions, type Prop, Tip, type TipPhase } from "../shared/tip/index.ts";
import { openStage } from "../shared/tip/figure.ts";
import { followTongue } from "../shared/tongue.ts";
import { VoiceText } from "../shared/voice-text.ts";
import { Clock } from "./clock.ts";
import "../shared/base.css";
import "../shared/controls/controls.css";
import "./gallery.css";

/*
 * Everything side by side for review. Stills are drawn with a virtual clock, so they look the same in
 * every window. ?only=stage,sizes,poses,strips,companion,controls,colour shows some sections.
 * ?reduce=1 shows the companions as they are with Reduce Motion. ?lang=he and ?lang=long show another language,
 * and ?text=150 larger text.
 */
const query = new URLSearchParams(location.search);
const only = new Set((query.get("only") ?? "").split(",").filter(Boolean));
const reduce = query.has("reduce") ? true : undefined;
const main = document.getElementById("gallery")!;
const clock = new Clock();
let ids = 0;
const waiting: (() => Promise<void>)[] = [];

const PHASES: TipPhase[] = ["resting", "listening", "reading", "thinking", "driving", "ready", "asking", "yielded", "done", "stuck", "asleep"];
const GROUNDS = ["light", "dark", "hollow", "amber"] as const;
type Ground = (typeof GROUNDS)[number];

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", ...children: (Node | string)[]): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.append(...children);
  return node;
}

async function section(id: string, title: string, note: string, build: (into: HTMLElement) => void | Promise<void>): Promise<void> {
  if (only.size && !only.has(id)) return;
  const into = el("section", `part part-${id}`, el("h2", "", title), el("p", "note", note));
  main.append(into);
  await build(into);
}

const ground = (kind: Ground, ...children: (Node | string)[]): HTMLDivElement => el("div", `ground ground-${kind}`, ...children);

/** A picture of Tip that no longer moves and holds no timers. */
async function still(size: number, set: (tip: Tip) => void, after = 1200): Promise<HTMLElement> {
  const host = el("div", "still");
  host.style.width = host.style.height = `${size}px`;
  main.append(host);
  const tip = await live(host, size);
  set(tip);
  clock.advance(after);
  const copy = freeze(host);
  tip.destroy();
  host.remove();
  return copy;
}

/** The model is loaded before the first section, so a new Tip turns live within a few microtasks. */
async function live(host: HTMLElement, size: number, phase?: TipPhase): Promise<Tip> {
  const tip = new Tip(host, { size, phase, reducedMotion: false });
  await new Promise((done) => setTimeout(done, 0));
  return tip;
}

function freeze(host: HTMLElement): HTMLElement {
  const copy = host.cloneNode(true) as HTMLElement;
  const from = host.querySelectorAll("canvas");
  copy.querySelectorAll("canvas").forEach((canvas, i) => {
    if (from[i]!.width && from[i]!.height) canvas.getContext("2d")?.drawImage(from[i]!, 0, 0);
  });
  return copy;
}

/** One after the other, because they share the drawing context and the clock. */
async function each<T>(items: readonly T[], make: (item: T, i: number) => Promise<HTMLElement>): Promise<HTMLElement[]> {
  const made: HTMLElement[] = [];
  for (const [i, item] of items.entries()) made.push(await make(item, i));
  return made;
}

const captioned = (picture: HTMLElement, words: string): HTMLElement => el("figure", "", picture, el("figcaption", "", words));

if (query.has("text")) document.documentElement.style.fontSize = `${query.get("text")}%`;
await Promise.all([openStage(), followTongue()]);

await section("stage", "Tip, live", "Move the pointer: Tip follows it, except while asking or asleep. Every button interrupts whatever is going on.", (into) => {
  const host = el("div", "stage-tip");
  const stage = ground("light", host);
  stage.classList.add("stage-ground");
  into.append(stage);
  const tip = new Tip(host, { size: 320, label: "Tip" });
  addEventListener("pointermove", (e) => tip.lookAt({ x: e.clientX, y: e.clientY }), { passive: true });
  const row = (name: string, items: [string, () => void][]): void => {
    into.append(el("div", "stage-row", el("strong", "", name), ...items.map(([label, run]) => {
      const button = el("button", "btn", label);
      button.type = "button";
      button.addEventListener("click", run);
      return button;
    })));
  };
  row("Phase", PHASES.map((phase) => [phase, () => tip.setPhase(phase)]));
  const at = (dx: number, dy: number): PlayOptions => {
    const box = host.getBoundingClientRect();
    return { to: { x: box.left + 160 + dx, y: box.top + 160 + dy }, scale: 0.5 };
  };
  const gestures: [string, Gesture, () => PlayOptions][] = [
    ["clap", "clap", () => ({})], ["wave", "wave", () => ({})], ["leap right", "leap", () => at(330, 60)], ["leap home", "leap", () => ({ to: null })],
    ["peek", "peek", () => ({})], ["let go", "let_go", () => ({})], ["hold up", "hold_up", () => ({ prop: "microphone" })],
  ];
  row("Gesture", gestures.map(([label, name, options]) => [label, () => void tip.play(name, options())]));
  row("Holds", (["acorn", "card", "microphone", "screen", "key", null] as (Prop | null)[]).map((prop) => [prop ?? "nothing", () => tip.setProp(prop)]));
  const level = el("input");
  Object.assign(level, { type: "range", min: "0", max: "1", step: "0.01", value: "0" });
  level.addEventListener("input", () => tip.setSignal({ level: level.valueAsNumber, speaking: level.valueAsNumber > 0 }));
  into.append(el("label", "stage-row", el("strong", "", "Voice"), level, "while listening"));
});

await section("sizes", "Three sizes", "320, 64 and 24 pixels. Under 48 pixels it is a picture with a bigger head and bigger mitts.", async (into) => {
  for (const kind of GROUNDS) {
    const row = ground(kind, await still(320, () => {}));
    for (const size of [64, 24]) row.append(el("div", "run", ...(await each(PHASES, (phase) => still(size, (tip) => tip.setPhase(phase))))));
    into.append(row);
  }
});

await section("poses", "Every state", "Each has its own pose, so colour is never the only signal.", async (into) => {
  for (const kind of ["light", "dark"] as const) {
    into.append(ground(kind, el("div", "run", ...(await each(PHASES, async (phase) => captioned(await still(150, (tip) => tip.setPhase(phase)), phase))))));
  }
  const holds: Prop[] = ["acorn", "card", "microphone", "screen", "key"];
  into.append(ground("light",
    el("div", "run",
      ...(await each(holds, async (prop) => captioned(await still(150, (tip) => tip.setProp(prop)), `holds ${prop}`))),
      ...(await each(holds, async (prop, i) => captioned(await still(150, (tip) => void tip.play("hold_up", { prop, side: i % 2 ? "left" : "right" })), `holds up ${prop}`))))));
});

await section("strips", "Movement", "Frames at a fixed interval, left to right. Springs carry every state into the next.", async (into) => {
  const strips: [string, number, TipPhase, (tip: Tip, host: HTMLElement) => void][] = [
    ["resting to listening", 40, "resting", (tip) => tip.setPhase("listening")],
    ["asleep to listening", 50, "asleep", (tip) => tip.setPhase("listening")],
    ["thinking to asking", 40, "thinking", (tip) => tip.setPhase("asking")],
    ["driving to yielded, in 120 ms", 20, "driving", (tip) => tip.setPhase("yielded")],
    ["done, one clap", 60, "driving", (tip) => tip.setPhase("done")],
    ["stuck", 60, "driving", (tip) => tip.setPhase("stuck")],
    ["wave", 75, "resting", (tip) => void tip.play("wave")],
    ["peek", 160, "resting", (tip) => void tip.play("peek")],
    ["leap", 75, "resting", (tip, host) => {
      const box = host.getBoundingClientRect();
      void tip.play("leap", { to: { x: box.left + 100, y: box.top + 30 }, scale: 0.6 });
    }],
  ];
  for (const [name, every, from, act] of strips) {
    const host = el("div", "still");
    host.style.width = host.style.height = "96px";
    main.append(host);
    const tip = await live(host, 96, from);
    clock.advance(200);
    act(tip, host);
    const row = el("div", "strip");
    for (let i = 0; i < 12; i++) {
      row.append(freeze(host));
      clock.advance(every);
    }
    tip.destroy();
    host.remove();
    into.append(captioned(ground("light", row), `${name}, every ${every} ms`));
  }
});

const write = (words: string) => (companion: Companion): void => {
  const input = companion.element.querySelector("textarea")!;
  input.value = words;
  input.dispatchEvent(new Event("input", { bubbles: true }));
};

/** The microphone is off. */
const WRITERS: Shown[] = [
  ["Microphone off", "listening", "move"],
  ["Microphone off, with words", "listening", "move", write("Tell Sam that Friday works")],
  ["Microphone off, several lines", "listening", "move", write("Write to Priya:\n\nThe March invoice is in the budget sheet now, next to Travel. Could you check that this is the amount you expected?\nThanks")],
  ["Microphone off, while Tip waits", "listening", "wait"],
  ["Microphone off, a question", "asking", "question", write("Thursday")],
  ["Microphone off, he is paused", "yielded", "held"],
  ["Microphone off, the next request below a result", "done", "move", write("And tell Sam about it")],
];

/** The last one: the pointer rests on it. */
type Shown = [string, Phase | "heads_up", TaskScene, ((companion: Companion, agent: MockAgent) => void)?, boolean?];
/** The microphone is open, or stays closed for a film. */
const hears = (open: boolean) => (_: Companion, agent: MockAgent): void => agent.events.emit(open ? { type: "microphone", open } : { type: "playing", on: true });
const COMPANIONS: Shown[] = [
  ["Listening", "listening", "move"],
  ["Listening, a long request", "listening", "long"],
  ["Typing instead", "listening", "reply", write("Tell Sam that Friday works")],
  ["Thinking", "thinking", "move"],
  ["Driving", "driving", "move"],
  ["Driving, while he listens", "driving", "move", hears(true)],
  ["Driving, while a film plays", "driving", "move", hears(false)],
  ["Thinking, while a film plays", "thinking", "move", hears(false)],
  ["Driving, pointed at", "driving", "move", undefined, true],
  ["A heads-up", "heads_up", "reply"],
  ["A longer one", "heads_up", "long"],
  ["Asking, with “Before anything final”", "asking", "reply"],
  ["Asking, from the screen", "asking", "screen"],
  ["Asking, a long message", "asking", "long"],
  ["A password, so it is their turn", "yielded", "password"],
  ["A question", "asking", "question"],
  ["Paused", "yielded", "held"],
  ["Done and checked", "done", "move"],
  ["Done, while a film plays", "done", "move", hears(false)],
  ["A question, while a film plays", "asking", "question", hears(false)],
  ["Done, not checked", "done", "reply"],
  ["A long answer", "done", "answer"],
  ["Stuck, with a fix", "stuck", "stuck"],
  ["A lesson", "yielded", "lesson"],
  ["Tip watches", "yielded", "learn"],
  ["Tip waits for something", "done", "wait"],
  ["Listening while Tip waits", "listening", "wait"],
  ["Something to remember", "done", "offer"],
  ["A drawing on the screen", "done", "point"],
];

await section("companion", "The companion", "Every state on a light and a dark desktop, with a notch and once without.", (into) => {
  const make = (kind: "light" | "dark", name: string, phase: Phase | "heads_up", scene: TaskScene, notch = true, after?: (companion: Companion, agent: MockAgent) => void, off = false, isPointedAt = false): void => {
    const agent = new MockAgent(scene, 1, undefined, () => off);
    if (phase === "heads_up") agent.holdHeadsUp(scene);
    else agent.hold(phase, scene);
    let point: (isOver: boolean) => void = () => {};
    const desk = el("div", `desk desk-${kind}`, el("div", "desk-bar"));
    if (notch) desk.append(el("div", "desk-notch"));
    into.querySelector(`.desks-${kind}`)!.append(captioned(desk, name));
    const bridge: Bridge = { ...mockBridge, onEvent: (handler) => agent.events.on(handler), onSignal: (handler) => agent.signal.on(handler), onSettings: (handler) => mockBridge.onSettings((now) => handler({ ...now, microphone_off: off })), onHover: (handler) => { point = handler; return () => {}; }, send: async (command) => agent.handle(command) };
    const companion = new Companion(desk, bridge, { notch: notch ? { width: 185, height: 32 } : null, passive: true, reducedMotion: reduce });
    // It rests there for as long as it takes to grow.
    if (isPointedAt) setTimeout(() => point(true), 1000);
    pending.push(() => {
      after?.(companion, agent);
      clock.advance(1500);
      for (const animation of desk.getAnimations({ subtree: true })) {
        // A line that runs down is shown on its way.
        if ((animation.effect as KeyframeEffect).target?.parentElement?.className === "rundown") {
          animation.pause();
          animation.currentTime = 800;
        } else animation.finish();
      }
      const [above, field] = [".view", ".bar"].map((part) => companion.element.querySelector<HTMLElement>(part)!.offsetHeight);
      desk.style.height = `${Math.max(230, above! + field! + 90)}px`;
    });
  };
  const pending: (() => void)[] = [];
  into.append(el("div", "desks desks-light"), el("div", "desks desks-dark"));
  for (const kind of ["light", "dark"] as const) {
    for (const [name, phase, scene, after, isPointedAt] of COMPANIONS) make(kind, name, phase, scene, true, after, false, isPointedAt);
    for (const [name, phase, scene, after] of WRITERS) make(kind, name, phase, scene, true, after, true);
    make(kind, "No notch, driving", "driving", "move", false);
    make(kind, "No notch, stuck", "stuck", "stuck", false);
  }
  // Events arrive after this script, as they would from another process.
  waiting.push(async () => {
    await new Promise((resolve) => setTimeout(resolve, 2400));
    for (const run of pending) run();
    for (const run of pending) run();
  });
});

await section("controls", "Controls", "Plain HTML with shared classes. The React versions wrap the same markup.", (into) => {
  for (const kind of ["light", "dark"] as const) {
    const box = ground(kind);
    const n = `${kind}${++ids}`;
    box.insertAdjacentHTML("beforeend", `
      <div class="controls">
        <div class="controls-row"><button class="btn is-primary is-large">Climb up</button><button class="btn is-primary">Allow for this task</button><button class="btn">Stop</button><button class="btn is-plain">Skip for now</button><button class="btn" disabled>Not now</button></div>
        <div class="switch"><span class="switch-words"><label class="field-label" for="${n}a">Speak replies</label><span class="field-hint">Uses the voice that is already on this Mac.</span></span><input id="${n}a" type="checkbox" role="switch" checked></div>
        <div class="switch"><span class="switch-words"><label class="field-label" for="${n}b">Open at login</label></span><input id="${n}b" type="checkbox" role="switch"></div>
        <div class="controls-row">
          <fieldset class="segmented"><legend>Pace</legend><span class="segmented-row"><label><input type="radio" name="${n}">Deliberate</label><label><input type="radio" name="${n}" checked>Balanced</label><label><input type="radio" name="${n}">Fast</label></span></fieldset>
          <div class="field"><label class="field-label" for="${n}s">Calendar</label><span class="select-box"><select class="select" id="${n}s"><option>Ask first</option><option>Always allow</option><option>Never</option></select></span></div>
        </div>
        <div class="field"><label class="field-label" for="${n}t">Say or type a task</label><input class="input" id="${n}t" placeholder="Move the design review to Friday"></div>
        <div class="field"><label class="field-label" for="${n}e">Shortcut</label><input class="input" id="${n}e" value="Command+Space" aria-invalid="true"><span class="field-error">Spotlight uses this one. Pick another.</span></div>
        <h1>Headline 28</h1><p class="size-title">Title 40</p><p class="size-hero">Hero 56</p>
        <p class="heard-line"></p>
      </div>`);
    into.append(box);
    const live = new VoiceText(box.querySelector<HTMLElement>(".heard-line")!, { reducedMotion: false });
    let said = "";
    for (const [word, level] of [["please", 0.05], ["move", 0.3], ["it", 0.5], ["to", 0.7], ["FRIDAY", 1]] as const) {
      live.setText(said, word);
      live.setSignal({ level, speaking: true });
      clock.advance(300);
      said += ` ${word}`;
    }
  }
});

await section("colour", "Colour", "Six colours with one job each, and the steps that keep text at 4.5 to 1.", (into) => {
  const swatches: [string, string, string][] = [
    ["Dusk", "var(--dusk)", "var(--fog)"], ["Fog", "var(--fog)", "var(--dusk)"], ["Fur", "var(--fur)", "#fff"],
    ["Tangerine", "var(--tangerine)", "var(--dusk)"], ["Amber", "var(--amber)", "var(--dusk)"], ["Fern", "var(--text-fern)", "var(--ground)"],
  ];
  for (const kind of ["light", "dark"] as const) {
    const box = ground(kind, el("div", "swatches", ...swatches.map(([name, fill, text]) => {
      const swatch = el("span", "swatch", name);
      swatch.style.background = fill;
      swatch.style.color = text;
      return swatch;
    })));
    box.append(el("p", "", "Text on this ground."), el("p", "quiet-text", "Quiet text on this ground."), el("p", "fern-text", "Checked, and it stays on this Mac."));
    into.append(box);
  }
});

await document.fonts.ready;
for (const wait of waiting) await wait();
clock.release();
document.documentElement.dataset.ready = "true";
