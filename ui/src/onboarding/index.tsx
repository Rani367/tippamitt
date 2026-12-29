import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { OnboardingProps } from "../window.tsx";
import { useLoaded, useModels, usePermissions } from "../main/data.ts";
import { share, shortWords } from "../main/format.ts";
import { bridge, type Notch, type Settings } from "../shared/index.ts";
import { Button } from "../shared/controls/index.tsx";
import { type Act, Climb, clampStop } from "./climb.ts";
import { MittMark } from "./guide.tsx";
import { allowed, KINDS } from "./permission.ts";
import { Practice } from "./practice.tsx";
import { Bar, Foot, Hello, Home, missing, ModelStop, Permission, Stays } from "./stops.tsx";
import { GAP, scenery, STOPS } from "./tree.ts";
import "./onboarding.css";

// Helpers for looking at the page in a browser. Never part of the app.
const asked = import.meta.env.DEV ? (await import("../main/dev.ts")).query.get("stop") : null;

const NAMES = ["Start", "Stays here", "Model", "Microphone", "Screen", "Apps", "Say hello", "Try it", "Home"] as const;
const MODEL = 2;
const HELLO = 6;
const LAST = STOPS - 1;

const ACTS: readonly Act[] = [
  { phase: "resting" }, { phase: "resting" }, { phase: "resting" },
  { phase: "resting", holds: "microphone" }, { phase: "resting", holds: "screen" }, { phase: "resting", holds: "key" },
  { phase: "resting" }, { phase: "resting" }, { phase: "resting" },
];

const drawn = scenery();
const html = (markup: string): { __html: string } => ({ __html: markup });

export default function Onboarding({ onDone }: OnboardingProps) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [notch, setNotch] = useState<Notch | null>(null);
  useEffect(() => {
    void Promise.all([bridge.settings(), bridge.notch().catch(() => null)]).then(([s, n]) => { setNotch(n); setSettings(s); }, onDone);
    // The window only opens the tour after it has read the settings once.
  }, []);
  return settings ? <Tree settings={settings} notch={notch} onDone={onDone} /> : null;
}

function Tree({ settings, notch, onDone }: { settings: Settings; notch: Notch | null; onDone: () => void }) {
  const [stop, setStop] = useState(() => clampStop(asked === null ? settings.onboarding_step : Number(asked)));
  /** The stop the camera is leaving. Its words stay until they are out of sight. */
  const [from, setFrom] = useState<number | null>(null);
  const [climb, setClimb] = useState<Climb | null>(null);
  const [leaving, setLeaving] = useState(false);
  const [unsaved, setUnsaved] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const over = useRef<HTMLDivElement>(null);
  const sections = useRef(new Map<number, HTMLElement>());
  const start = useRef(stop);
  const moved = useRef(false);

  const everything = useModels();
  // The tour is about the model that thinks. The ones for listening are optional, and are offered under Models.
  const models = useMemo(() => ({ ...everything, models: everything.models?.filter((m) => m.kind === "agent") ?? null }), [everything]);
  const machine = useLoaded(() => bridge.hardware());
  const permissions = usePermissions();

  useLayoutEffect(() => {
    const made = new Climb(root.current!, start.current);
    made.onArrive = () => setFrom(null);
    setClimb(made);
    return () => made.destroy();
  }, []);

  const go = useCallback((to: number): void => {
    const next = clampStop(to);
    setStop((now) => {
      if (next === now) return now;
      setFrom(now);
      return next;
    });
  }, []);
  const next = useCallback(() => go(stop + 1), [go, stop]);

  const live = permissions && stop >= 3 && stop <= 5 && allowed(permissions[KINDS[stop - 3]!]);
  useEffect(() => {
    if (!climb) return;
    start.current = stop;
    climb.act(live ? { phase: "done" } : ACTS[stop]!);
  }, [climb, stop, live]);
  useEffect(() => {
    if (!climb || climb.stop === stop) return;
    moved.current = true;
    climb.goTo(stop);
    void bridge.saveSettings({ onboarding_step: stop }).catch(() => {});
    sections.current.get(stop)?.querySelector("h1")?.focus({ preventScroll: true });
  }, [climb, stop]);

  // Words that do not fit scroll. The buttons below them must not scroll out of sight.
  useEffect(() => {
    const column = sections.current.get(stop)?.firstElementChild;
    if (!column) return;
    const look = (): void => void column.toggleAttribute("data-more", column.scrollHeight > column.clientHeight + 2);
    const sizes = new ResizeObserver(look);
    const watch = (): void => {
      sizes.disconnect();
      for (const el of [column, ...column.children]) sizes.observe(el);
    };
    const parts = new MutationObserver(watch);
    parts.observe(column, { childList: true });
    watch();
    return () => { sizes.disconnect(); parts.disconnect(); };
  }, [stop, climb]);

  // Tip introduces itself once, when the window opens at the foot of the tree.
  useEffect(() => {
    if (!climb || climb.stop !== 0) return;
    const timer = setTimeout(() => { if (climb.stop === 0) void climb.tip.play("wave", { times: 2, side: "left" }); }, 500);
    return () => clearTimeout(timer);
  }, [climb]);

  // The store in the trunk holds one acorn for every tenth of the download that is really here.
  const coming = models.models?.find((m) => ["downloading", "paused", "queued", "checking", "failed"].includes(m.state)) ?? models.models?.find((m) => m.state === "ready");
  const progress = coming && models.progress.get(coming.id);
  const part = coming?.state === "ready" || coming?.state === "checking" ? 1 : progress ? share(progress) : 0;
  const acorns = Math.floor(part * 10);
  useEffect(() => {
    root.current?.querySelectorAll(".acorn-store").forEach((el, i) => el.classList.toggle("is-in", i < acorns));
  }, [acorns]);

  // From "Say hello" on, whatever is said is practice, and the real panel stays closed.
  const practising = stop >= HELLO && !leaving;
  useEffect(() => {
    if (!practising) return;
    void bridge.send({ type: "practice", on: true }).catch(() => {});
    return () => void bridge.send({ type: "practice", on: false }).catch(() => {});
  }, [practising]);

  const finish = async (leap: boolean): Promise<void> => {
    setLeaving(true);
    setUnsaved(false);
    try {
      if (leap) await climb?.leave();
      await bridge.finishOnboarding();
      onDone();
    } catch {
      setLeaving(false);
      setUnsaved(true);
      climb?.act({ phase: "resting" });
      void climb?.tip.play("leap", { to: null, duration: 500 });
    }
  };

  const panel = (index: number) => {
    const current = index === stop && !leaving;
    switch (index) {
      case 0: return <Foot onNext={next} />;
      case 1: return <Stays models={models} onNext={next} />;
      case 2: return <ModelStop models={models} machine={machine} onNext={next} />;
      case 3: case 4: case 5: return <Permission kind={KINDS[index - 3]!} permissions={permissions} current={current} onNext={() => go(index + 1)} />;
      case 6: return climb && <Hello climb={climb} microphone={permissions ? allowed(permissions.microphone) : false} current={current} onNext={next} />;
      case 7: return climb && <><h1 tabIndex={-1}>Try it with me</h1><Practice climb={climb} over={over} onNext={next} /></>;
      default: return <Home shortcut={settings.shortcut} notch={notch !== null} left={missing(models.models, permissions, machine.value?.supported ?? true)} current={current} onGo={go} onFinish={() => void finish(true)} />;
    }
  };

  const shown = from === null ? [stop] : [from, stop];
  const busy = coming && coming.state !== "ready" ? coming : null;
  return (
    <div ref={root} className="climb" data-leaving={leaving || undefined}>
      <div className="climb-layer" data-pace="sky" dangerouslySetInnerHTML={html(drawn.sky)} />
      <div className="climb-layer" data-pace="wood" dangerouslySetInnerHTML={html(drawn.wood)} />
      <div className="climb-layer" data-pace="tree" dangerouslySetInnerHTML={html(drawn.tree)} />
      <main className="climb-words" data-pace="tree">
        {shown.map((index) => (
          <section key={index} ref={(el) => { if (el) sections.current.set(index, el); else sections.current.delete(index); }} className={`stop stop-${index}`} data-gone={index !== stop || undefined} data-coming={from !== null && from > index ? "below" : undefined} inert={index !== stop || leaving} aria-label={NAMES[index]} style={{ top: `calc(${-index * GAP}px - var(--half, 50vh))` }}>
            <div className="stop-column">{panel(index)}</div>
          </section>
        ))}
      </main>
      <div className="climb-tip" />
      <div className="climb-layer" data-pace="near" dangerouslySetInnerHTML={html(drawn.near)} />
      <div ref={over} className="climb-over" />
      <div className="climb-drag" data-tauri-drag-region="" />

      <nav className="trail" aria-label="The climb" inert={leaving}>
        <ol>
          {NAMES.map((name, i) => (
            <li key={name}>
              <button tabIndex={0} type="button" aria-current={i === stop ? "step" : undefined} data-behind={i < stop || undefined} onClick={() => go(i)}>
                <span>{name}</span>{i === stop ? <MittMark /> : <i />}
              </button>
            </li>
          ))}
        </ol>
      </nav>

      <footer className="climb-foot" inert={leaving}>
        <div className="climb-steps">
          <Button disabled={stop === 0} onClick={() => go(stop - 1)}>Back</Button>
          <Button disabled={stop === LAST} onClick={next}>Skip this</Button>
          <Button kind="plain" onClick={() => void finish(false)}>Leave the tour</Button>
        </div>
        {unsaved && <p role="alert">The tour could not be closed. Try again.</p>}
        {busy && stop !== MODEL && !unsaved && (
          <div className="climb-download">
            <Bar value={part} label={`Download of ${busy.name}`} />
            <p><button tabIndex={0} type="button" className="link" onClick={() => go(MODEL)}>{busy.name}</button> <span>{shortWords(busy, progress)}</span></p>
          </div>
        )}
      </footer>
      <p className="sr-only" role="status">{coming?.state === "ready" && moved.current ? `${coming.name} is ready.` : ""}</p>
    </div>
  );
}
