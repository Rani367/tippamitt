import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import type { MainProps } from "../window.tsx";
import type { State } from "../companion/state.ts";
import { Button } from "../shared/controls/index.tsx";
import { spoken } from "../shared/controls/shortcut.ts";
import { forestStill, view } from "../shared/forest/index.ts";
import { bridge, type Page, type PermissionKind } from "../shared/index.ts";
import { Mitt } from "../shared/mitt.tsx";
import { onTongue, t, tongue } from "../shared/words.ts";
import type { TipPhase } from "../shared/tip/index.ts";
import { Activity } from "./activity.tsx";
import { Apps } from "./apps.tsx";
import { Climb } from "../onboarding/climb.ts";
import { allowed } from "../onboarding/permission.ts";
import { useSettle } from "../onboarding/settle.ts";
import { About } from "./about.tsx";
import { useAgent, useEngine, usePermissions, useSettings } from "./data.ts";
import { locked, settling, type Settling } from "./settling.ts";
import { MemoryPage } from "./memory.tsx";
import { Routines } from "./routines.tsx";
import { SettingsPage } from "./settings.tsx";
import "../onboarding/tree.css";
import "./main.css";

// Helpers for looking at the page in a browser. Never part of the app.
if (import.meta.env.DEV) await import("./dev.ts");

type Tab = Exclude<Page, "about" | "support">;
/** From the top of the tree to its roots. */
const pages = (): Record<Tab, string> => ({ activity: t("Activity"), routines: t("Routines"), apps: t("Apps"), memory: t("Memory"), settings: t("Settings") });
const NAMES = Object.keys(pages()) as Tab[];
/** Where each page is, as stops of the climb: the hollow where the tour ends, two boughs, the store with the acorns, and the ground. */
const STOPS: Record<Tab, number> = { activity: 5, routines: 4, apps: 3, memory: 1, settings: 0 };
/** The hollow, as a place of the forest. */
const HOLLOW = 6;
/** The app is used every day, so the picture moves less than in the tour, and nothing of it can be heard. */
const MANNERS = { stances: { [STOPS.memory]: { prop: "acorn" as const } }, tell: () => {}, sway: 0.4 };
/** As many as the store in the trunk holds. */
const STORE = 10;

/** Rust opens a new window on a page by its name in the address: index.html#settings. */
const fromHash = (): Page => ([...NAMES, "about", "support"] as const).find((n) => location.hash === `#${n}`) ?? "activity";
/** The box about Tippamitt lies over Settings. */
const tabOf = (page: Page): Tab => (page === "about" || page === "support" ? "settings" : page);

export default function Main({ greets, behind = false, onRestart }: MainProps) {
  const [place, setPlace] = useState(fromHash);
  const page = tabOf(place);
  const settings = useSettings();
  const agent = useAgent();
  // Every word on the page is looked up while it is drawn, so a new language needs nothing but a new drawing.
  useSyncExternalStore(onTongue, tongue);
  const root = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLElement>(null);
  const [climb, setClimb] = useState<Climb | null>(null);
  /** One acorn in the store for each thing that Tip was told. */
  const [notes, setNotes] = useState(0);
  /** The page that was open before this one, which says from where the new one comes. */
  const [now, setNow] = useState({ page, before: page });
  if (now.page !== page) setNow({ page, before: now.page });

  useEffect(() => {
    const change = (): void => setPlace(fromHash());
    addEventListener("hashchange", change);
    const off = bridge.onPage((next) => { location.hash = next; });
    return () => { removeEventListener("hashchange", change); off(); };
  }, []);
  useEffect(() => void bridge.memory().then((m) => setNotes(m.notes.length), () => {}), []);

  // The page has one drawing context. While the tour has it, its last picture stands here as a still one.
  const starts = useRef(page);
  starts.current = page;
  useLayoutEffect(() => {
    if (behind) return;
    const made = new Climb(root.current!, STOPS[starts.current], { ...MANNERS, words: () => content.current?.getBoundingClientRect().right ?? 0 });
    setClimb(made);
    return () => { setClimb(null); made.destroy(); };
  }, [behind]);
  useEffect(() => climb?.goTo(STOPS[page]), [climb, page]);
  useEffect(() => climb?.store(Math.min(STORE, notes)), [climb, notes]);

  const names = pages();
  const shortcut = settings.settings?.shortcut ?? "";
  const comes = STOPS[now.page] === STOPS[now.before] ? undefined : STOPS[now.page] > STOPS[now.before] ? "above" : "below";
  return (
    <div ref={root} className="home">
      <div className="climb-scene" aria-hidden="true">{behind && <Evening />}</div>
      <div className="home-mist" aria-hidden="true" />
      <Resident climb={climb} agent={agent} greets={greets} shortcut={shortcut} turnedOff={settings.settings?.microphone_off ?? false} />
      <main ref={content} className="page" key={page} tabIndex={-1} data-comes={comes}>
        <div className="page-column">
          {page === "activity" && <Activity shortcut={shortcut} keeps={settings.settings?.keep_history ?? true} />}
          {page === "routines" && <Routines busy={agent.phase !== "resting" && agent.phase !== "done" && agent.phase !== "stuck"} />}
          {page === "memory" && <MemoryPage onNotes={setNotes} />}
          {page === "apps" && <Apps />}
          {page === "settings" && <SettingsPage handle={settings} onRestart={() => { location.hash = "activity"; onRestart(); }} onAbout={(details) => setPlace(details ? "support" : "about")} />}
        </div>
      </main>
      <nav className="ways" aria-label={t("Pages")}>
        <ul>
          {NAMES.map((name) => (
            <li key={name}><a tabIndex={0} href={`#${name}`} aria-current={page === name ? "page" : undefined}><span>{names[name]}</span>{page === name ? <Mitt /> : <i />}</a></li>
          ))}
        </ul>
      </nav>
      <div className="home-drag" data-tauri-drag-region="" />
      <About open={place === "about" || place === "support"} details={place === "support"} onClose={() => { location.hash = "settings"; setPlace("settings"); }} />
    </div>
  );
}

/** The hollow without Tip, exactly as the tour leaves it. */
function Evening() {
  const [isDark, setDark] = useState(() => matchMedia("(prefers-color-scheme: dark)").matches);
  useEffect(() => {
    const dark = matchMedia("(prefers-color-scheme: dark)"), change = (): void => setDark(dark.matches);
    dark.addEventListener("change", change);
    return () => dark.removeEventListener("change", change);
  }, []);
  return <img src={forestStill(HOLLOW, isDark ? "dusk" : "morning")} alt="" draggable={false} style={{ objectPosition: `${(view(HOLLOW, 1.5).tree * 100).toFixed(1)}% 50%` }} />;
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
 * Tip in his tree, and a sign that says how he is. Asleep only when the microphone is truly off.
 */
function Resident({ climb, agent, greets, shortcut, turnedOff }: { climb: Climb | null; agent: State; greets: boolean; shortcut: string; turnedOff: boolean }) {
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
  /** While he is out on the desktop his place stays empty, and when he has just come home to the notch there is only one of him. */
  const isOut = phase === "driving" || agent.yourTurn !== null || isUp;
  useEffect(() => climb?.show(!isOut), [climb, isOut]);
  useEffect(() => climb?.act({ phase: pose }), [climb, pose]);
  // What Tip lacks only shows while there is nothing else to say.
  const needs = resting && !agent.microphone ? (locked(permissions) ?? settling(settle.now, engine)) : null;
  const help = ({ does }: NonNullable<Settling["action"]>): void => {
    if (does === "storage") void bridge.openStorage().catch(() => {});
    else if (does === "control" || does === "screen" || does === "microphone") void turnOn(does, permissions?.[does] === "unknown").catch(() => {});
    else settle[does]();
  };
  const [title, words] = isUp ? [t("Home"), t("Look at the top of the screen.")] : needs ? [needs.title, needs.words] : status(agent, shortcut, isOff);
  return (
    <>
      <div className="climb-tip" />
      <div className="resident" data-out={isOut || undefined}>
        <div role="status"><p className="resident-title">{title}</p><p className="resident-words"><bdi>{words}</bdi></p></div>
        {needs?.share != null && <div className="bar" role="progressbar" aria-label={needs.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(needs.share * 100)}><i style={{ transform: `scaleX(${needs.share})` }} /></div>}
        {needs && settle.failed && <p className="problem" role="alert">{t("That did not work. Try again in a moment.")}</p>}
        {needs?.action && <Button kind="primary" onClick={() => help(needs.action!)}>{needs.action.label}</Button>}
      </div>
    </>
  );
}
