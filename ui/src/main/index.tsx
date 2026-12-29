import { useEffect, useRef, useState } from "react";
import type { MainProps } from "../window.tsx";
import { spoken } from "../shared/controls/shortcut.ts";
import { bridge, type Page, type Phase } from "../shared/index.ts";
import { type TipPhase } from "../shared/tip/index.ts";
import { TipView } from "../shared/tip/react.tsx";
import { Activity } from "./activity.tsx";
import { Apps } from "./apps.tsx";
import { useAgent, useEngine, useSettings } from "./data.ts";
import { Models } from "./models.tsx";
import { SettingsPage } from "./settings.tsx";
import "./main.css";

// Helpers for looking at the page in a browser. Never part of the app.
if (import.meta.env.DEV) await import("./dev.ts");

const PAGES: Record<Page, string> = { activity: "Activity", apps: "Apps", models: "Models", settings: "Settings" };
const NAMES = Object.keys(PAGES) as Page[];

/** Rust opens a new window on a page by its name in the address: index.html#models. */
const fromHash = (): Page => NAMES.find((n) => location.hash === `#${n}`) ?? "activity";

export default function Main({ onRestart }: MainProps) {
  const [page, setPage] = useState(fromHash);
  const settings = useSettings();
  const content = useRef<HTMLElement>(null);
  const first = useRef(true);

  useEffect(() => {
    const change = (): void => setPage(fromHash());
    addEventListener("hashchange", change);
    const off = bridge.onPage((next) => { location.hash = next; });
    return () => { removeEventListener("hashchange", change); off(); };
  }, []);
  useEffect(() => {
    if (first.current) { first.current = false; return; }
    if (content.current) content.current.scrollTop = 0;
  }, [page]);

  const shortcut = settings.settings?.shortcut ?? "";
  return (
    <div className="home">
      <div className="home-drag" data-tauri-drag-region="" />
      <aside className="side">
        <nav aria-label="Pages">
          <ul>
            {NAMES.map((name) => (
              <li key={name}><a tabIndex={0} href={`#${name}`} aria-current={page === name ? "page" : undefined}>{PAGES[name]}</a></li>
            ))}
          </ul>
        </nav>
        <Resident shortcut={shortcut} />
      </aside>
      <main ref={content} className="page" key={page} tabIndex={-1}>
        <div className="page-column">
          {page === "activity" && <Activity shortcut={shortcut} keeps={settings.settings?.keep_history ?? true} />}
          {page === "apps" && <Apps />}
          {page === "models" && <Models />}
          {page === "settings" && <SettingsPage handle={settings} onRestart={onRestart} />}
        </div>
      </main>
    </div>
  );
}

const STATUS: Record<Exclude<Phase, "resting" | "listening">, [string, string]> = {
  thinking: ["Thinking", "Working out the next step."],
  driving: ["Out working", "Press Esc twice to stop."],
  asking: ["Waiting for you", "The question is at the top of the screen."],
  yielded: ["You have the mouse", "Tip let go."],
  done: ["Done", "The result is at the top of the screen."],
  stuck: ["Stuck", "What to do is at the top of the screen."],
};

/** Tip at the foot of the sidebar. Asleep only when the microphone is truly off. */
function Resident({ shortcut }: { shortcut: string }) {
  const agent = useAgent();
  const engine = useEngine();
  const { phase } = agent;
  const resting = phase === "resting";
  const asleep = resting && !agent.microphone;
  const pose: TipPhase = asleep ? "asleep" : phase === "done" && !agent.finished?.verified ? "resting" : phase;
  const [title, words] = phase === "listening" ? ["Listening", agent.microphone ? "The microphone is on." : "The microphone is about to open."]
    : phase !== "resting" ? STATUS[phase]
    : engine?.state === "failed" ? ["Can’t work right now", "The model did not start. Look under Models."]
    : engine?.state === "no_model" ? ["Asleep", "There is no model yet. Look under Models."]
    : agent.microphone ? ["Awake", "The microphone is on."]
    : ["Asleep", shortcut ? `The microphone is off. Press ${spoken(shortcut)} to wake Tip.` : "The microphone is off."];
  return (
    <div className="resident">
      {/* While Tip is out on the desktop its place stays empty. */}
      <div className="resident-tip" data-out={phase === "driving" || undefined}><TipView size={120} phase={pose} /></div>
      <div role="status"><p className="resident-title">{title}</p><p className="resident-words">{words}</p></div>
    </div>
  );
}
