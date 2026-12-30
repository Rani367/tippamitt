import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { MainProps } from "../window.tsx";
import type { State } from "../companion/state.ts";
import { Button } from "../shared/controls/index.tsx";
import { spoken } from "../shared/controls/shortcut.ts";
import { bridge, type Page, type PermissionKind } from "../shared/index.ts";
import { onTongue, t, tongue } from "../shared/words.ts";
import type { TipPhase } from "../shared/tip/index.ts";
import { TipView } from "../shared/tip/react.tsx";
import { Activity } from "./activity.tsx";
import { Apps } from "./apps.tsx";
import { allowed } from "../onboarding/permission.ts";
import { useSettle } from "../onboarding/settle.ts";
import { About } from "./about.tsx";
import { useAgent, useEngine, usePermissions, useSettings } from "./data.ts";
import { locked, settling, type Settling } from "./settling.ts";
import { MemoryPage } from "./memory.tsx";
import { Routines } from "./routines.tsx";
import { SettingsPage } from "./settings.tsx";
import "./main.css";

// Helpers for looking at the page in a browser. Never part of the app.
if (import.meta.env.DEV) await import("./dev.ts");

type Tab = Exclude<Page, "about" | "support">;
const pages = (): Record<Tab, string> => ({ activity: t("Activity"), routines: t("Routines"), memory: t("Memory"), apps: t("Apps"), settings: t("Settings") });
const NAMES = Object.keys(pages()) as Tab[];

/** Rust opens a new window on a page by its name in the address: index.html#settings. */
const fromHash = (): Page => ([...NAMES, "about", "support"] as const).find((n) => location.hash === `#${n}`) ?? "activity";
/** The box about Tippamitt lies over Settings. */
const tabOf = (page: Page): Tab => (page === "about" || page === "support" ? "settings" : page);

export default function Main({ greets, onRestart }: MainProps) {
  const [place, setPlace] = useState(fromHash);
  const page = tabOf(place);
  const settings = useSettings();
  const agent = useAgent();
  // Every word on the page is looked up while it is drawn, so a new language needs nothing but a new drawing.
  useSyncExternalStore(onTongue, tongue);
  const content = useRef<HTMLElement>(null);
  const first = useRef(true);

  useEffect(() => {
    const change = (): void => setPlace(fromHash());
    addEventListener("hashchange", change);
    const off = bridge.onPage((next) => { location.hash = next; });
    return () => { removeEventListener("hashchange", change); off(); };
  }, []);
  useEffect(() => {
    if (first.current) { first.current = false; return; }
    if (content.current) content.current.scrollTop = 0;
  }, [page]);

  const names = pages();
  const shortcut = settings.settings?.shortcut ?? "";
  return (
    <div className="home">
      <div className="home-drag" data-tauri-drag-region="" />
      <aside className="side">
        <nav aria-label={t("Pages")}>
          <ul>
            {NAMES.map((name) => (
              <li key={name}><a tabIndex={0} href={`#${name}`} aria-current={page === name ? "page" : undefined}>{names[name]}</a></li>
            ))}
          </ul>
        </nav>
        <Resident agent={agent} greets={greets} shortcut={shortcut} turnedOff={settings.settings?.microphone_off ?? false} />
      </aside>
      <main ref={content} className="page" key={page} tabIndex={-1}>
        <div className="page-column">
          {page === "activity" && <Activity shortcut={shortcut} keeps={settings.settings?.keep_history ?? true} />}
          {page === "routines" && <Routines busy={agent.phase !== "resting" && agent.phase !== "done" && agent.phase !== "stuck"} />}
          {page === "memory" && <MemoryPage />}
          {page === "apps" && <Apps />}
          {page === "settings" && <SettingsPage handle={settings} onRestart={onRestart} onAbout={(details) => setPlace(details ? "support" : "about")} />}
        </div>
      </main>
      <About open={place === "about" || place === "support"} details={place === "support"} onClose={() => { location.hash = "settings"; setPlace("settings"); }} />
    </div>
  );
}

/** macOS asks once by itself. After that, and always for control, the way leads through System Settings. */
async function turnOn(kind: PermissionKind, isNew: boolean): Promise<void> {
  if (isNew) await bridge.requestPermission(kind);
  if (!isNew || kind === "control") await bridge.openPermissionSettings(kind);
}

/** What Tip is doing, in two short lines. */
function status(agent: State, shortcut: string, isOff: boolean): [string, string] {
  switch (agent.phase) {
    case "listening": if (isOff) return [t("Reading along"), t("Write at the top of the screen.")];
      return [t("Listening"), agent.microphone ? t("The microphone is on.") : t("One moment")];
    case "thinking": return [t("Thinking"), t("Working out the next step.")];
    case "driving": return [t("Out working"), t("Press Esc twice to stop.")];
    case "asking": return [t("Waiting for you"), t("Look at the top of the screen.")];
    case "yielded":
      if (agent.learning) return [t("Watching you"), t("Tell Tip “that’s it” when you’re done.")];
      if (agent.yourTurn) return [t("Showing you how"), t("Do the step, and Tip goes on.")];
      return [t("Paused"), t("Tip carries on when you want.")];
    case "done": return [t("Done"), t("Look at the top of the screen.")];
    case "stuck": return [t("Stuck"), t("Look at the top of the screen.")];
    case "resting": {
      const waits = agent.waits.at(-1);
      if (waits) return [t("On the lookout"), waits.words];
      if (agent.microphone) return [t("Awake"), t("The microphone is on.")];
      return [t("Asleep"), shortcut ? t("Press {keys} to wake Tip.", { keys: spoken(shortcut) }) : t("The microphone is off.")];
    }
  }
}

/** If he has not looked out of the notch by then, he is not going to, in milliseconds. */
const GREETS = 3000;
/**
 * Tip at the foot of the sidebar. Asleep only when the microphone is truly off.
 */
function Resident({ agent, greets, shortcut, turnedOff }: { agent: State; greets: boolean; shortcut: string; turnedOff: boolean }) {
  const settle = useSettle(), engine = useEngine(), permissions = usePermissions();
  const { phase } = agent;
  const resting = phase === "resting";
  // He has just come home to the notch and is about to look out of it. Until he has said hello there he is not here, not for a moment.
  const [isUp, setUp] = useState(greets), looksOut = useRef(false);
  useEffect(() => {
    if (!isUp) return;
    if (phase === "done") { looksOut.current = true; return; }
    if (looksOut.current || !resting) return setUp(false);
    const timer = setTimeout(() => setUp(false), GREETS);
    return () => clearTimeout(timer);
  }, [isUp, phase, resting]);
  const isOff = turnedOff || (permissions !== null && !allowed(permissions.microphone));
  const asleep = resting && !agent.microphone && agent.waits.length === 0;
  const slept = useRef(asleep);
  useEffect(() => {
    // Only once he curls up, and not for whoever opens the window while he sleeps.
    if (slept.current === asleep) return;
    slept.current = asleep;
    if (!asleep) return;
    const timer = setTimeout(() => { if (!document.hidden) void bridge.moment({ type: "asleep" }).catch(() => {}); }, 1000);
    return () => clearTimeout(timer);
  }, [asleep]);
  const pose: TipPhase = asleep ? "asleep" : isOff && phase === "listening" ? "reading" : phase === "done" && !agent.finished?.verified ? "resting" : phase;
  // What Tip lacks only shows while there is nothing else to say.
  const needs = resting && !agent.microphone ? (locked(permissions) ?? settling(settle.now, engine)) : null;
  const help = ({ does }: NonNullable<Settling["action"]>): void => {
    if (does === "storage") void bridge.openStorage().catch(() => {});
    else if (does === "control" || does === "screen" || does === "microphone") void turnOn(does, permissions?.[does] === "unknown").catch(() => {});
    else settle[does]();
  };
  const [title, words] = isUp ? [t("Home"), t("Look at the top of the screen.")] : needs ? [needs.title, needs.words] : status(agent, shortcut, isOff);
  return (
    <div className="resident">
      {/* While Tip is out on the desktop its place stays empty, and when he has just come home to the notch there is only one of him. */}
      <div className="resident-tip" data-out={phase === "driving" || agent.yourTurn !== null || isUp || undefined}><TipView size={120} phase={pose} /></div>
      <div role="status"><p className="resident-title">{title}</p><p className="resident-words"><bdi>{words}</bdi></p></div>
      {needs?.share != null && <div className="bar" role="progressbar" aria-label={needs.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(needs.share * 100)}><i style={{ transform: `scaleX(${needs.share})` }} /></div>}
      {needs && settle.failed && <p className="problem" role="alert">{t("That did not work. Try again in a moment.")}</p>}
      {needs?.action && <Button kind="primary" onClick={() => help(needs.action!)}>{needs.action.label}</Button>}
    </div>
  );
}
