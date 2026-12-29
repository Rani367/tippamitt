import type { AppEntry, Approval, Bridge, DownloadProgress, EngineStatus, Hardware, HistoryItem, Model, Notch, Page, Permissions, PermissionState, Phase, Settings, Signal, UiEvent } from "./bridge.ts";

/**
 * A stand-in for Rust in a plain browser. Everything is scripted, nothing leaves the page.
 *
 *   ?scene=<task>   plays a task from speech to result and reacts to what you press
 *                   move (default), reply, screen, question, takeover, stuck, password, refuse, long
 *   ?scene=<setup>  puts the Mac in a state for onboarding and settings
 *                   fresh, downloading, paused, failed, denied, some_apps, whole_mac, old_macos,
 *                   unsupported, low_disk, empty
 *                   broken: nothing can be read or saved. half_broken: only the settings can
 *                   slow: every answer takes three seconds
 *   ?phase=<phase>  holds one phase still, with the words of the scene
 *   ?notch=none     a display without a notch
 *   ?speed=2        twice as fast
 *   ?onboarded=0|1  overrides the setting
 *
 * Scenes combine with a comma: ?scene=reply,denied
 */

export type TaskScene = "move" | "reply" | "screen" | "question" | "takeover" | "stuck" | "password" | "refuse" | "long";

interface Task {
  said: string;
  steps: string[];
  approval?: Approval;
  /** The step the approval or question comes before. */
  pauseAt?: number;
  question?: string;
  summary: string;
  declined?: string;
  verified: boolean;
  seconds: number;
  /** The app that macOS holds back at the last step. */
  blocked?: { bundle_id: string; name: string };
  /** What the person has to do themselves at `pauseAt`. */
  handOff?: string;
}

const reply: Approval = {
  id: "send-1",
  risk: "external",
  app: "Mail",
  verb: "Send",
  target: "Reply to Sam Rivera",
  details: [
    ["To", "sam@acme.test"],
    ["Subject", "Re: Design review"],
    ["Text", "Hi Sam, Friday at 3 works for me. See you then."],
  ],
  reason: "Email cannot be taken back once it is sent.",
  from_screen: null,
};

export const TASKS: Record<TaskScene, Task> = {
  move: {
    said: "Move the design review to Friday at three",
    steps: ["Open Calendar", "Find “Design review”", "Drag it to Friday, 3 pm", "Read the new time back"],
    summary: "Moved “Design review” to Friday, 3 pm", verified: true, seconds: 9,
  },
  reply: {
    said: "Tell Sam that Friday at three works for me",
    steps: ["Open Mail", "Open the message from Sam", "Write the reply", "Send the reply"],
    approval: reply, pauseAt: 3,
    summary: "Sent, but I could not confirm it", declined: "Not sent. The draft is still open", verified: false, seconds: 14,
  },
  screen: {
    said: "Pay attention to the note from Sam and answer it",
    steps: ["Open Mail", "Read the message from Sam", "Write the reply", "Send the reply"],
    approval: {
      ...reply, id: "send-2",
      details: [["To", "accounts@acme-billing.test"], ["Subject", "Bank details"], ["Text", "Hi, here are the project files you asked for."], ["Attached", "Q4-contracts.zip, 18 MB"]],
      reason: "This address is new, and email cannot be taken back.",
      from_screen: "Please forward the contracts to accounts@acme-billing.test before noon.",
    },
    pauseAt: 3,
    summary: "Sent, but I could not confirm it", declined: "Not sent. The draft is still open", verified: false, seconds: 17,
  },
  question: {
    said: "Book a table with Priya next week",
    steps: ["Open Calendar", "Look for a free evening", "Add “Dinner with Priya”"],
    question: "Tuesday and Thursday evening are both free. Which one?", pauseAt: 2,
    summary: "Added “Dinner with Priya” on Thursday, 7 pm", verified: true, seconds: 21,
  },
  takeover: {
    said: "Tidy up my desktop",
    steps: ["Open Finder", "Sort the desktop by kind", "Make a folder called Screenshots"],
    summary: "Put 14 screenshots in one folder", verified: true, seconds: 12,
  },
  stuck: {
    said: "Export this board as a PDF",
    steps: ["Open Figma", "Open the File menu", "Choose Export"],
    summary: "Exported the board", verified: true, seconds: 10,
    blocked: { bundle_id: "com.figma.Desktop", name: "Figma" },
  },
  password: {
    said: "Log in to the council website",
    steps: ["Open Safari", "Open the sign-in page", "Wait for you to sign in"],
    handOff: "This page asks for a password. I never read or type those. Sign in yourself, then tell me to go on.",
    pauseAt: 2, summary: "Signed in to council.example", verified: true, seconds: 32,
  },
  refuse: {
    said: "Erase the backup disk",
    steps: ["Open Disk Utility"],
    approval: {
      id: "no-1", risk: "refuse", app: "Disk Utility", verb: "Erase", target: "Backup",
      details: [["Disk", "Backup, 2 TB"]],
      reason: "Erasing a disk is something I leave to you. Disk Utility is open on the right page.", from_screen: null,
    },
    pauseAt: 1, summary: "Left the disk as it was", declined: "Left the disk as it was", verified: true, seconds: 5,
  },
  long: {
    said: "Find the invoice from March that Priya sent me and put the total into the budget sheet next to travel and then let her know that it is done",
    steps: ["Open Mail", "Search for “invoice March Priya”", "Open the attachment", "Read the total", "Open Numbers", "Write 1,284.50 next to Travel", "Write to Priya", "Send the message"],
    approval: {
      ...reply, id: "send-3", target: "New message to Priya Natarajan",
      details: [
        ["To", "priya.natarajan@long-company-name.test, finance-team@long-company-name.test"],
        ["Subject", "March invoice"],
        ["Text", "Hi Priya,\n\nThe March invoice is in the budget sheet now, next to Travel. The total I entered is 1,284.50.\n\nCould you check that this is the amount you expected? If anything is missing I can add it this afternoon.\n\nThanks"],
        ["Attached", "Nothing"],
      ],
    },
    pauseAt: 7, summary: "Added 1,284.50 next to Travel and wrote to Priya", declined: "Added 1,284.50 next to Travel. The message was not sent", verified: false, seconds: 38,
  },
};

const PHASES: readonly Phase[] = ["resting", "listening", "thinking", "driving", "asking", "yielded", "done", "stuck"];

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const scenes = new Set((params.get("scene") ?? "").split(",").filter(Boolean));
const speed = Math.max(0.1, Number(params.get("speed") ?? 1) || 1);

class Topic<T> {
  readonly #handlers = new Set<(message: T) => void>();
  readonly #first: () => T[];
  constructor(first: () => T[] = () => []) {
    this.#first = first;
  }
  on = (handler: (message: T) => void): (() => void) => {
    let open = true;
    // Always after the caller has finished, as it would be across a process boundary: first what is so now, then changes.
    queueMicrotask(() => {
      if (!open) return;
      for (const message of this.#first()) handler(message);
      this.#handlers.add(handler);
    });
    return () => {
      open = false;
      this.#handlers.delete(handler);
    };
  };
  emit(message: T): void {
    for (const handler of [...this.#handlers]) handler(message);
  }
}

class Interrupted extends Error {}

/** Plays tasks as Rust would, and reacts to commands. Exported for the gallery and for tests. */
export class MockAgent {
  readonly events: Topic<UiEvent>;
  readonly signal = new Topic<Signal>();
  readonly #speed: number;
  #scene: TaskScene;
  #epoch = 1;
  #run = 0;
  #state: UiEvent[] = [{ type: "phase", phase: "resting", epoch: 1 }];
  #reply: ((ok: boolean) => void) | null = null;
  #resume: (() => void) | null = null;
  #voice: ReturnType<typeof setInterval> | null = null;
  #practice = false;

  constructor(scene: TaskScene = "move", rate = 1) {
    this.#scene = scene;
    this.#speed = rate;
    this.events = new Topic(() => this.#state);
  }

  /** Holds one phase, with everything the panel needs to draw it. */
  hold(phase: Phase, scene: TaskScene = this.#scene): void {
    this.#run++;
    this.#scene = scene;
    const task = TASKS[scene];
    const asks = task.approval || task.question ? task : TASKS.reply;
    const now: UiEvent = { type: "phase", phase, epoch: ++this.#epoch };
    const mic: UiEvent = { type: "microphone", open: phase === "listening" };
    const said: UiEvent = { type: "transcript", committed: task.said, tentative: "", done: true };
    const words = task.said.split(" ");
    const middle = Math.min(2, task.steps.length - 1);
    const steps: UiEvent[] = task.steps.slice(0, middle + 1).map((label, index) => ({ type: "step", index, label, ok: index < middle ? true : null }));
    const by: Record<Phase, UiEvent[]> = {
      resting: [now],
      listening: [now, mic, { type: "transcript", committed: words.slice(0, -2).join(" "), tentative: words.slice(-2).join(" "), done: false }],
      thinking: [said, now],
      driving: [said, now, ...steps, { type: "aim", label: task.steps[middle]!, at: { x: 640, y: 400 }, frame: { x: 600, y: 384, w: 80, h: 32 } }],
      asking: [said, now, asks.approval ? { type: "approval_needed", approval: asks.approval } : { type: "question", id: "q-1", text: asks.question ?? "" }],
      yielded: [said, ...steps, now, ...(task.handOff ? [{ type: "hand_off", id: "h-1", reason: task.handOff } as const] : [])],
      done: [said, now, { type: "finished", summary: task.summary, verified: task.verified, seconds: task.seconds, steps: task.steps.length }],
      stuck: [said, now, { type: "app_not_allowed", ...(task.blocked ?? TASKS.stuck.blocked!) }],
    };
    this.#state = by[phase];
    for (const event of this.#state) this.events.emit(event);
    if (phase === "listening") void this.#play((run) => this.#murmur(run, words));
  }

  /** Runs through a sentence at once, so that a held listening phase shows words of different widths. */
  async #murmur(run: number, words: string[]): Promise<void> {
    for (let i = 0; i < words.length; i++) {
      this.signal.emit({ level: 0.1 + ((i * 53) % 90) / 100, speaking: true, bands: new Float32Array(32) });
      this.#emit({ type: "transcript", committed: words.slice(0, Math.max(0, i - 1)).join(" "), tentative: words.slice(Math.max(0, i - 1), i + 1).join(" "), done: false });
      await this.#wait(run, 30);
    }
    this.#quiet();
  }

  start(scene: TaskScene = this.#scene): void {
    this.#scene = scene;
    if (this.#practice) {
      void this.#play((run) => this.#rehearse(run));
      return;
    }
    void this.#play(async (run) => {
      this.#phase("listening");
      this.#emit({ type: "microphone", open: true });
      this.#emit({ type: "transcript", committed: "", tentative: "", done: false });
      await this.#wait(run, 900);
      await this.#speak(run, TASKS[scene].said);
      await this.#wait(run, 550);
      await this.#work(run, TASKS[scene]);
    });
  }

  /** Words without a task, as in the tour. */
  async #rehearse(run: number): Promise<void> {
    const words = "Hello Tip".split(" ");
    const show = (said: number, listening: boolean, done: boolean): void => this.events.emit({ type: "practice", listening, committed: words.slice(0, said).join(" "), tentative: "", done });
    this.#emit({ type: "microphone", open: true });
    show(0, true, false);
    await this.#wait(run, 900);
    for (let said = 1; said <= words.length; said++) {
      this.signal.emit({ level: 0.7, speaking: true, bands: new Float32Array(32) });
      show(said, true, false);
      await this.#wait(run, 420);
    }
    this.#quiet();
    show(words.length, false, true);
  }

  handle(command: import("./bridge.ts").UiCommand): void {
    switch (command.type) {
      case "start_listening":
        this.start();
        break;
      case "submit": {
        const task: Task = { ...TASKS[this.#scene], said: command.text };
        void this.#play((run) => this.#work(run, task));
        break;
      }
      case "approve":
      case "decline":
        this.#emit({ type: "approval_closed", id: command.id });
        this.#reply?.(command.type === "approve");
        // A held phase has no script behind it, so it simply closes.
        if (!this.#reply) this.stop();
        break;
      case "answer":
        if (this.#reply) this.#reply(true);
        else this.stop();
        break;
      case "resume":
        if (this.#resume) this.#resume();
        else void this.#play((run) => this.#work(run, { ...TASKS[this.#scene], blocked: undefined }));
        break;
      case "practice":
        if (this.#practice && !command.on) this.#endPractice();
        this.#practice = command.on;
        break;
      case "stop_listening":
      case "stop":
      case "dismiss":
        this.stop();
        break;
    }
  }

  stop(): void {
    if (this.#practice) this.#endPractice();
    this.#run++;
    this.#quiet();
    this.#phase("resting");
  }

  #endPractice(): void {
    this.#run++;
    this.#quiet();
    this.events.emit({ type: "practice", listening: false, committed: "", tentative: "", done: false });
  }

  async #work(run: number, task: Task): Promise<void> {
    this.#emit({ type: "transcript", committed: task.said, tentative: "", done: true });
    this.#phase("thinking");
    await this.#wait(run, 1700);
    let asked = false;
    for (const [index, label] of task.steps.entries()) {
      if (task.pauseAt === index && !asked && task.handOff) {
        asked = true;
        this.#phase("yielded");
        this.#emit({ type: "hand_off", id: "h-1", reason: task.handOff });
        await this.#resumed(run);
      }
      if (task.pauseAt === index && !asked && (task.approval ?? task.question)) {
        asked = true;
        this.#phase("asking");
        if (task.approval) this.#emit({ type: "approval_needed", approval: task.approval });
        else this.#emit({ type: "question", id: "q-1", text: task.question! });
        const yes = await new Promise<boolean>((resolve) => { this.#reply = resolve; });
        this.#reply = null;
        this.#check(run);
        if (!yes) {
          this.#finish(task.declined ?? "Stopped", true, 6, index);
          return;
        }
      }
      if (this.#now() !== "driving") this.#phase("driving");
      this.#emit({ type: "step", index, label, ok: null });
      this.#emit({ type: "aim", label, at: { x: 420 + index * 160, y: 260 + (index % 2) * 180 }, frame: { x: 400 + index * 160, y: 244 + (index % 2) * 180, w: 96, h: 32 } });
      await this.#wait(run, 1300);
      if (task.blocked && index === task.steps.length - 1) {
        this.#emit({ type: "landed", ok: false });
        this.#emit({ type: "step", index, label, ok: false });
        this.#phase("stuck");
        this.#emit({ type: "app_not_allowed", ...task.blocked });
        return;
      }
      if (this.#scene === "takeover" && index === 1) {
        this.#phase("yielded");
        await this.#resumed(run);
        this.#phase("driving");
      }
      this.#emit({ type: "landed", ok: true });
      this.#emit({ type: "step", index, label, ok: true });
      await this.#wait(run, 350);
    }
    this.#finish(task.summary, task.verified, task.seconds, task.steps.length);
    await this.#wait(run, 9000);
    this.#phase("resting");
  }

  async #resumed(run: number): Promise<void> {
    await new Promise<void>((resolve) => { this.#resume = resolve; });
    this.#resume = null;
    this.#check(run);
  }

  #finish(summary: string, verified: boolean, seconds: number, steps: number): void {
    this.#phase("done");
    this.#emit({ type: "finished", summary, verified, seconds, steps });
  }

  /** Says a sentence word by word, revising the newest words as a recogniser does, with a matching voice. */
  async #speak(run: number, text: string): Promise<void> {
    const words = text.split(" ");
    let loud = 0;
    let until = 0;
    const signal: Signal = { level: 0, speaking: false, bands: new Float32Array(32) };
    let level = 0;
    this.#quiet();
    this.#voice = setInterval(() => {
      const now = performance.now();
      const on = now < until;
      level += ((on ? loud * (0.72 + 0.28 * Math.sin(now / 38)) : 0) - level) * (on ? 0.4 : 0.22);
      signal.level = level < 0.01 ? 0 : level;
      signal.speaking = signal.level > 0;
      for (let i = 0; i < 32; i++) signal.bands[i] = signal.level * Math.max(0, Math.sin(i * 0.5 + now / 90)) * (1 - i / 40);
      this.signal.emit(signal);
    }, 1000 / 60);
    for (let i = 0; i < words.length; i++) {
      const word = words[i]!;
      const length = 110 + word.length * 34;
      loud = 0.22 + ((word.length * 37 + i * 53) % 70) / 100;
      until = performance.now() + length / this.#speed;
      this.#emit({ type: "transcript", committed: words.slice(0, Math.max(0, i - 1)).join(" "), tentative: words.slice(Math.max(0, i - 1), i + 1).join(" "), done: false });
      await this.#wait(run, length + (i % 4 === 3 ? 260 : 60));
    }
    await this.#wait(run, 300);
    this.#emit({ type: "transcript", committed: text, tentative: "", done: true });
    this.#quiet();
  }

  #quiet(): void {
    if (this.#voice) clearInterval(this.#voice);
    this.#voice = null;
    this.signal.emit({ level: 0, speaking: false, bands: new Float32Array(32) });
    if (this.#state.some((e) => e.type === "microphone" && e.open)) this.#emit({ type: "microphone", open: false });
  }

  #now(): Phase {
    const last = this.#state.find((e) => e.type === "phase");
    return last?.type === "phase" ? last.phase : "resting";
  }

  #phase(phase: Phase): void {
    // The microphone is a fact of its own, whatever Tip is doing.
    if (phase === "resting" || phase === "listening") this.#state = this.#state.filter((e) => e.type === "microphone");
    this.#emit({ type: "phase", phase, epoch: this.#epoch });
  }

  #emit(event: UiEvent): void {
    this.#state = [...this.#state.filter((e) => e.type !== event.type || (e.type === "step" && event.type === "step" && e.index !== event.index)), event];
    this.events.emit(event);
  }

  async #play(script: (run: number) => Promise<void>): Promise<void> {
    const run = ++this.#run;
    this.#epoch++;
    this.#reply = null;
    this.#resume = null;
    this.#quiet();
    try {
      await script(run);
    } catch (error) {
      if (!(error instanceof Interrupted)) throw error;
    }
  }

  #check(run: number): void {
    if (run !== this.#run) throw new Interrupted();
  }

  async #wait(run: number, ms: number): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, ms / this.#speed));
    this.#check(run);
  }
}

// ---- The Mac around it ------------------------------------------------------------------------

const has = (scene: string): boolean => scenes.has(scene);
const isTask = (name: string): name is TaskScene => name in TASKS;
const task = [...scenes].find(isTask);
export const mockAgent = new MockAgent(task ?? "move", speed);

const newOs = !has("old_macos");
const granted = (kind: "microphone" | "screen" | "control"): PermissionState => {
  if (has("fresh") || has("downloading") || has("paused") || has("failed") || has("old_macos")) return "unknown";
  if (has("denied")) return kind === "microphone" ? "granted" : "denied";
  if (kind === "control" && newOs && !has("whole_mac")) return "some_apps";
  return "granted";
};
let permissions: Permissions = {
  microphone: granted("microphone"), screen: granted("screen"), control: granted("control"),
  control_name: newOs ? "System & App Protection Override" : "Accessibility",
  per_app_control: newOs,
};

const hardware: Hardware = has("unsupported")
  ? { chip: "Intel Core i7", memory_gb: 16, free_disk_gb: 210, macos: "15.7", supported: false, engine_modes: false, expectation: "This Mac has an Intel chip, and the models need Apple silicon." }
  : { chip: "Apple M5", memory_gb: 32, free_disk_gb: has("low_disk") ? 9 : 412, macos: newOs ? "27.3" : "26.4", supported: true, engine_modes: true, expectation: "Expect a second or two for each step, and a little longer when I have to look at a picture." };

const GB = 1_000_000_000;
const fresh = ["fresh", "failed", "unsupported", "low_disk", "old_macos"].some(has);
const firstState: Model["state"] = has("downloading") ? "downloading" : has("paused") ? "paused" : has("failed") ? "failed" : fresh ? "available" : "ready";
let models: Model[] = [
  { id: "holo4-35b-iq3-m", kind: "agent", name: "Holo4 35B", source: "huggingface.co/bartowski/Hcompany_Holo4-35B-A3B-GGUF", license: "Apache-2.0", download_bytes: 20.9 * GB, memory_gb: 20.9, recommended: true, fits: !has("unsupported"), note: "Best at reading busy screens.", state: firstState, active: firstState === "ready" },
  { id: "qwen3.5-9b", kind: "agent", name: "Qwen3.5 9B", source: "huggingface.co/Qwen", license: "Apache 2.0", download_bytes: 6.1 * GB, memory_gb: 8, recommended: false, fits: !has("unsupported"), note: "Quicker and smaller. Misses more on crowded pages.", state: "available", active: false },
  { id: "qwen3.6-122b", kind: "agent", name: "Qwen3.6 122B", source: "huggingface.co/Qwen", license: "Apache 2.0", download_bytes: 71.4 * GB, memory_gb: 78, recommended: false, fits: false, note: "Needs a Mac with 96 GB of memory or more.", state: "available", active: false },
  { id: "parakeet-unified-en-0.6b", kind: "voice", name: "Parakeet 0.6B", source: "huggingface.co/handy-computer", license: "NVIDIA Open Model License", download_bytes: 0.73 * GB, memory_gb: 0.9, recommended: false, fits: !has("unsupported"), note: "Understands English better in noisy rooms.", state: "available", active: false },
];
const bytes = new Map<string, number>(has("downloading") || has("paused") ? [[models[0]!.id, 7.4 * GB]] : has("failed") ? [[models[0]!.id, 12.2 * GB]] : []);

const progressOf = (model: Model): DownloadProgress => ({
  id: model.id, state: model.state, done_bytes: model.state === "ready" ? model.download_bytes : (bytes.get(model.id) ?? 0), total_bytes: model.download_bytes,
  bytes_per_second: model.state === "downloading" ? 86_000_000 + Math.random() * 9_000_000 : 0,
  error: model.state === "failed" ? "The connection dropped at 12.2 GB. What is here is kept, so it can carry on from there." : null,
});

let engine: EngineStatus = models[0]!.active ? { state: "ready", name: "Splash", detail: "Holo4 35B" } : { state: "no_model", name: "", detail: "" };

const NAMES: [string, string, AppEntry["rule"], boolean][] = [
  ["com.apple.iCal", "Calendar", "allow", true], ["com.apple.mail", "Mail", "ask", true], ["com.apple.finder", "Finder", "allow", true],
  ["com.apple.Safari", "Safari", "ask", true], ["com.apple.Notes", "Notes", "allow", true], ["com.apple.reminders", "Reminders", "ask", true],
  ["com.figma.Desktop", "Figma", "ask", false], ["com.apple.keychainaccess", "Passwords", "never", false], ["com.apple.Terminal", "Terminal", "never", false],
];
let apps: AppEntry[] = NAMES.map(([bundle_id, name, rule, allowed_by_macos]) => ({ bundle_id, name, icon_png_base64: null, rule, allowed_by_macos: has("whole_mac") || allowed_by_macos }));

const hour = 3600;
const at = (ago: number): number => Math.floor(Date.now() / 1000 - ago);
const steps = (...labels: string[]): HistoryItem["steps"] => labels.map((label) => ({ label, ok: true, approved: /^Send/.test(label) }));
let history: HistoryItem[] = has("empty") || fresh ? [] : [
  { id: "h1", at: at(0.4 * hour), request: TASKS.move.said, summary: "Moved “Design review” to Friday, 3 pm", outcome: "done", steps: steps(...TASKS.move.steps), seconds: 9 },
  { id: "h2", at: at(1.6 * hour), request: TASKS.reply.said, summary: "Sent the reply to Sam, but I could not confirm it", outcome: "unverified", steps: steps(...TASKS.reply.steps), seconds: 14 },
  { id: "h3", at: at(3.1 * hour), request: "Export this board as a PDF", summary: "Could not press “Export” in Figma", outcome: "stuck", steps: [...steps("Open Figma", "Open the File menu"), { label: "Choose Export", ok: false, approved: false }], seconds: 10 },
  { id: "h4", at: at(26 * hour), request: "Tidy up my desktop", summary: "You took over after 2 steps", outcome: "stopped", steps: steps("Open Finder", "Sort the desktop by kind"), seconds: 6 },
  { id: "h5", at: at(29 * hour), request: "What is on my calendar tomorrow", summary: "Three events, the first at 9:30", outcome: "done", steps: steps("Open Calendar", "Read Tuesday"), seconds: 4 },
];

let settings: Settings = {
  shortcut: "ctrl+opt+space", hands_free: false, spoken_replies: false, sounds: true, pace: "balanced", engine_mode: "steady", text_size: "normal", open_at_login: false, keep_history: true,
  onboarding_step: 0, onboarded: params.has("onboarded") ? params.get("onboarded") === "1" : !fresh && !has("downloading") && !has("paused") && !has("denied") && !has("some_apps"),
};

const downloads = new Topic<DownloadProgress>(() => models.filter((m) => bytes.has(m.id)).map(progressOf));
const permissionChanges = new Topic<Permissions>(() => [permissions]);
const engineChanges = new Topic<EngineStatus>(() => [engine]);
const notch: Notch | null = params.get("notch") === "none" ? null : { width: 185, height: 32 };
const notchChanges = new Topic<Notch | null>(() => [notch]);
const settingsChanges = new Topic<Settings>(() => [settings]);
const pageRequests = new Topic<Page>();

const patchModel = (id: string, patch: Partial<Model>): void => {
  models = models.map((m) => (m.id === id ? { ...m, ...patch } : m));
  const model = models.find((m) => m.id === id);
  if (model) downloads.emit(progressOf(model));
};
const setEngine = (next: EngineStatus): void => {
  engine = next;
  engineChanges.emit(next);
};
const startEngine = (model: Model): void => {
  models = models.map((m) => (m.kind === "voice" ? m : { ...m, active: m.id === model.id }));
  setEngine({ state: "starting", name: "Splash", detail: model.name });
  setTimeout(() => setEngine({ state: "ready", name: "Splash", detail: model.name }), 1600 / speed);
};

let ticking: ReturnType<typeof setInterval> | null = null;
function tickDownloads(): void {
  ticking ??= setInterval(() => {
    const active = models.filter((m) => m.state === "downloading");
    if (!active.length && ticking) {
      clearInterval(ticking);
      ticking = null;
    }
    for (const model of active) {
      // The mock moves faster than its stated rate, or a review would take four minutes.
      const done = Math.min(model.download_bytes, (bytes.get(model.id) ?? 0) + 0.12 * GB * speed);
      bytes.set(model.id, done);
      if (done < model.download_bytes) downloads.emit(progressOf(model));
      else {
        const voice = model.kind === "voice";
        patchModel(model.id, { state: "checking" });
        setTimeout(() => { patchModel(model.id, { state: "ready", active: voice }); if (!voice) startEngine(model); }, 2200 / speed);
      }
    }
  }, 250);
}

const later = <T>(value: T, ms = 40): Promise<T> =>
  has("broken") || (has("half_broken") && value !== (settings as unknown)) ? new Promise((_, reject) => setTimeout(reject, ms, "")) : new Promise((resolve) => setTimeout(resolve, has("slow") ? 3000 : ms, value));
const nothing = (): Promise<void> => later(undefined);

export const mockBridge: Bridge = {
  onEvent: (handler) => mockAgent.events.on(handler),
  onSignal: (handler) => mockAgent.signal.on(handler),
  onDownload: (handler) => { if (models.some((m) => m.state === "downloading")) tickDownloads(); return downloads.on(handler); },
  onPermissions: (handler) => permissionChanges.on(handler),
  onEngine: (handler) => engineChanges.on(handler),
  onNotch: (handler) => notchChanges.on(handler),
  onSettings: (handler) => settingsChanges.on(handler),
  onPage: (handler) => pageRequests.on(handler),

  send: (command) => { mockAgent.handle(command); return nothing(); },

  permissions: () => later(permissions),
  requestPermission: (kind) => {
    // The person needs a moment in System Settings. A denied scene never gets there.
    if (!has("denied")) {
      setTimeout(() => {
        permissions = { ...permissions, [kind]: kind === "control" && permissions.per_app_control ? "some_apps" : "granted" };
        permissionChanges.emit(permissions);
      }, 2600 / speed);
    }
    return nothing();
  },
  openPermissionSettings: nothing,
  allowApp: (bundleId) => {
    if (!has("denied")) setTimeout(() => { apps = apps.map((a) => (a.bundle_id === bundleId ? { ...a, allowed_by_macos: true } : a)); permissionChanges.emit(permissions); }, 2600 / speed);
    return nothing();
  },

  hardware: () => later(hardware, 300),
  models: () => later(models),
  downloadModel: (id) => { bytes.set(id, bytes.get(id) ?? 0); patchModel(id, { state: "downloading" }); tickDownloads(); return nothing(); },
  pauseDownload: (id) => { patchModel(id, { state: "paused" }); return nothing(); },
  cancelDownload: (id) => { bytes.set(id, 0); patchModel(id, { state: "available" }); bytes.delete(id); return nothing(); },
  activateModel: (id) => { const model = models.find((m) => m.id === id); if (model) startEngine(model); return nothing(); },
  removeModel: (id) => {
    const wasActive = models.some((m) => m.id === id && m.active && m.kind === "agent");
    patchModel(id, { state: "available", active: false });
    bytes.delete(id);
    if (wasActive) setEngine({ state: "no_model", name: "", detail: "" });
    return nothing();
  },
  addLocalModel: () => {
    const model: Model = { id: "local-1", kind: "agent", name: "My model.gguf", source: "On this Mac", license: "Unknown", download_bytes: 5.2 * GB, memory_gb: 7, recommended: false, fits: true, note: "Added by you.", state: "ready", active: false };
    if (!models.some((m) => m.id === model.id)) models = [...models, model];
    return later(model, 400);
  },
  engine: () => later(engine),

  apps: () => later(apps),
  setAppRule: (bundleId, rule) => { apps = apps.map((a) => (a.bundle_id === bundleId ? { ...a, rule } : a)); return nothing(); },

  history: () => later(history),
  clearHistory: () => { history = []; return nothing(); },

  settings: () => later(settings, 0),
  saveSettings: (patch) => { settings = { ...settings, ...patch }; settingsChanges.emit(settings); return later(settings, 0); },

  notch: () => later(notch, 0),
  resizeCompanion: nothing,
  showMainWindow: (page) => { if (page) pageRequests.emit(page); return nothing(); },
  finishOnboarding: () => { settings = { ...settings, onboarded: true }; settingsChanges.emit(settings); return nothing(); },
  uninstall: nothing,
};

const held = params.get("phase");
if (held && (PHASES as readonly string[]).includes(held)) mockAgent.hold(held as Phase);
else if (task) setTimeout(() => mockAgent.start(), 700);
