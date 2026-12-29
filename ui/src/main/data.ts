import { useCallback, useEffect, useRef, useState } from "react";
import { reduce, START, type State } from "../companion/state.ts";
import { t } from "../shared/words.ts";
import { bridge, type DownloadProgress, type EngineStatus, type Model, type Permissions, type Settings } from "../shared/index.ts";
import { type Settling, settling } from "./settling.ts";

/** Rust answers a failure with a plain sentence. Anything else is not for the person. */
export const sentence = (cause: unknown): string => (typeof cause === "string" ? cause : "");

export interface Loaded<T> {
  value: T | null;
  /** True when loading takes long enough to be worth mentioning. */
  slow: boolean;
  failed: boolean;
  reload: () => void;
  /** Changes what is shown right away, before Rust has answered. */
  set: (change: (value: T) => T) => void;
}

/** Loads once, and again on reload. What was there stays visible meanwhile. */
export function useLoaded<T>(load: () => Promise<T>): Loaded<T> {
  const [value, setValue] = useState<T | null>(null);
  const [failed, setFailed] = useState(false);
  const [slow, setSlow] = useState(false);
  const [turn, setTurn] = useState(0);
  const loader = useRef(load);
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => current && setSlow(true), 250);
    loader.current().then(
      (next) => { if (current) { setValue(next); setFailed(false); } },
      () => { if (current) setFailed(true); },
    ).finally(() => {
      clearTimeout(timer);
      if (current) setSlow(false);
    });
    return () => { current = false; clearTimeout(timer); };
  }, [turn]);
  const reload = useCallback(() => { setFailed(false); setTurn((n) => n + 1); }, []);
  const set = useCallback((change: (value: T) => T) => setValue((old) => (old === null ? old : change(old))), []);
  return { value, slow, failed, reload, set };
}

/** Follows the live state and checks again whenever the person comes back from System Settings. */
export function usePermissions(): Permissions | null {
  const [value, setValue] = useState<Permissions | null>(null);
  useEffect(() => {
    let open = true;
    const check = (): void => void bridge.permissions().then((p) => { if (open) setValue(p); }, () => {});
    check();
    const off = bridge.onPermissions(setValue);
    addEventListener("focus", check);
    return () => { open = false; off(); removeEventListener("focus", check); };
  }, []);
  return value;
}

export interface Models {
  models: Model[] | null;
  progress: ReadonlyMap<string, DownloadProgress>;
  slow: boolean;
  failed: boolean;
  reload: () => void;
  /** What went wrong with the last thing the person asked for. */
  error: string | null;
  run: (action: () => Promise<unknown>, error: string) => Promise<boolean>;
}

/** The catalogue with live download progress folded in. */
export function useModels(): Models {
  const { value, slow, failed, reload, set } = useLoaded(() => bridge.models());
  const [progress, setProgress] = useState<ReadonlyMap<string, DownloadProgress>>(new Map());
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const states = new Map<string, Model["state"]>();
    const off = bridge.onDownload((next) => {
      setProgress((old) => {
        const before = old.get(next.id);
        // The rate jumps about from one report to the next. A person reads a steady one.
        const rate = before && before.bytes_per_second > 0 && next.bytes_per_second > 0 ? before.bytes_per_second * 0.85 + next.bytes_per_second * 0.15 : next.bytes_per_second;
        return new Map(old).set(next.id, { ...next, bytes_per_second: rate });
      });
      if (states.get(next.id) !== next.state) {
        states.set(next.id, next.state);
        set((models) => models.map((m) => (m.id === next.id ? { ...m, state: next.state } : m)));
        reload();
      }
    });
    const offEngine = bridge.onEngine(reload);
    return () => { off(); offEngine(); };
  }, [reload, set]);
  const run = useCallback(async (action: () => Promise<unknown>, message: string) => {
    setError(null);
    try {
      await action();
      return true;
    } catch (cause) {
      setError(sentence(cause) || message);
      return false;
    } finally {
      reload();
    }
  }, [reload]);
  return { models: value, progress, slow, failed, reload, error, run };
}

export function useEngine(): EngineStatus | null {
  const [value, setValue] = useState<EngineStatus | null>(null);
  useEffect(() => bridge.onEngine(setValue), []);
  return value;
}

/** How Tip gets what he needs, in words for the person. */
export function useSettling(): { state: Settling | null; error: string | null; act: (action: NonNullable<Settling["action"]>) => void } {
  const { models, progress, error, run } = useModels();
  const engine = useEngine();
  const { value: mac, reload } = useLoaded(() => bridge.hardware());
  const state = settling({ models, progress, engine, mac });
  // Room on the disk changes while the person makes some.
  useEffect(() => {
    addEventListener("focus", reload);
    return () => removeEventListener("focus", reload);
  }, [reload]);
  const act = ({ does, id }: NonNullable<Settling["action"]>): void => {
    reload();
    void run(() => (does === "fetch" ? bridge.downloadModel(id) : bridge.activateModel(id)), t("That did not work. Try again in a moment."));
  };
  return { state, error, act };
}

/** What the agent is doing, folded from its events exactly as the companion does it. */
export function useAgent(): State {
  const [state, setState] = useState(START);
  useEffect(() => bridge.onEvent((event) => setState((old) => reduce(old, event))), []);
  return state;
}

export interface SettingsHandle {
  settings: Settings | null;
  slow: boolean;
  failed: boolean;
  reload: () => void;
  /** Resolves to null, or puts the old value back and resolves to what went wrong. That may be empty. */
  save: (patch: Partial<Settings>) => Promise<string | null>;
}

export function useSettings(): SettingsHandle {
  const { value, slow, failed, reload, set } = useLoaded(() => bridge.settings());
  // The other window, the menu and macOS can change them, too.
  useEffect(() => bridge.onSettings((next) => set(() => next)), [set]);
  const save = useCallback(async (patch: Partial<Settings>) => {
    let before: Settings | null = null;
    set((old) => { before = old; return { ...old, ...patch }; });
    try {
      const saved = await bridge.saveSettings(patch);
      set(() => saved);
      return null;
    } catch (cause) {
      set((now) => before ?? now);
      reload();
      return sentence(cause);
    }
  }, [reload, set]);
  return { settings: value, slow, failed, reload, save };
}
