// The complete interface between the web UI and Rust. The Rust side mirrors these names exactly.

import type { Start, Way } from "../flight/flight.ts";
import type { Moment } from "../onboarding/moments.ts";

export type Phase = "resting" | "listening" | "thinking" | "driving" | "asking" | "yielded" | "done" | "stuck";
export type Risk = "observe" | "reversible" | "recoverable" | "external" | "hand_off" | "refuse";
export interface Point { x: number; y: number }
export interface Rect { x: number; y: number; w: number; h: number }

export interface Approval {
  id: string;
  risk: Risk;
  app: string;
  verb: string;
  target: string;
  details: [string, string][];
  reason: string;
  /** The screen text this came from, when the person did not say it themselves. */
  from_screen: string | null;
}

/** One thing that Tip waits for, in words for the person. */
export interface Wait { id: string; words: string }
/** Why Tip does not listen for its name although it was asked to. */
export type NameOff = "in_use" | "locked" | "power" | "bluetooth" | "no_access";

export type UiEvent =
  | { type: "phase"; phase: Phase; epoch: number }
  | { type: "transcript"; committed: string; tentative: string; done: boolean }
  | { type: "say"; text: string }
  /** With `to`, the mitt carries it there. */
  | { type: "aim"; label: string; at: Point; frame: Rect | null; to: Point | null }
  | { type: "landed"; ok: boolean }
  | { type: "step"; index: number; label: string; ok: boolean | null }
  | { type: "approval_needed"; approval: Approval }
  | { type: "approval_closed"; id: string }
  /**
   * Something final that the person asked for is about to happen, and goes ahead by itself after this many
   * seconds. `verb` and `target` read as one line, such as "Sending" and "to Sam". The phase stays `driving`.
   * `stop`, Esc twice and speech cancel it.
   */
  | { type: "heads_up"; id: string; verb: string; target: string; app: string; seconds: number }
  | { type: "heads_up_over"; id: string; went_ahead: boolean }
  | { type: "question"; id: string; text: string }
  /** He is at the notch for the first time, and waves. The phase is `done`, and what he says comes as `finished`. */
  | { type: "hello" }
  | { type: "finished"; summary: string; verified: boolean; seconds: number; steps: number }
  /** With a permission, allowing it in System Settings solves the problem. */
  | { type: "problem"; title: string; fix: string; permission: PermissionKind | null }
  /** The person has to do the next part themselves. Answer with `resume`. */
  | { type: "hand_off"; id: string; reason: string }
  /** macOS does not let Tip use this app yet. Answer with `allowApp`, then `resume`. */
  | { type: "app_not_allowed"; bundle_id: string; name: string }
  /** The microphone is really open or really closed. */
  | { type: "microphone"; open: boolean }
  /** Speech while practice is on. Never part of a task. */
  | { type: "practice"; listening: boolean; committed: string; tentative: string; done: boolean }
  /** Everything Tip waits for, each time it changes. A fact of its own, whatever the phase is. */
  | { type: "waits"; items: Wait[] }
  /** What Tip waited for has come, and a piece of work of its own begins. `request` is what the person had asked for. */
  | { type: "happened"; request: string }
  /** Something is drawn on the screen, or nothing is any more. A fact of its own. */
  | { type: "drawing"; on: boolean }
  /** The person is being taught, and works with their own hands. */
  | { type: "lesson"; on: boolean }
  /** The next step of a lesson, which is for the person. The phase is `yielded`. `resume` skips it. */
  | { type: "your_turn"; id: string; number: number; text: string }
  /** Tip watches the person, to learn from them. The phase is `yielded`. `resume` keeps it, `stop` forgets it. */
  | { type: "learning"; steps: number; last: string }
  /** Something worth remembering, in the person's own words. It goes when the result goes. */
  | { type: "offer"; id: string; text: string }
  /** The microphone would be open, and stays closed because the Mac plays something aloud. It opens afterwards, or when somebody presses for it. A fact of its own. */
  | { type: "playing"; on: boolean }
  /** The microphone is open for Tip's name and nothing else. A fact of its own. */
  | { type: "name_watch"; on: boolean; off: NameOff | null };

export type UiCommand =
  /**
   * During work this is the person speaking up. While a question is open, what they say is the answer. While the microphone
   * is off none opens, and the work rests until they have written.
   */
  | { type: "start_listening" }
  /** Closes the microphone. What was said until now counts, as if the person had let go of the key. While it is off, they have left the field. */
  | { type: "stop_listening" }
  /**
   * The microphone button. Turned on, he listens at once, or macOS is asked for it. Turned off, the field stays. Whatever is
   * typed and sent turns it off, too.
   */
  | { type: "microphone"; on: boolean }
  /** What goes on in the field. While somebody is there and has written something, no microphone is open. */
  | { type: "field"; has_keyboard: boolean; has_words: boolean }
  /** Typed words. They replace anything that is being said. */
  | { type: "submit"; text: string }
  /** Tip shows how it is done, and the person would rather have him do it. */
  | { type: "do_it_for_me" }
  | { type: "approve"; id: string }
  | { type: "decline"; id: string }
  | { type: "answer"; id: string; text: string }
  /** Go on after a pause or a hand-off, or try the last request again when stuck. */
  | { type: "resume" }
  | { type: "stop" }
  /** The person has read the result or the problem. Changes nothing else. */
  | { type: "dismiss" }
  /**
   * While on, listening only shows words as `practice` events, and nothing said becomes a request. While the microphone is
   * off, the shortcut shows as a `practice` that listens and is over at once.
   */
  | { type: "practice"; on: boolean }
  /** Gives up one of the things in the last `waits`. */
  | { type: "stop_waiting"; id: string }
  /** Keeps what the last `offer` says. */
  | { type: "remember"; id: string }
  /** One value for each gap of the routine. */
  | { type: "run"; routine: string; values: string[] };

export type PermissionKind = "microphone" | "screen" | "control";
export type PermissionState = "unknown" | "denied" | "some_apps" | "granted";

export interface Permissions {
  microphone: PermissionState;
  screen: PermissionState;
  control: PermissionState;
  /** What this macOS version calls the control permission. */
  control_name: string;
  /** True on macOS 27.3 and later, where control can be for the whole Mac or for chosen apps. */
  per_app_control: boolean;
}

export interface Hardware {
  chip: string;
  memory_gb: number;
  free_disk_gb: number;
  macos: string;
  supported: boolean;
}

export interface Model {
  id: string;
  /** `agent` models think, and one of them is in use. `voice` models help with listening, and are used once they are here. */
  kind: "agent" | "voice";
  name: string;
  source: string;
  license: string;
  download_bytes: number;
  /** How much more room the rest of it needs on this disk, next to what macOS keeps for itself. */
  missing_bytes: number;
  memory_gb: number;
  recommended: boolean;
  fits: boolean;
  note: string;
  state: "available" | "queued" | "downloading" | "paused" | "checking" | "ready" | "failed";
  active: boolean;
}

export interface DownloadProgress {
  id: string;
  state: Model["state"];
  done_bytes: number;
  total_bytes: number;
  bytes_per_second: number;
  /**
   * Why nothing arrives, while that is so. Rust goes on by itself: `full` once there is room, `offline` when the internet is
   * back, `broken` and `refused` after a while, and `costly` with a better connection than a phone's, or with a yes.
   * `damaged`: this copy of the app has to be installed again.
   */
  trouble: "full" | "offline" | "broken" | "refused" | "damaged" | "costly" | null;
}

/** `stopped` is normal: the chosen model starts with the next request. */
export type EngineState = "no_model" | "stopped" | "starting" | "ready" | "failed" | "stuck";
export interface EngineStatus { state: EngineState; name: string; detail: string }

/** `allow` is the rule for every app that has no other, also for apps installed later. */
export type AppRule = "ask" | "allow" | "never";
export interface AppEntry {
  bundle_id: string;
  name: string;
  icon_png_base64: string | null;
  rule: AppRule;
  /** Whether macOS lets us control this app right now. */
  allowed_by_macos: boolean;
}

export interface HistoryItem {
  id: string;
  /** Unix seconds. */
  at: number;
  request: string;
  summary: string;
  outcome: "done" | "unverified" | "stopped" | "stuck";
  steps: { label: string; ok: boolean; approved: boolean }[];
  seconds: number;
}

export type TextSize = "normal" | "large" | "larger";
/** `surprises`: only before something final that the person did not ask for. `always`: before anything final. */
export type AskMe = "never" | "surprises" | "always";
/** The last two are Settings with the box about Tippamitt open, for everybody and for support. */
export type Page = "activity" | "routines" | "memory" | "apps" | "settings" | "about" | "support";
/** The languages of the interface. */
export type Tongue = "en" | "he" | "es" | "fr" | "de" | "ja";

export interface Note { id: string; text: string; /** Unix seconds. */ at: number }
export interface Memory { /** How Tip should work. */ instructions: string; notes: Note[] }

export interface Schedule { /** Monday is 0. */ days: number[]; /** Such as "16:00". */ at: string; /** One for each gap. */ values: string[] }
export interface Routine {
  id: string;
  name: string;
  /** Text with gaps: a number is the place of a value. */
  say: (string | number)[];
  /** What stood in each gap last time. */
  gaps: string[];
  /** For the person to read. */
  steps: string[];
  schedule: Schedule | null;
  /** Unix seconds of the next run by itself. */
  next: number | null;
  last: { at: number; end: "checked" | "not_checked" | "stopped" | "stuck" | "missed" } | null;
  /** The step at which Tip had to find another way last time. The first one is 1. */
  stumbled: number | null;
}

/** A language that Tip can hear. Those of the person come from Apple by themselves, and `adding` ones are on their way. */
export interface SpeechLanguage { code: string; name: string; state: "ready" | "missing" | "adding" }

export interface Settings {
  shortcut: string;
  /** What woke Tip until something else on this Mac turned out to use it. Null once the person has picked one. */
  shortcut_before: string | null;
  /** They typed what they asked for last, and have not pressed the microphone button since. No microphone is opened. */
  microphone_off: boolean;
  /** Counts while they speak. The microphone stays open between requests, and the end of each one is detected. It closes after half a minute of silence. */
  hands_free: boolean;
  spoken_replies: boolean;
  sounds: boolean;
  /** In the tour. */
  music: boolean;
  ask_me: AskMe;
  /** For both windows. */
  text_size: TextSize;
  /** Of the interface. Null is the first language of macOS that we have. */
  language: Tongue | null;
  /** Answer to "Hey Tippamitt". No page shows it until the detector is good enough. */
  wake_word: boolean;
  open_at_login: boolean;
  keep_history: boolean;
  onboarding_step: number;
  onboarded: boolean;
  /** Tip has said once that he stays when the window closes. */
  told_where: boolean;
}

/** Live voice, up to 60 times a second. Read it in requestAnimationFrame, never through React state. */
export interface Signal { level: number; speaking: boolean; bands: Float32Array }

/** Tip sets off for the notch. `began`: when he was called, in Unix milliseconds, so that every window has him at the same place. */
export interface Leap { began: number; start: Start }
/** What becomes of the flight. The layer hears of `off`, and of `cut` when somebody would rather have him home at once. The tour hears of the others: the layer can show him at any moment, he can be seen on the display now, and he is home or the layer is gone. */
export type FlightNews = { type: "off"; leap: Leap; way: Way } | { type: "cut" } | { type: "ready" } | { type: "seen" } | { type: "over" };

/** Size of the physical notch in points, or null when the display has none. */
export interface Notch { width: number; height: number }

export interface Bridge {
  /** Delivers a full snapshot first, then changes. Returns an unsubscribe function. */
  onEvent(handler: (event: UiEvent) => void): () => void;
  onSignal(handler: (signal: Signal) => void): () => void;
  onDownload(handler: (progress: DownloadProgress) => void): () => void;
  onPermissions(handler: (permissions: Permissions) => void): () => void;
  onEngine(handler: (status: EngineStatus) => void): () => void;
  /** Also when the companion moves to another display. */
  onNotch(handler: (notch: Notch | null) => void): () => void;
  /** Whether the person's pointer is over the hollow. No news while Tip clicks something under it, because then it is his. */
  onHover(handler: (isOver: boolean) => void): () => void;
  /** Settings saved in either window. */
  onSettings(handler: (settings: Settings) => void): () => void;
  /** Go to this page. The first page of a new window is in its address, as in `index.html#memory`, so nothing is sent at first. */
  onPage(handler: (page: Page) => void): () => void;
  onFlight(handler: (news: FlightNews) => void): () => void;

  send(command: UiCommand): Promise<void>;

  permissions(): Promise<Permissions>;
  requestPermission(kind: PermissionKind): Promise<void>;
  openPermissionSettings(kind: PermissionKind): Promise<void>;
  /** Asks macOS to let Tip use this one app. Before macOS 27.3 this asks for all apps. */
  allowApp(bundleId: string): Promise<void>;

  hardware(): Promise<Hardware>;
  models(): Promise<Model[]>;
  /** On a connection that costs the person something it waits for a better one, unless they want it `anyway`. */
  downloadModel(id: string, anyway: boolean): Promise<void>;
  pauseDownload(id: string): Promise<void>;
  cancelDownload(id: string): Promise<void>;
  activateModel(id: string): Promise<void>;
  removeModel(id: string): Promise<void>;
  /** Opens a file picker. Resolves to null if the person cancels. */
  addLocalModel(): Promise<Model | null>;
  engine(): Promise<EngineStatus>;

  /** Every app on this Mac, with its rule. */
  apps(): Promise<AppEntry[]>;
  setAppRule(bundleId: string, rule: AppRule): Promise<void>;

  history(): Promise<HistoryItem[]>;
  clearHistory(): Promise<void>;

  memory(): Promise<Memory>;
  /** Refuses passwords, and anything too long, with a sentence for the person. */
  saveMemory(memory: Memory): Promise<Memory>;
  routines(): Promise<Routine[]>;
  saveRoutine(id: string, name: string, schedule: Schedule | null): Promise<Routine>;
  removeRoutine(id: string): Promise<void>;
  /** Takes back the last `removeRoutine` with this id. A time that it had begins again now. */
  restoreRoutine(id: string): Promise<Routine>;

  speechLanguages(): Promise<SpeechLanguage[]>;

  /** Something that can be heard. Whether it is, the Mac and the settings decide. */
  moment(moment: Moment): Promise<void>;

  settings(): Promise<Settings>;
  saveSettings(patch: Partial<Settings>): Promise<Settings>;
  /** Of the app, such as "1.0.2". */
  version(): Promise<string>;

  notch(): Promise<Notch | null>;
  /** How big the hollow is, or is going to be in a moment. Only there does its window take the mouse. Call once per layout change, never per frame. */
  resizeCompanion(width: number, height: number): Promise<void>;
  showMainWindow(page?: Page): Promise<void>;
  finishOnboarding(): Promise<void>;
  /** Makes the layer for Tip's flight out of the tour. It is clear, and takes no clicks. */
  prepareFlight(): Promise<void>;
  /** Off he goes, over the layer. Null if it is not ready, and then nothing is shown there. */
  fly(leap: Leap): Promise<Way | null>;
  /** From the layer itself: it can draw him, he is seen on it, or it is empty again and may go. */
  flightIs(state: "ready" | "seen" | "over"): Promise<void>;
  /** Takes the layer away, whatever it shows. `fades`: he may fade out, for a tenth of a second. */
  endFlight(fades?: boolean): Promise<void>;
  /** He is home for the first time. He looks out of the notch, waves, and says how to call him. */
  welcome(): Promise<void>;
  /** The page of System Settings that says what fills the disk. */
  openStorage(): Promise<void>;
  /** The text with the licences of everything in the app. */
  openLicences(): Promise<void>;
  /** Quits, and macOS opens Tippamitt again. A permission for the screen only counts from then on. */
  restart(): Promise<void>;
  /** Removes models, settings, history and permissions after a native confirmation. */
  uninstall(): Promise<void>;
}
