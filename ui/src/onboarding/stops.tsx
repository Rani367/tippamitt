import { type ReactNode, type Ref, useEffect, useRef, useState } from "react";
import { list } from "../main/format.ts";
import { bridge, type PermissionKind, type Permissions } from "../shared/index.ts";
import { Button, TextField } from "../shared/controls/index.tsx";
import { useKeepFocus } from "../shared/controls/keep-focus.ts";
import { Keys } from "../shared/controls/shortcut.tsx";
import { matches, spoken } from "../shared/controls/shortcut.ts";
import { microphoneButton } from "../shared/microphone.ts";
import { t } from "../shared/words.ts";
import { VoiceText } from "../shared/voice-text.ts";
import type { Climb } from "./climb.ts";
import type { StopName } from "./moments.ts";
import { Mitt } from "../shared/mitt.tsx";
import { useEscape } from "./escape.ts";
import { OverrideGuide, SwitchGuide } from "./guide.tsx";
import { allowed, LATE_MS, nextOf, paneOf, viewOf, VITAL, wanted } from "./permission.ts";
import { ACORNS, acornsOf, howFar, type Settle, type Settling } from "./settle.ts";

export const Check = (): ReactNode => <svg className="mark" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.6L6.4 12L13 4.6" /></svg>;

/** Leads to the next stop. While it is there "Skip this" would only say the same twice, so it goes. */
export function Onward({ words = t("Climb on"), ...rest }: { words?: string; onClick: () => void; ref?: Ref<HTMLButtonElement> }) {
  return <Button kind="primary" size="large" data-onward="" {...rest}>{words}</Button>;
}

/** Heading, words and actions of one stop. The heading takes the focus when the camera moves on. */
export function Words({ title, hero = false, children }: { title: string; hero?: boolean; children?: ReactNode }) {
  return <><h1 tabIndex={-1} className={hero ? "is-hero" : undefined}>{title}</h1>{children}</>;
}

// ---- 1. Foot of the tree -----------------------------------------------------------------------

export function Foot({ onNext }: { onNext: () => void }) {
  return (
    <Words title={t("Hi, I’m Tip.")} hero>
      <p className="stop-lead">{t("I can use your Mac for you.")}</p>
      <p className="stop-text">{t("Tell me what you need, and I do the clicking and typing. Press Esc twice, and I stop at once.")}</p>
      <div className="stop-actions"><Onward words={t("Climb up")} onClick={onNext} /></div>
    </Words>
  );
}

// ---- 2. Settling in ----------------------------------------------------------------------------

const stays = (): string => t("What you tell me, what I see and what I think stays on this Mac. I only send what you ask me to send.");
const upperFirst = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);


/** Nothing here moves on by itself: whoever reads slowly, or has it read aloud, is never cut off. */
export function SettlingIn({ settling: { now, begin, anyway, failed }, onNext }: { settling: Settling; onNext: () => void }) {
  const row = useKeepFocus();
  const on = <Onward onClick={onNext} />;
  const stay = <p className="stop-text">{stays()}</p>;
  const { title, text, button = on }: { title: string; text: ReactNode; button?: ReactNode } = (() => {
    switch (now.state) {
      case "unknown": return { title: t("Let me settle in"), text: stay };
      case "new": return {
        title: t("Let me settle in"),
        text: <><p className="stop-text">{t("I need about {size} of room, and this Mac has enough. It takes a while to fetch my things from the internet, and we climb on meanwhile.", { size: now.room })}</p>{stay}</>,
        button: <Button kind="primary" size="large" onClick={begin}>{t("Yes, settle in")}</Button>,
      };
      case "coming": return {
        title: t("I’m settling in"),
        text: <>
          <p className="stop-lead" role="status">{now.later ? t("That did not work just now. I’ll try again later.") : now.cut ? t("I can’t reach the internet. When it’s back, I carry on by myself.") : `${upperFirst(howFar(now))}.`}</p>
          <p className="stop-text">{t("You don’t have to wait. I do this while we climb.")}</p>
        </>,
      };
      case "here": return { title: t("I’m all settled in"), text: <><p className="stop-text">{t("My acorns are in, and I have all I need.")}</p>{stay}</> };
      case "full": return {
        title: t("I need a bit more room"),
        text: <><p className="stop-text">{t("Your disk is too full for my things. Make {size} of room, and I can settle in. Emptying the Trash often helps.", { size: now.missing })}</p><p className="stop-text">{t("We can climb on meanwhile. I see by myself when there is room.")}</p></>,
        button: <><Storage />{on}</>,
      };
      case "costly": return {
        title: t("I’d rather wait for Wi-Fi"),
        text: <><p className="stop-text">{t("Your Mac is on the internet through a phone, or on a plan that counts. {size} are still to come, and that may cost you.", { size: now.rest })}</p><p className="stop-text">{t("We can climb on meanwhile. I start by myself as soon as there is Wi-Fi.")}</p></>,
        button: <><Button size="large" onClick={anyway}>{t("Use it anyway")}</Button>{on}</>,
      };
      case "damaged": return { title: t("Something is broken"), text: <p className="stop-text">{t("This copy of me is damaged. Put me in the Trash, and install me again. I remember where we were.")}</p> };
      case "unfit": return {
        title: t("I can do small jobs here"),
        text: <><p className="stop-text">{t("On this Mac I can open apps, tidy your windows, change the volume and write down what you tell me.")}</p><p className="stop-text">{now.old ? t("It is an older kind of Mac. Bigger jobs need one with an Apple chip.") : t("Bigger jobs need a Mac with more memory.")}</p>{stay}</>,
      };
    }
  })();
  return (
    <Words title={title}>
      {text}
      {now.state === "coming" && <Acorns now={now} className="sr-only" />}
      {failed && <p className="stop-text" role="alert">{t("That did not work. Try again.")}</p>}
      <div className="stop-actions" ref={row}>{button}</div>
    </Words>
  );
}

/** Leads to the list of what fills the disk, where each thing has its own button. */
function Storage() {
  const [failed, setFailed] = useState(false);
  if (failed) return <p role="alert">{t("System Settings did not open. You find it in the Apple menu, at the top left of your screen.")}</p>;
  return <Button size="large" onClick={() => void bridge.openStorage().catch(() => setFailed(true))}>{t("See what takes up room")}</Button>;
}

/** The store as a row of ten small acorns, where the real one is out of sight. */
function Acorns({ now, className = "store" }: { now: Extract<Settle, { state: "coming" }>; className?: string }) {
  const have = acornsOf(now);
  return (
    <div className={className} role="progressbar" aria-label={t("Settling in")} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(now.share * 100)} aria-valuetext={howFar(now)}>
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
  const words = now.state === "coming" ? t("Settling in: {left}", { left: howFar(now) })
    : now.state === "full" ? t("I need {size} more room", { size: now.missing })
    : now.state === "costly" ? t("Waiting for Wi-Fi") : null;
  if (words === null) return null;
  return (
    <div className="climb-sign">
      <button tabIndex={0} type="button" className="settling-sign" onClick={onGo}><Acorn full />{words}</button>
    </div>
  );
}

// ---- 3. What macOS wants a yes for --------------------------------------------------------------

export interface PermissionsProps {
  climb: Climb | null;
  permissions: Permissions | null;
  /** The microphone is off, so nobody asks about it. */
  isOff: boolean;
  /** They would rather type. */
  onType: () => Promise<void>;
  /** The stop in view. The others keep still. */
  current: boolean;
  onNext: () => void;
}

const HOLDS = { microphone: "microphone", screen: "screen", control: "key" } as const;
/** How long a new tick is seen before the next question comes. */
const BEAT_MS = 700;
/** Time to read that he does without the microphone. */
const READ_MS = 4000;

/** One button, three grants. Each is noticed as it arrives, and the next one is asked for by itself. */
export function PermissionStop({ climb, permissions, isOff, onType, current, onNext }: PermissionsProps) {
  const [walking, setWalking] = useState(false);
  const [asked, setAsked] = useState<PermissionKind | null>(null);
  /** macOS had not been told no before, so a no is an answer to its question. */
  const [prompted, setPrompted] = useState(false);
  const [past, setPast] = useState<readonly PermissionKind[]>([]);
  const [waited, setWaited] = useState(0);
  const [single, setSingle] = useState(false);
  const [failed, setFailed] = useState(false);
  const [unsaved, setUnsaved] = useState(false);
  const before = useRef<boolean | null>(null);
  const row = useKeepFocus();
  const next = useRef(onNext);
  next.current = onNext;
  const kinds = wanted(isOff);
  const kind = permissions && nextOf(permissions, past, isOff);
  const done = permissions !== null && kinds.every((k) => allowed(permissions[k]));
  /** Everything is on, or was turned down on this walk. */
  const finished = done || (walking && permissions !== null && kind === null);

  const ask = async (what: PermissionKind): Promise<void> => {
    setAsked(what);
    setPrompted(permissions![what] !== "denied");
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
  const muted = walking && asked === "microphone" && prompted && permissions?.microphone === "denied";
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
    if (climb && current) climb.act(finished ? { phase: "done" } : { phase: "resting", holds: HOLDS[walking && kind ? kind : "control"] });
  }, [climb, current, finished, walking, kind]);

  // The last answer moves on by itself. When everything was on before, there is something to read first.
  useEffect(() => {
    if (!permissions || !current) return;
    before.current ??= done;
    if (!finished || before.current) return;
    // System Settings is still in front. With single apps the person may not be finished there.
    if (walking && permissions.control === "granted") void bridge.showMainWindow().catch(() => {});
    const timer = setTimeout(() => next.current(), done ? 1600 : READ_MS);
    return () => clearTimeout(timer);
  }, [permissions, done, finished, current, walking]);

  if (!permissions) return <Words title={t("I need your yes")}><p className="stop-text" role="status">{t("One moment")}</p></Words>;

  // Where macOS does not ask by itself, System Settings is open already, and there is no small window to look for.
  const view = kind ? viewOf(permissions[kind], waiting, permissions[kind] === "denied" && !prompted ? LATE_MS : waited) : "on";
  const pane = kind ? t(paneOf(kind, permissions)) : "";
  const whole = permissions.per_app_control;
  const names: Record<PermissionKind, [string, string]> = {
    microphone: [t("Microphone"), t("so I can hear you")],
    screen: [t("Screen"), t("so I can see what I’m doing")],
    control: [whole && permissions.control !== "some_apps" ? t("The whole Mac") : t("Your apps"), t("so I can click and type for you")],
  };
  const guided = waiting && (kind === "control" || view === "late");
  const settings = (): void => { setFailed(false); void bridge.openPermissionSettings(kind!).catch(() => setFailed(true)); };
  const type = (): void => {
    setFailed(false);
    setUnsaved(false);
    // With one thing less to ask for that may have been all. Nobody has pressed anything to go on, so it stays.
    if (!walking) before.current = VITAL.every((k) => allowed(permissions[k]));
    void onType().catch(() => setUnsaved(true));
  };
  const start = (): void => {
    // A microphone that was turned down earlier stays off, unless it is all that is missing: macOS would not ask about it
    // again, and the next question would lie on top of System Settings.
    const others = kinds.some((k) => k !== "microphone" && !allowed(permissions[k]));
    setPast(others && permissions.microphone === "denied" ? ["microphone"] : []);
    setAsked(null);
    setWalking(true);
  };
  const reopen = (): void => { setFailed(false); void bridge.restart().catch(() => setFailed(true)); };
  const words = failed ? view === "late" && kind === "screen" ? t("That did not work. Quit me, and open me again.") : t("System Settings did not open. You find it in the Apple menu, at the top left of your screen.")
    : !waiting ? finished && !done ? t("No microphone? That’s fine. Type to me. If you change your mind, press its button in the field.") : ""
    : view === "late" ? late(kind)
    : kind === "control" ? whole ? "" : t("I notice by myself when it’s on.")
    : asks(kind);

  return (
    <Words title={finished ? t("Thank you") : t("I need your yes")}>
      {!guided && <p className="stop-text" role="status">{finished ? t("That was all. I won’t ask again.")
        : isOff ? whole ? t("Your Mac asks you about two things before I can help, and it uses strong words for the last one. You do this once, and you can take it back at any time.")
          : t("Your Mac asks you about two things before I can help. You do this once, and you can take it back at any time.")
        : whole ? t("Your Mac asks you about three things before I can help, and it uses strong words for the last one. You do this once, and you can take it back at any time.")
        : t("Your Mac asks you about three things before I can help. You do this once, and you can take it back at any time.")}</p>}
      <ul className="wants" data-short={guided || undefined}>
        {kinds.map((k) => {
          const on = allowed(permissions[k]);
          return (
            <li key={k} data-on={on || undefined} aria-current={waiting && k === kind ? "step" : undefined}>
              {on ? <Check /> : waiting && k === kind ? <Mitt /> : <i />}
              <span><b>{names[k][0]}</b>{!guided && <span> {names[k][1]}</span>}{on && <span className="sr-only">{t(", on")}</span>}</span>
            </li>
          );
        })}
      </ul>
      {guided && (kind === "control" && whole ? <OverrideGuide key={String(single)} whole={!single} onOpen={settings} /> : <SwitchGuide pane={pane} onOpen={settings} />)}
      <p className="stop-note" role="status">{unsaved ? t("That could not be saved. Try again.") : words || (isOff && !walking ? t("Then we type. My microphone stays off until you press its button.") : "")}</p>
      <div className="stop-actions" ref={row}>
        {finished ? <Onward onClick={onNext} />
          : guided ? <Button kind="primary" size="large" onClick={settings}>{t("Open System Settings")}</Button>
          : waiting ? <Button size="large" onClick={() => setWaited(LATE_MS)}>{t("I don’t see it")}</Button>
          : <Button kind="primary" size="large" aria-disabled={walking || undefined} onClick={() => { if (!walking) start(); }}>{allowed(permissions[kinds[0]!]) ? t("Carry on") : t("Let’s do it")}</Button>}
        {!isOff && !allowed(permissions.microphone) && (!walking || kind === "microphone") && <button tabIndex={0} type="button" className="link is-small" onClick={type}>{t("I’d rather type")}</button>}
        {guided && kind === "control" && whole && <button tabIndex={0} type="button" className="link is-small" onClick={() => setSingle(!single)}>{single ? t("The whole Mac") : t("Only some apps")}</button>}
        {guided && kind === "screen" && <button tabIndex={0} type="button" className="link is-small" onClick={reopen}>{t("Open me again")}</button>}
      </div>
    </Words>
  );
}

/** While macOS shows its own question. */
const asks = (kind: Exclude<PermissionKind, "control">): string => (kind === "microphone"
  ? t("Your Mac is asking you now, in a small window. Say yes there, and we go on.")
  : t("Your Mac is asking you now, in a small window. Say yes there, and turn on Tippamitt."));

/** What helps when a grant does not arrive. */
function late(kind: PermissionKind): string {
  switch (kind) {
    case "microphone": return t("When it’s on, we go on.");
    case "screen": return t("Is it on already? Then I only have to close and open once. I remember where we were.");
    case "control": return t("Is Tippamitt not in the list? Press +, then Choose App…, and pick it in Applications.");
  }
}

/** The one at the notch, so that they know it later. */
function MicrophoneButton({ onPress }: { onPress: () => void }) {
  const place = useRef<HTMLSpanElement>(null);
  const press = useRef(onPress);
  press.current = onPress;
  useEffect(() => {
    const { element, show } = microphoneButton(() => press.current());
    show(false);
    place.current!.replaceChildren(element);
  }, []);
  return <span ref={place} />;
}

// ---- 4. Say hello ------------------------------------------------------------------------------

export function Hello({ climb, microphone, current, onNext }: { climb: Climb; microphone: boolean; current: boolean; onNext: () => void }) {
  const hears = useRef(microphone);
  hears.current = microphone;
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
    const text = new VoiceText(headline.current!, { placeholder: t("Hello, Tip"), lines: 3 });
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
          setProblem(event.fix);
          return cup();
        }
        if (event.type === "microphone") {
          open = event.open;
          setEars(open);
          return cup();
        }
        if (event.type !== "practice") return;
        // The shortcut brings a field, and here it is.
        if (!hears.current) {
          if (event.listening) field.current?.focus();
          return;
        }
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
          setProblem(t("I didn’t hear anything. Try it again, or type to me."));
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

  // As everywhere, they can type at once.
  useEffect(() => {
    if (current && !microphone) field.current?.focus({ preventScroll: true });
  }, [current, microphone]);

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
    void bridge.send({ type: "start_listening" }).catch(() => setProblem(t("The microphone did not start. Try it again, or type to me.")));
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

  /** The first letter closes the microphone, as it does at the notch. */
  const write = (text: string): void => {
    if (listening.current) cancel();
    setTyped(text);
  };

  const greeted = (text: string): void => {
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
      <TextField ref={field} label={microphone ? t("Or type it") : t("Type hello")} value={typed} autoComplete="off" onChange={write} onFocus={(e) => { const box = e.currentTarget.getBoundingClientRect(); climb.tip.lookAt({ x: box.left + 60, y: box.top }); }} />
      <Button type="submit" size="large">{t("Send")}</Button>
      {!microphone && <MicrophoneButton onPress={() => void bridge.send({ type: "microphone", on: true }).catch(() => setProblem(t("The microphone did not start. Try it again, or type to me.")))} />}
    </form>
  );
  const heard = state === "heard";
  const actions = (
    <div key="actions" className="stop-actions">
      {(heard || !microphone) && <Onward key="on" onClick={onNext} />}
      {microphone && <Button key="talk" kind={state === "idle" ? "primary" : "normal"} size="large" onClick={state === "listening" ? finish : start}>{state === "listening" ? t("Stop") : heard ? t("Say something else") : t("Start talking")}</Button>}
    </div>
  );
  return (
    <Words title={t("Say hello")}>
      <p className="stop-text">{microphone ? t("Press the button and say “Hello, Tip”. I stop listening by myself when you’re finished.") : t("Type hello to me. Typing works just as well, everywhere.")}</p>
      <p ref={headline} className="hello" />
      {/* While the microphone is open nothing here is read aloud, or VoiceOver would talk into it. The answer repeats the words. */}
      <p className="stop-text hello-answer">
        <span role="status">{state === "heard" ? <><span className="sr-only">{t("You said: {words}.", { words: said })} </span>{t("Hello to you, too.")}</> : state === "idle" ? problem : null}</span>
        {state === "listening" && <span aria-hidden="true">{quiet ? t("I can’t hear you yet. Come a little closer, or type to me.") : ears ? t("I’m listening") : t("One moment")}</span>}
      </p>
      {microphone ? <>{actions}{form}</> : <>{form}{actions}</>}
    </Words>
  );
}

// ---- 6. Home -----------------------------------------------------------------------------------

/** What still keeps Tip from working everywhere, in words. */
export function missing(permissions: Permissions | null): string | null {
  const off = permissions ? VITAL.filter((kind) => !allowed(permissions[kind])).map((kind) => ({ screen: t("the screen"), control: t("your apps") })[kind]) : [];
  return off.length > 0 ? t("I still need your yes for {things}.", { things: list(off) }) : null;
}

export interface HomeProps {
  shortcut: string;
  /** The usual one, when something else on this Mac has it. */
  before: string | null;
  /** Tip notices by himself when the person has finished. Otherwise they press the shortcut again. */
  handsFree: boolean;
  /** The shortcut brings the field instead. */
  isOff: boolean;
  notch: boolean;
  settling: Settling;
  keys: string | null;
  current: boolean;
  onGo: (stop: StopName) => void;
  onFinish: () => void;
}

export function Home({ shortcut, before, handsFree, isOff, notch, settling: { now, begin }, keys, current, onGo, onFinish }: HomeProps) {
  const [started, setStarted] = useState(false);
  const [escapes, setEscapes] = useState<0 | 1 | 2>(0);
  const row = useKeepFocus();
  useEffect(() => {
    if (!current) return;
    const key = (e: KeyboardEvent): void => {
      if (!matches(e, shortcut)) return;
      e.preventDefault();
      setStarted(true);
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
  useEscape(current, (isSecond) => setEscapes((before) => (isSecond || before === 2 ? 2 : 1)));
  // One thing at a time, and the big button does it. Whoever reads nothing and presses it still ends up with a Tip that works.
  const first: [string, () => void] | null = now.state === "new" ? [t("Settle in"), begin] : keys ? [t("Turn on"), () => onGo("permissions")] : null;
  return (
    <Words title={t("That’s my home, up there")}>
      <p className="stop-text">{notch ? t("I live at the top of your screen, in the black notch. Remember two things. Try them now.") : t("I live at the top edge of your screen. Remember two things. Try them now.")}</p>
      <dl className="learn">
        <div>
          <dt><Keys shortcut={shortcut} lit={started} /></dt>
          <dd role="status">{started ? <span className="stays"><Check />{isOff ? t("That’s it. Now you would type.") : t("That’s it. Now I would listen.")}</span> : isOff ? t("Brings me, in any app. Press, type “Open Photos”, and press Return.") : handsFree ? t("Wakes me, in any app. Press, and say “Open Photos”.") : t("Wakes me, in any app. Press, say “Open Photos”, and press again.")}</dd>
        </div>
        <div>
          <dt><Keys shortcut="Esc+Esc" lit={escapes === 2} /></dt>
          <dd role="status">{escapes === 2 ? <span className="stays"><Check />{t("That’s it. I stop.")}</span> : escapes === 1 ? t("Now twice, quickly.") : t("Stops me, in any app. So does the Stop button up there.")}</dd>
        </div>
      </dl>
      {(before || keys || now.state === "new" || now.state === "full" || now.state === "costly" || now.state === "coming") && (
        <div className="left">
          {before && <p>{t("Something else on this Mac uses {keys}, so I took these. You can change them in Settings.", { keys: spoken(before) })}</p>}
          {now.state === "new" && <p>{t("I haven’t settled in yet. I need about {size} of room for that, and it takes a while.", { size: now.room })}</p>}
          {now.state === "full" && <p>{t("To settle in I need {size} more room.", { size: now.missing })} <button tabIndex={0} type="button" className="link" onClick={() => onGo("settling")}>{t("What helps")}</button></p>}
          {now.state === "costly" && <p>{t("I settle in as soon as there is Wi-Fi.")} <button tabIndex={0} type="button" className="link" onClick={() => onGo("settling")}>{t("Don’t wait")}</button></p>}
          {now.state === "coming" && <><p>{t("I’m still settling in: {left}.", { left: howFar(now) })}{!keys && ` ${t("I can already open apps, tidy your windows, change the volume and write down what you tell me.")}`}</p><Acorns now={now} /></>}
          {keys && <p>{keys}</p>}
        </div>
      )}
      <div className="stop-actions" ref={row}>
        {first && <Button key={first[0]} kind="primary" size="large" onClick={first[1]}>{first[0]}</Button>}
        <Button key="finish" kind={first ? "normal" : "primary"} size="large" onClick={onFinish}>{t("Finish")}</Button>
      </div>
    </Words>
  );
}
