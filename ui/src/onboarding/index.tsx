import { type CSSProperties, type MouseEvent, useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import type { OnboardingProps } from "../window.tsx";
import { usePermissions } from "../main/data.ts";
import { PLACES } from "../shared/forest/index.ts";
import { bridge, type Notch, type Settings } from "../shared/index.ts";
import { Button } from "../shared/controls/index.tsx";
import { Mitt } from "../shared/mitt.tsx";
import { onTongue, t, tongue } from "../shared/words.ts";
import { Climb, clampStop } from "./climb.ts";
import { pause, WAVES, Wings } from "./home.ts";
import { type StopName, tell, TOUR } from "./moments.ts";
import { allowed } from "./permission.ts";
import { Practice } from "./practice.tsx";
import { acornsOf, useSettle } from "./settle.ts";
import { playTour } from "./sounds.ts";
import { Foot, Hello, Home, missing, PermissionStop, SettlingIn, SettlingSign } from "./stops.tsx";
import "./onboarding.css";

// Helpers for looking at the page in a browser. Never part of the app.
const asked = import.meta.env.DEV ? (await import("../main/dev.ts")).query.get("stop") : null;

const names = (): Record<StopName, string> => ({ start: t("Start"), settling: t("Settling in"), permissions: t("Your yes"), hello: t("Say hello"), try: t("Try it"), home: t("Home") });
const LAST = TOUR.length - 1;
/** The first picture and his hello come first, and then the layer for his flight, in milliseconds. */
const WINGS = 1500;
const at = (name: StopName): number => TOUR.indexOf(name);

export default function Onboarding({ onLeave, onHome, onDone }: OnboardingProps) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [notch, setNotch] = useState<Notch | null>(null);
  useEffect(() => {
    void Promise.all([bridge.settings(), bridge.notch().catch(() => null)]).then(([s, n]) => { setNotch(n); setSettings(s); }, onDone);
    // The window only opens the tour after it has read the settings once.
  }, []);
  return settings ? <Tree settings={settings} notch={notch} onLeave={onLeave} onHome={onHome} onDone={onDone} /> : null;
}

function Tree({ settings: first, notch, onLeave, onHome, onDone }: OnboardingProps & { settings: Settings; notch: Notch | null }) {
  // The microphone may be turned on or off on the way.
  const [settings, setSettings] = useState(first);
  useEffect(() => bridge.onSettings(setSettings), []);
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

  // Every word is looked up while it is drawn, so a new language needs nothing but a new drawing.
  useSyncExternalStore(onTongue, tongue);
  const called = names();
  // Before the climb, which tells where the tour begins.
  useLayoutEffect(playTour, []);

  const settling = useSettle();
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
  const isOff = settings.microphone_off || (permissions !== null && !allowed(permissions.microphone));
  const type = async (): Promise<void> => setSettings(await bridge.saveSettings({ microphone_off: true }));
  /** Where the person came from when something that was left out led them back down. From there the way goes back up to it. */
  const [errand, setErrand] = useState<{ at: number; back: number } | null>(null);
  const run = (name: StopName): void => { setErrand({ at: at(name), back: stop }); go(at(name)); };
  const onwards = (index: number): void => go(errand?.at === index ? errand.back : index + 1);
  useEffect(() => { if (errand && stop !== errand.at) setErrand(null); }, [errand, stop]);

  useEffect(() => {
    start.current = stop;
    // The permissions have something to hold up, and say so themselves.
    if (stop !== at("permissions")) climb?.act({ phase: "resting" });
  }, [climb, stop]);
  useEffect(() => {
    if (!climb || climb.stop === stop) return;
    climb.goTo(stop);
    void bridge.saveSettings({ onboarding_step: stop }).catch(() => {});
    const section = sections.current.get(stop);
    // Where the first thing to do is to type, the field has it already.
    if (!section?.contains(document.activeElement)) section?.querySelector("h1")?.focus({ preventScroll: true });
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
    const timer = setTimeout(() => {
      if (climb.stop !== 0) return;
      void climb.tip.play("wave", { times: 2, side: "left" });
      tell({ type: "hello" });
    }, 500);
    return () => clearTimeout(timer);
  }, [climb]);

  // The store in the trunk shows how far he is.
  const { now } = settling, acorns = acornsOf(now);
  useEffect(() => climb?.store(acorns), [climb, acorns]);

  const waited = useRef(false);
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    if (now.state === "coming") waited.current = true;
    if (now.state !== "here" || !waited.current) return;
    waited.current = false;
    setSettled(true);
    tell({ type: "settled" });
  }, [now.state]);

  // From "Say hello" on, whatever is said is practice, and the real panel stays closed.
  const practising = stop >= at("hello") && !leaving;
  useEffect(() => {
    if (!practising) return;
    void bridge.send({ type: "practice", on: true }).catch(() => {});
    return () => void bridge.send({ type: "practice", on: false }).catch(() => {});
  }, [practising]);

  // The layer on which he leaves the window is made once he has said hello, and goes with the tour, however he has left it.
  // Made at the last stops, it came too late for everybody who hurries, and he vanished at the edge of the window.
  const [wings] = useState(() => new Wings());
  useEffect(() => {
    if (!climb || climb.still) return;
    const timer = setTimeout(() => void wings.ready, WINGS);
    return () => clearTimeout(timer);
  }, [climb, wings]);
  useEffect(() => () => wings.fold(), [wings]);

  const skip = useRef<AbortController | null>(null);
  /** He is in the notch, and nothing goes on here any more. */
  const isHome = useRef(false);
  const finish = async (): Promise<void> => {
    if (skip.current) return;
    const { signal } = (skip.current = new AbortController());
    setUnsaved(false);
    try {
      // First, so that whoever closes the window on the way is not shown the tour again.
      await bridge.finishOnboarding();
    } catch {
      skip.current = null;
      return setUnsaved(true);
    }
    setLeaving(true);
    onLeave();
    if (climb && !climb.still) await wings.wait(signal);
    const left = (await climb?.leave(signal)) ?? 0;
    isHome.current = true;
    onHome();
    setTimeout(() => void bridge.welcome().catch(() => {}), left);
    // His tree stays until he has waved, so that nothing else moves meanwhile.
    await pause(left + WAVES, signal);
    onDone();
  };
  // Nobody has to watch him fly. And once he is home, whoever wants something of the window has it at once.
  useEffect(() => {
    if (!leaving) return;
    const key = (e: KeyboardEvent): void => {
      if (e.key !== "Escape" && !isHome.current) return;
      // Or a window in full screen would leave it. Everything else goes on to where it belongs, such as ⌘W to the menu.
      if (e.key === "Escape") e.preventDefault();
      skip.current?.abort();
    };
    const press = (): void => { if (isHome.current) skip.current?.abort(); };
    addEventListener("keydown", key);
    addEventListener("pointerdown", press);
    return () => { removeEventListener("keydown", key); removeEventListener("pointerdown", press); };
  }, [leaving]);

  // As in every Mac window, Return presses the main button, unless the focus is on something else.
  useEffect(() => {
    if (leaving) return;
    const key = (e: KeyboardEvent): void => {
      if (e.key !== "Enter" || e.repeat || e.defaultPrevented || e.isComposing || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
      const el = document.activeElement;
      if (el && el !== document.body && el.tagName !== "H1") return;
      sections.current.get(stop)?.querySelector<HTMLButtonElement>(".is-primary:not([aria-disabled])")?.click();
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [stop, leaving]);

  /** Many people double-click everything. The second click never presses something that has only just come under the pointer, and never marks the words there. */
  const pressed = useRef<{ button: Element; words: string | null } | null>(null);
  const press = (e: MouseEvent): void => {
    const button = (e.target as Element).closest("button"), last = pressed.current;
    if (!button) return;
    if (e.detail > 1 && last && (last.button !== button || last.words !== button.textContent)) {
      e.preventDefault();
      return e.stopPropagation();
    }
    pressed.current = { button, words: button.textContent };
    tell({ type: "button" });
  };

  const panel = (index: number) => {
    const current = index === stop && !leaving;
    switch (TOUR[index]!) {
      case "start": return <Foot onNext={() => onwards(index)} />;
      case "settling": return <SettlingIn settling={settling} onNext={() => onwards(index)} />;
      case "permissions": return <PermissionStop climb={climb} permissions={permissions} isOff={settings.microphone_off} onType={type} current={current} onNext={() => onwards(index)} />;
      case "hello": return climb && <Hello climb={climb} microphone={permissions !== null && !isOff} current={current} onNext={() => onwards(index)} />;
      case "try": return climb && <><h1 tabIndex={-1}>{t("Try it with me")}</h1><Practice climb={climb} over={over} current={current} onNext={() => onwards(index)} /></>;
      case "home": return <Home shortcut={settings.shortcut} before={settings.shortcut_before} handsFree={settings.hands_free} isOff={isOff} notch={notch !== null} settling={settling} keys={missing(permissions)} current={current} onGo={run} onFinish={() => void finish()} />;
    }
  };

  const shown = from === null ? [stop] : [from, stop];
  return (
    <div ref={root} className="climb" data-leaving={leaving || undefined} onClickCapture={press} onMouseDown={(e) => { if (e.detail > 1 && !(e.target as Element).closest("input")) e.preventDefault(); }} style={{ "--room": `var(--room-${stop}, 55vw)` } as CSSProperties}>
      <div className="climb-scene" aria-hidden="true" />
      <main className="climb-words">
        {shown.map((index) => (
          <section key={index} ref={(el) => { if (el) sections.current.set(index, el); else sections.current.delete(index); }} className={`stop stop-${index}`} data-gone={index !== stop || undefined} data-coming={from !== null && from > index ? "below" : undefined} inert={index !== stop || leaving} aria-label={called[TOUR[index]!]} style={{ top: `calc(${-PLACES[index]!} * var(--gap, 0px))`, "--room": `var(--room-${index}, 55vw)` } as CSSProperties}>
            <div className="stop-column">{panel(index)}</div>
          </section>
        ))}
      </main>
      <div className="climb-tip" />
      <div ref={over} className="climb-over" />
      <div className="climb-drag" data-tauri-drag-region="" />

      <footer className="climb-foot" inert={leaving}>
        <div className="climb-steps">
          {stop > 0 && <Button onClick={() => go(stop - 1)}>{t("Back")}</Button>}
          {stop < LAST && <Button className="climb-skip" onClick={() => onwards(stop)}>{t("Skip this")}</Button>}
          {/* Nobody is dropped out of the tour: the last stop says how to wake Tip and what is still missing. */}
          {stop < LAST && <Button kind="plain" onClick={() => go(LAST)}>{t("Skip to the end")}</Button>}
        </div>
        {unsaved && <p role="alert">{t("That did not work. Try again.")}</p>}
        {!unsaved && stop > at("settling") && stop < LAST && <SettlingSign now={now} onGo={() => run("settling")} />}
      </footer>

      <nav className="trail" aria-label={t("The climb")} inert={leaving}>
        <ol>
          {TOUR.map((name, i) => (
            <li key={name}>
              <button tabIndex={0} type="button" aria-current={i === stop ? "step" : undefined} data-behind={i < stop || undefined} onClick={() => go(i)}>
                <span>{called[name]}</span>{i === stop ? <Mitt /> : <i />}
              </button>
            </li>
          ))}
        </ol>
      </nav>
      <p className="sr-only" role="status">{settled ? t("Tip has settled in.") : ""}</p>
    </div>
  );
}
