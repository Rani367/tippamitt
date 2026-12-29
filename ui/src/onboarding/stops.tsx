import { type ReactNode, type Ref, useEffect, useRef, useState } from "react";
import { list } from "../main/format.ts";
import { bridge, type PermissionKind, type Permissions } from "../shared/index.ts";
import { Button, TextField } from "../shared/controls/index.tsx";
import { useKeepFocus } from "../shared/controls/keep-focus.ts";
import { Keys } from "../shared/controls/shortcut.tsx";
import { matches } from "../shared/controls/shortcut.ts";
import { VoiceText } from "../shared/voice-text.ts";
import type { Climb } from "./climb.ts";
import type { StopName } from "./moments.ts";
import { MittMark, OverrideGuide, SwitchGuide } from "./guide.tsx";
import { allowed, KINDS, LATE_MS, nextOf, paneOf, viewOf } from "./permission.ts";
import { ACORNS, acornsOf, type Settle, type Settling } from "./settle.ts";

export const Check = (): ReactNode => <svg className="mark" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.6L6.4 12L13 4.6" /></svg>;

/** Leads to the next stop. While it is there "Skip this" would only say the same twice, so it goes. */
export function Onward({ words = "Climb on", ...rest }: { words?: string; onClick: () => void; ref?: Ref<HTMLButtonElement> }) {
  return <Button kind="primary" size="large" data-onward="" {...rest}>{words}</Button>;
}

/** Heading, words and actions of one stop. The heading takes the focus when the camera moves on. */
export function Words({ title, hero = false, children }: { title: string; hero?: boolean; children?: ReactNode }) {
  return <><h1 tabIndex={-1} className={hero ? "is-hero" : undefined}>{title}</h1>{children}</>;
}

// ---- 1. Foot of the tree -----------------------------------------------------------------------

export function Foot({ onNext }: { onNext: () => void }) {
  return (
    <Words title="Hi, I’m Tip." hero>
      <p className="stop-lead">I can use your Mac for you.</p>
      <p className="stop-text">Tell me what you need, and I do the clicking and typing. Touch the mouse, and it’s all yours again.</p>
      <div className="stop-actions"><Onward words="Climb up" onClick={onNext} /></div>
    </Words>
  );
}

// ---- 2. Settling in ----------------------------------------------------------------------------

const STAYS = "What I hear, see and think stays on this Mac. I only send what you ask me to send.";
const SMALL_JOBS = "open apps, tidy your windows, change the volume and write down what you say";
const upperFirst = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/** How far he is, in a few words that fit behind "Settling in:" as well as on their own. */
const howFar = (now: Extract<Settle, { state: "coming" }>): string => (now.cut ? "waiting for the internet" : now.left ?? (now.share > 0.98 ? "nearly there" : "this takes a while"));

/** Nothing here moves on by itself: whoever reads slowly, or has it read aloud, is never cut off. */
export function SettlingIn({ settling: { now, begin }, onNext }: { settling: Settling; onNext: () => void }) {
  const row = useKeepFocus();
  const on = <Onward onClick={onNext} />;
  const { title, text, button = on }: { title: string; text: ReactNode; button?: ReactNode } = (() => {
    switch (now.state) {
      case "unknown": return { title: "Let me settle in", text: <p className="stop-text">{STAYS}</p> };
      case "new": return {
        title: "Let me settle in",
        text: <><p className="stop-text">I need about {now.room} of room, and this Mac has enough. It takes a while to fetch my things from the internet, and we climb on meanwhile.</p><p className="stop-text">{STAYS}</p></>,
        button: <Button kind="primary" size="large" onClick={begin}>Yes, settle in</Button>,
      };
      case "coming": return {
        title: "I’m settling in",
        text: <>
          <p className="stop-lead" role="status">{now.cut ? "I can’t reach the internet. When it’s back, I carry on by myself." : `${upperFirst(howFar(now))}.`}</p>
          <p className="stop-text">You don’t have to wait. I do this while we climb.</p>
        </>,
      };
      case "here": return { title: "I’m all settled in", text: <><p className="stop-text">My acorns are in, and I have all I need.</p><p className="stop-text">{STAYS}</p></> };
      case "full": return {
        title: "I need a bit more room",
        text: <><p className="stop-text">Your disk is too full for my things. Make {now.missing} of room, and I can settle in. Emptying the Trash often helps.</p><p className="stop-text">We can climb on meanwhile. I see by myself when there is room.</p></>,
      };
      case "unfit": return {
        title: "I can do small jobs here",
        text: <><p className="stop-text">On this Mac I can {SMALL_JOBS}.</p><p className="stop-text">{now.old ? "It is an older kind of Mac. Bigger jobs need one with an Apple chip." : "Bigger jobs need a Mac with more memory."}</p><p className="stop-text">{STAYS}</p></>,
      };
    }
  })();
  return (
    <Words title={title}>
      {text}
      {now.state === "coming" && <Acorns now={now} className="sr-only" />}
      <div className="stop-actions" ref={row}>{button}</div>
    </Words>
  );
}

/** The store as a row of ten small acorns, where the real one is out of sight. */
function Acorns({ now, className = "store" }: { now: Extract<Settle, { state: "coming" }>; className?: string }) {
  const have = acornsOf(now);
  return (
    <div className={className} role="progressbar" aria-label="Settling in" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(now.share * 100)} aria-valuetext={howFar(now)}>
      {Array.from({ length: ACORNS }, (_, i) => <Acorn key={i} full={i < have} />)}
    </div>
  );
}

const Acorn = ({ full }: { full: boolean }): ReactNode => (
  <svg className="store-acorn" viewBox="0 0 16 18" aria-hidden="true" data-full={full || undefined}>
    <path d="M2.6 8.2C2.6 13 5.4 15.2 8 17C10.6 15.2 13.4 13 13.4 8.2Z" /><path d="M1.4 8C1.4 4.6 4.2 3 8 3S14.6 4.6 14.6 8Z" /><path d="M8 3V1.2" />
  </svg>
);

/** A quiet sign at the later stops. It leads back to the store. */
export function SettlingSign({ now, onGo }: { now: Settle; onGo: () => void }) {
  if (now.state !== "coming" && now.state !== "full") return null;
  return (
    <div className="climb-sign">
      <button tabIndex={0} type="button" className="settling-sign" onClick={onGo}>
        <Acorn full />{now.state === "full" ? `I need ${now.missing} more room` : `Settling in: ${howFar(now)}`}
      </button>
    </div>
  );
}

// ---- 3. What macOS wants a yes for --------------------------------------------------------------

export interface PermissionsProps {
  climb: Climb | null;
  permissions: Permissions | null;
  /** The stop in view. The others keep still. */
  current: boolean;
  onNext: () => void;
}

const HOLDS = { microphone: "microphone", screen: "screen", control: "key" } as const;
/** How long a new tick is seen before the next question comes. */
const BEAT_MS = 700;

/** One button, three grants. Each is noticed as it arrives, and the next one is asked for by itself. */
export function PermissionStop({ climb, permissions, current, onNext }: PermissionsProps) {
  const [walking, setWalking] = useState(false);
  const [asked, setAsked] = useState<PermissionKind | null>(null);
  const [past, setPast] = useState<readonly PermissionKind[]>([]);
  const [waited, setWaited] = useState(0);
  const [single, setSingle] = useState(false);
  const [failed, setFailed] = useState(false);
  const before = useRef<boolean | null>(null);
  const row = useKeepFocus();
  const next = useRef(onNext);
  next.current = onNext;
  const kind = permissions && nextOf(permissions, past);
  const done = permissions !== null && KINDS.every((k) => allowed(permissions[k]));

  const ask = async (what: PermissionKind): Promise<void> => {
    setAsked(what);
    setWaited(0);
    setFailed(false);
    try {
      // macOS asks once by itself. After that, and always for control, the way leads through System Settings.
      if (permissions![what] !== "denied") await bridge.requestPermission(what);
      if (permissions![what] === "denied" || what === "control") await bridge.openPermissionSettings(what);
    } catch {
      setFailed(true);
    }
  };
  const asking = useRef(ask);
  asking.current = ask;

  useEffect(() => {
    if (!walking || !current || kind === null || kind === asked) return;
    const timer = setTimeout(() => void asking.current(kind), asked === null ? 0 : BEAT_MS);
    return () => clearTimeout(timer);
  }, [walking, current, kind, asked]);

  // Turning down the microphone is an answer, too: typing works just as well. The walk goes on.
  const muted = walking && asked === "microphone" && permissions?.microphone === "denied";
  useEffect(() => {
    if (muted) setPast((old) => [...old, "microphone"]);
  }, [muted]);

  const waiting = walking && kind !== null && kind === asked;
  useEffect(() => {
    if (!waiting) return;
    const timer = setTimeout(() => setWaited(LATE_MS), LATE_MS);
    return () => clearTimeout(timer);
  }, [waiting, asked]);

  // What Tip holds up is what macOS is asking about.
  useEffect(() => {
    if (climb && current) climb.act(done ? { phase: "done" } : { phase: "resting", holds: HOLDS[walking && kind ? kind : "control"] });
  }, [climb, current, done, walking, kind]);

  // The last grant moves on by itself. When everything was on before, there is something to read first.
  useEffect(() => {
    if (!permissions || !current) return;
    before.current ??= done;
    if (!done || before.current) return;
    // System Settings is still in front. With single apps the person may not be finished there.
    if (walking && permissions.control === "granted") void bridge.showMainWindow().catch(() => {});
    const timer = setTimeout(() => next.current(), 1600);
    return () => clearTimeout(timer);
  }, [permissions, done, current, walking]);

  if (!permissions) return <Words title="I need your yes"><p className="stop-text" role="status">One moment</p></Words>;

  // Where macOS does not ask by itself, System Settings is open already, and there is no small window to look for.
  const view = kind ? viewOf(permissions[kind], waiting, permissions[kind] === "denied" ? LATE_MS : waited) : "on";
  const pane = kind ? paneOf(kind, permissions) : "";
  const whole = permissions.per_app_control;
  const names: Record<PermissionKind, [string, string]> = {
    microphone: ["Microphone", "so I can hear you"],
    screen: ["Screen", "so I can see what I’m doing"],
    control: [whole && permissions.control !== "some_apps" ? "The whole Mac" : "Your apps", "so I can click and type for you"],
  };
  const guided = waiting && (kind === "control" || view === "late");
  const settings = (): void => { setFailed(false); void bridge.openPermissionSettings(kind!).catch(() => setFailed(true)); };
  const start = (): void => {
    // A microphone that was turned down earlier stays off, unless it is all that is missing: macOS would not ask about it
    // again, and the next question would lie on top of System Settings.
    const others = KINDS.some((k) => k !== "microphone" && !allowed(permissions[k]));
    setPast(others && permissions.microphone === "denied" ? ["microphone"] : []);
    setAsked(null);
    setWalking(true);
  };
  const words = failed ? "System Settings did not open. You find it in the Apple menu, at the top left of your screen."
    : !waiting ? walking && !done && kind === null ? "No microphone? That’s fine. You can type to me, and turn it on later in Settings." : ""
    : view === "late" ? LATE[kind]
    : kind === "control" ? whole ? "" : "I notice by myself when it’s on."
    : ASKS[kind];

  return (
    <Words title={done ? "Thank you" : "I need your yes"}>
      {!guided && <p className="stop-text" role="status">{done ? "That was all. I won’t ask again." : `Your Mac asks you about three things before I can help${whole ? ", and it uses strong words for the last one" : ""}. You do this once, and you can take it back at any time.`}</p>}
      <ul className="wants" data-short={guided || undefined}>
        {KINDS.map((k) => {
          const on = allowed(permissions[k]);
          return (
            <li key={k} data-on={on || undefined} aria-current={waiting && k === kind ? "step" : undefined}>
              {on ? <Check /> : waiting && k === kind ? <MittMark /> : <i />}
              <span><b>{names[k][0]}</b>{!guided && <span> {names[k][1]}</span>}{on && <span className="sr-only">, on</span>}</span>
            </li>
          );
        })}
      </ul>
      {guided && (kind === "control" && whole ? <OverrideGuide key={String(single)} whole={!single} onOpen={settings} /> : <SwitchGuide pane={pane} onOpen={settings} />)}
      <p className="stop-note" role="status">{words}</p>
      <div className="stop-actions" ref={row}>
        {done || (walking && kind === null) ? <Onward onClick={onNext} />
          : guided ? <Button kind="primary" size="large" onClick={settings}>Open System Settings</Button>
          : waiting ? <Button size="large" onClick={() => setWaited(LATE_MS)}>I don’t see it</Button>
          : <Button kind="primary" size="large" aria-disabled={walking || undefined} onClick={() => { if (!walking) start(); }}>{allowed(permissions.microphone) ? "Carry on" : "Let’s do it"}</Button>}
        {guided && kind === "control" && whole && <button tabIndex={0} type="button" className="link is-small" onClick={() => setSingle(!single)}>{single ? "The whole Mac" : "Only some apps"}</button>}
      </div>
    </Words>
  );
}

/** While macOS shows its own question. */
const ASKS: Record<Exclude<PermissionKind, "control">, string> = {
  microphone: "Your Mac is asking you now, in a small window. Say yes there, and we go on.",
  screen: "Your Mac is asking you now, in a small window. Say yes there, and turn on Tippamitt.",
};

/** What helps when a grant does not arrive. */
const LATE: Record<PermissionKind, string> = {
  microphone: "When it’s on, we go on.",
  screen: "Your Mac may want to quit me then. Let it, and open me again: I remember where we were.",
  control: "Is Tippamitt not in the list? Press +, then Choose App…, and pick it in Applications.",
};

// ---- 4. Say hello ------------------------------------------------------------------------------

export function Hello({ climb, microphone, current, onNext }: { climb: Climb; microphone: boolean; current: boolean; onNext: () => void }) {
  const [state, setState] = useState<"idle" | "listening" | "heard">("idle");
  /** The microphone is really open. */
  const [ears, setEars] = useState(false);
  const [quiet, setQuiet] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [said, setSaid] = useState("");
  const headline = useRef<HTMLParagraphElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const voice = useRef<VoiceText | null>(null);
  const listening = useRef(false);

  useEffect(() => {
    // His mitt is behind his ear only while the microphone is really open.
    let open = false, cups = false;
    const cup = (): void => {
      if (cups === (open && listening.current)) return;
      cups = !cups;
      climb.act({ phase: cups ? "listening" : "resting" });
    };
    const text = new VoiceText(headline.current!, { placeholder: "Hello, Tip", lines: 3 });
    voice.current = text;
    let loud = 0;
    const greet = (): void => {
      listening.current = false;
      setState("heard");
      cup();
      void climb.tip.play("wave");
    };
    const offs = [
      bridge.onEvent((event) => {
        // Started from here or with the shortcut: both are a hello. Practice is on, so none of it becomes a task.
        if (event.type === "problem") {
          listening.current = false;
          setState("idle");
          setProblem(`${event.title}. ${event.fix}`);
          return cup();
        }
        if (event.type === "microphone") {
          open = event.open;
          setEars(open);
          return cup();
        }
        if (event.type !== "practice") return;
        if (event.listening && !listening.current) {
          listening.current = true;
          loud = 0;
          text.setText("", "");
          setState("listening");
          setQuiet(false);
          setProblem(null);
          cup();
        }
        if (!listening.current) return;
        if (event.committed || event.tentative) text.setText(event.committed, event.tentative);
        if (event.done && event.committed.trim()) {
          setSaid(event.committed);
          greet();
          // In hands-free mode the microphone would stay open.
          void bridge.send({ type: "stop" }).catch(() => {});
        } else if (!event.listening) {
          listening.current = false;
          setState("idle");
          setProblem("I didn’t hear anything. Try it again, or type to me.");
          cup();
        }
      }),
      bridge.onSignal((signal) => {
        if (!listening.current) return;
        if (signal.level > 0.08) loud++;
        if (loud > 5) setQuiet(false);
        text.setSignal(signal);
        climb.tip.setSignal(signal);
      }),
    ];
    return () => {
      for (const off of offs) off();
      text.destroy();
      if (listening.current) void bridge.send({ type: "stop" });
      listening.current = false;
    };
  }, [climb]);

  // Leaving this stop closes the microphone.
  useEffect(() => {
    if (current || !listening.current) return;
    listening.current = false;
    setState("idle");
    void bridge.send({ type: "stop" });
  }, [current]);

  useEffect(() => {
    if (state !== "listening" || !ears) return;
    const timer = setTimeout(() => setQuiet(true), 7000);
    return () => clearTimeout(timer);
  }, [state, ears]);

  const start = (): void => {
    setProblem(null);
    setTyped("");
    void bridge.send({ type: "start_listening" }).catch(() => setProblem("The microphone did not start. Try it again, or type to me."));
  };
  /** Whoever presses "Stop" is done talking. What they said counts. */
  const finish = (): void => void bridge.send({ type: "stop_listening" }).catch(cancel);
  const cancel = (): void => {
    listening.current = false;
    setState("idle");
    voice.current?.setText("", "");
    climb.act({ phase: "resting" });
    void bridge.send({ type: "stop" });
  };

  const greeted = (text: string): void => {
    if (listening.current) cancel();
    voice.current?.setText(text, "");
    setTyped("");
    setSaid(text);
    setState("heard");
    climb.act({ phase: "resting" });
    void climb.tip.play("wave");
  };
  const form = (
    <form key="form" className="hello-form" onSubmit={(e) => {
      e.preventDefault();
      const text = typed.trim();
      if (text) greeted(text);
      else field.current?.focus();
    }}>
      <TextField ref={field} label={microphone ? "Or type it" : "Type hello"} value={typed} autoComplete="off" onChange={setTyped} onFocus={(e) => { const box = e.currentTarget.getBoundingClientRect(); climb.tip.lookAt({ x: box.left + 60, y: box.top }); }} />
      <Button type="submit" size="large">Send</Button>
    </form>
  );
  const heard = state === "heard";
  const actions = (
    <div key="actions" className="stop-actions">
      {(heard || !microphone) && <Onward key="on" onClick={onNext} />}
      {microphone && <Button key="talk" kind={state === "idle" ? "primary" : "normal"} size="large" onClick={state === "listening" ? finish : start}>{state === "listening" ? "Stop" : heard ? "Say something else" : "Start talking"}</Button>}
    </div>
  );
  return (
    <Words title="Say hello">
      <p className="stop-text">{microphone ? "Press the button and say “Hello, Tip”. I stop listening by myself when you’re finished." : "Type hello to me. Typing works just as well, everywhere."}</p>
      <p ref={headline} className="hello" />
      {/* While the microphone is open nothing here is read aloud, or VoiceOver would talk into it. The answer repeats the words. */}
      <p className="stop-text hello-answer">
        <span role="status">{state === "heard" ? <><span className="sr-only">You said: {said}. </span>Hello to you, too.</> : state === "idle" ? problem : null}</span>
        {state === "listening" && <span aria-hidden="true">{quiet ? "I can’t hear you yet. Come a little closer, or type to me." : ears ? "I’m listening" : "One moment"}</span>}
      </p>
      {microphone ? <>{actions}{form}</> : <>{form}{actions}</>}
    </Words>
  );
}

// ---- 6. Home -----------------------------------------------------------------------------------

/** What still keeps Tip from working everywhere, in words. */
export function missing(permissions: Permissions | null): string | null {
  const off = permissions ? KINDS.filter((kind) => !allowed(permissions[kind])).map((kind) => ({ microphone: "the microphone", screen: "the screen", control: "your apps" })[kind]) : [];
  return off.length > 0 ? `I still need your yes for ${list(off)}.` : null;
}

export interface HomeProps {
  shortcut: string;
  /** Tip notices by himself when the person has finished. Otherwise they press the shortcut again. */
  handsFree: boolean;
  notch: boolean;
  settling: Settling;
  keys: string | null;
  current: boolean;
  onGo: (stop: StopName) => void;
  onFinish: () => void;
}

/** Two presses of Esc within this time stop everything, as `DOUBLE` in crates/app/src/talk.rs. */
const DOUBLE_MS = 500;

export function Home({ shortcut, handsFree, notch, settling: { now, begin }, keys, current, onGo, onFinish }: HomeProps) {
  const [started, setStarted] = useState(false);
  const [escapes, setEscapes] = useState<0 | 1 | 2>(0);
  const row = useKeepFocus();
  useEffect(() => {
    if (!current) return;
    let last = -Infinity;
    const key = (e: KeyboardEvent): void => {
      if (matches(e, shortcut)) {
        e.preventDefault();
        setStarted(true);
      } else if (e.code === "Escape" && !e.repeat) {
        const twice = performance.now() - last < DOUBLE_MS;
        setEscapes((before) => (twice || before === 2 ? 2 : 1));
        last = performance.now();
      }
    };
    addEventListener("keydown", key);
    // In the app the shortcut belongs to the whole Mac, so it arrives as listening and not as a key.
    const off = bridge.onEvent((event) => {
      if (event.type !== "practice" || !event.listening) return;
      setStarted(true);
      void bridge.send({ type: "stop" }).catch(() => {});
    });
    return () => { removeEventListener("keydown", key); off(); };
  }, [current, shortcut]);
  // One thing at a time, and the big button does it. Whoever reads nothing and presses it still ends up with a Tip that works.
  const first: [string, () => void] | null = now.state === "new" ? ["Settle in", begin] : keys ? ["Turn on", () => onGo("permissions")] : null;
  return (
    <Words title="That’s my home, up there">
      <p className="stop-text">{notch ? "I live at the top of your screen, in the black notch." : "I live at the top edge of your screen."} Remember two things. Try them now.</p>
      <dl className="learn">
        <div>
          <dt><Keys shortcut={shortcut} lit={started} /></dt>
          <dd role="status">{started ? <span className="stays"><Check />That’s it. Now I would listen.</span> : handsFree ? "Wakes me, in any app. Press, and say “Open Photos”." : "Wakes me, in any app. Press, say “Open Photos”, and press again."}</dd>
        </div>
        <div>
          <dt><Keys shortcut="Esc+Esc" lit={escapes === 2} /></dt>
          <dd role="status">{escapes === 2 ? <span className="stays"><Check />That’s it. I stop.</span> : escapes === 1 ? "Now twice, quickly." : "Stops me. So does moving the mouse."}</dd>
        </div>
      </dl>
      {(keys || now.state === "new" || now.state === "full" || now.state === "coming") && (
        <div className="left">
          {now.state === "new" && <p>I haven’t settled in yet. I need {now.room} of room for that, and it takes a while.</p>}
          {now.state === "full" && <p>To settle in I need {now.missing} more room. <button tabIndex={0} type="button" className="link" onClick={() => onGo("settling")}>What helps</button></p>}
          {now.state === "coming" && <><p>I’m still settling in: {howFar(now)}.{!keys && ` I can already ${SMALL_JOBS}.`}</p><Acorns now={now} /></>}
          {keys && <p>{keys}</p>}
        </div>
      )}
      <div className="stop-actions" ref={row}>
        {first && <Button key={first[0]} kind="primary" size="large" onClick={first[1]}>{first[0]}</Button>}
        <Button key="finish" kind={first ? "normal" : "primary"} size="large" onClick={onFinish}>Finish</Button>
      </div>
    </Words>
  );
}
