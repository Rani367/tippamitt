import { Channel, invoke } from "@tauri-apps/api/core";
import type { Way } from "../flight/flight.ts";
import type { AppEntry, Bridge, DownloadProgress, EngineStatus, FlightNews, Hardware, HistoryItem, Memory, Model, Notch, Page, Permissions, Routine, Settings, Signal, SpeechLanguage, UiEvent } from "./bridge.ts";

/**
 * The real bridge. Every method is a Tauri command with its own name in snake_case, and its arguments
 * keep their camelCase names, which is what Tauri maps to snake_case parameters by default.
 *
 * Streams: `on_event`, `on_signal`, `on_download`, `on_permissions`, `on_engine`, `on_notch`, `on_hover`,
 * `on_settings`, `on_page` and `on_flight` each take a `channel` and keep sending to it until `off` is called with that channel's id.
 * Everything but the signal is JSON. The signal is raw little-endian f32: level, speaking (0 or 1), then the bands.
 */
function stream<T>(command: string, handler: (message: T) => void): () => void {
  const channel = new Channel<T>();
  let open = true;
  channel.onmessage = (message) => {
    if (open) handler(message);
  };
  void invoke(command, { channel });
  return () => {
    open = false;
    void invoke("off", { channel: channel.id });
  };
}

/** Decodes one signal message into a buffer that is used again, so 60 of them a second make no garbage. */
export function decodeSignal(message: ArrayBuffer | ArrayLike<number>, into: Signal): Signal {
  const bytes = message instanceof ArrayBuffer ? message : Uint8Array.from(message).buffer;
  const floats = new Float32Array(bytes, 0, bytes.byteLength >> 2);
  into.level = floats[0] ?? 0;
  into.speaking = (floats[1] ?? 0) > 0.5;
  const bands = Math.max(0, floats.length - 2);
  if (into.bands.length !== bands) into.bands = new Float32Array(bands);
  into.bands.set(floats.subarray(2));
  return into;
}

export const tauriBridge: Bridge = {
  onEvent: (handler) => stream<UiEvent>("on_event", handler),
  onSignal: (handler) => {
    const signal: Signal = { level: 0, speaking: false, bands: new Float32Array(32) };
    return stream<ArrayBuffer | number[]>("on_signal", (message) => handler(decodeSignal(message, signal)));
  },
  onDownload: (handler) => stream<DownloadProgress>("on_download", handler),
  onPermissions: (handler) => stream<Permissions>("on_permissions", handler),
  onEngine: (handler) => stream<EngineStatus>("on_engine", handler),
  onNotch: (handler) => stream<Notch | null>("on_notch", handler),
  onHover: (handler) => stream<boolean>("on_hover", handler),
  onSettings: (handler) => stream<Settings>("on_settings", handler),
  onPage: (handler) => stream<Page>("on_page", handler),
  onFlight: (handler) => stream<FlightNews>("on_flight", handler),

  send: (command) => invoke("send", { command }),

  permissions: () => invoke<Permissions>("permissions"),
  requestPermission: (kind) => invoke("request_permission", { kind }),
  openPermissionSettings: (kind) => invoke("open_permission_settings", { kind }),
  allowApp: (bundleId) => invoke("allow_app", { bundleId }),

  hardware: () => invoke<Hardware>("hardware"),
  models: () => invoke<Model[]>("models"),
  downloadModel: (id, anyway) => invoke("download_model", { id, anyway }),
  pauseDownload: (id) => invoke("pause_download", { id }),
  cancelDownload: (id) => invoke("cancel_download", { id }),
  activateModel: (id) => invoke("activate_model", { id }),
  removeModel: (id) => invoke("remove_model", { id }),
  addLocalModel: () => invoke<Model | null>("add_local_model"),
  engine: () => invoke<EngineStatus>("engine"),

  apps: () => invoke<AppEntry[]>("apps"),
  setAppRule: (bundleId, rule) => invoke("set_app_rule", { bundleId, rule }),

  history: () => invoke<HistoryItem[]>("history"),
  clearHistory: () => invoke("clear_history"),

  memory: () => invoke<Memory>("memory"),
  saveMemory: (memory) => invoke<Memory>("save_memory", { memory }),
  routines: () => invoke<Routine[]>("routines"),
  saveRoutine: (id, name, schedule) => invoke<Routine>("save_routine", { id, name, schedule }),
  removeRoutine: (id) => invoke("remove_routine", { id }),
  restoreRoutine: (id) => invoke<Routine>("restore_routine", { id }),

  speechLanguages: () => invoke<SpeechLanguage[]>("speech_languages"),
  moment: (moment) => invoke("moment", { moment }),

  settings: () => invoke<Settings>("settings"),
  saveSettings: (patch) => invoke<Settings>("save_settings", { patch }),
  version: () => invoke<string>("version"),

  notch: () => invoke<Notch | null>("notch"),
  resizeCompanion: (width, height) => invoke("resize_companion", { width, height }),
  showMainWindow: (page) => invoke("show_main_window", { page }),
  finishOnboarding: () => invoke("finish_onboarding"),
  prepareFlight: () => invoke("prepare_flight"),
  fly: (leap) => invoke<Way | null>("fly", { leap }),
  flightIs: (state) => invoke("flight_is", { state }),
  endFlight: (fades = false) => invoke("end_flight", { fades }),
  welcome: () => invoke("welcome"),
  openStorage: () => invoke("open_storage"),
  openLicences: () => invoke("open_licences"),
  restart: () => invoke("restart"),
  uninstall: () => invoke("uninstall"),
};
