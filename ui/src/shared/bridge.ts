// The complete interface between the web UI and Rust. The Rust side mirrors these names exactly.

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

export type UiEvent =
  | { type: "phase"; phase: Phase; epoch: number }
  | { type: "transcript"; committed: string; tentative: string; done: boolean }
  | { type: "say"; text: string }
  | { type: "aim"; label: string; at: Point; frame: Rect | null }
  | { type: "landed"; ok: boolean }
  | { type: "step"; index: number; label: string; ok: boolean | null }
  | { type: "approval_needed"; approval: Approval }
  | { type: "approval_closed"; id: string }
  /**
   * Something final that the person asked for is about to happen, and goes ahead by itself after this many
   * seconds. `verb` and `target` read as one line, such as "Sending" and "to Sam". The phase stays `driving`.
   * `stop`, Esc, the mouse and speech cancel it.
   */
  | { type: "heads_up"; id: string; verb: string; target: string; app: string; seconds: number }
  | { type: "heads_up_over"; id: string; went_ahead: boolean }
  | { type: "question"; id: string; text: string }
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
  | { type: "practice"; listening: boolean; committed: string; tentative: string; done: boolean };

export type UiCommand =
  /** During work this is the person speaking up. While a question is open, what they say is the answer. */
  | { type: "start_listening" }
  /** Closes the microphone. What was said until now counts, as if the person had let go of the key. */
  | { type: "stop_listening" }
  /** Typed words. They replace anything that is being said. */
  | { type: "submit"; text: string }
  | { type: "approve"; id: string }
  | { type: "decline"; id: string }
  | { type: "answer"; id: string; text: string }
  /** Go on after a takeover or a hand-off, or try the last request again when stuck. */
  | { type: "resume" }
  | { type: "stop" }
  /** The person has read the result or the problem. Changes nothing else. */
  | { type: "dismiss" }
  /** While on, listening only shows words as `practice` events, and nothing said becomes a request. */
  | { type: "practice"; on: boolean };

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
  /** The engine for this Mac can work in either `engine_mode`. Otherwise that setting changes nothing. */
  engine_modes: boolean;
  /** One plain sentence on what to expect on this Mac. */
  expectation: string;
}

export interface Model {
  id: string;
  /** `agent` models think, and one of them is in use. `voice` models help with listening, and are used once they are here. */
  kind: "agent" | "voice";
  name: string;
  source: string;
  license: string;
  download_bytes: number;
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
  error: string | null;
}

/** `stopped` is normal: the chosen model starts with the next request. */
export type EngineState = "no_model" | "stopped" | "starting" | "ready" | "failed";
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
export type Page = "activity" | "apps" | "models" | "settings";

export interface Settings {
  shortcut: string;
  /** The microphone stays open between requests, and the end of each one is detected. It closes after half a minute of silence. */
  hands_free: boolean;
  spoken_replies: boolean;
  sounds: boolean;
  ask_me: AskMe;
  pace: "deliberate" | "balanced" | "fast";
  /** How the model answers. A change starts the engine again, after the task in hand. */
  engine_mode: "steady" | "fast";
  /** For both windows. */
  text_size: TextSize;
  open_at_login: boolean;
  keep_history: boolean;
  onboarding_step: number;
  onboarded: boolean;
}

/** Live voice, up to 60 times a second. Read it in requestAnimationFrame, never through React state. */
export interface Signal { level: number; speaking: boolean; bands: Float32Array }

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
  /** Settings saved in either window. */
  onSettings(handler: (settings: Settings) => void): () => void;
  /** Go to this page. The first page of a new window is in its address, as in `index.html#models`, so nothing is sent at first. */
  onPage(handler: (page: Page) => void): () => void;

  send(command: UiCommand): Promise<void>;

  permissions(): Promise<Permissions>;
  requestPermission(kind: PermissionKind): Promise<void>;
  openPermissionSettings(kind: PermissionKind): Promise<void>;
  /** Asks macOS to let Tip use this one app. Before macOS 27.3 this asks for all apps. */
  allowApp(bundleId: string): Promise<void>;

  hardware(): Promise<Hardware>;
  models(): Promise<Model[]>;
  downloadModel(id: string): Promise<void>;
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

  settings(): Promise<Settings>;
  saveSettings(patch: Partial<Settings>): Promise<Settings>;

  notch(): Promise<Notch | null>;
  /** How big the hollow is, or is going to be in a moment. Only there does its window take the mouse. Call once per layout change, never per frame. */
  resizeCompanion(width: number, height: number): Promise<void>;
  showMainWindow(page?: Page): Promise<void>;
  finishOnboarding(): Promise<void>;
  /** Removes models, settings, history and permissions after a native confirmation. */
  uninstall(): Promise<void>;
}
