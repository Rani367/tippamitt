import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import type { Models } from "../main/data.ts";
import { downloadWords, gigabytes, list, share, size } from "../main/format.ts";
import { bridge, type Hardware, type Model, type PermissionKind, type Permissions } from "../shared/index.ts";
import { Button, Switch, TextField } from "../shared/controls/index.tsx";
import { useKeepFocus } from "../shared/controls/keep-focus.ts";
import { Keys } from "../shared/controls/shortcut.tsx";
import { matches, spoken } from "../shared/controls/shortcut.ts";
import { VoiceText } from "../shared/voice-text.ts";
import type { Climb } from "./climb.ts";
import { MittMark, OverrideGuide, SwitchGuide } from "./guide.tsx";
import { allowed, KINDS, LATE_MS, nextOf, paneOf, viewOf } from "./permission.ts";

export const Check = (): ReactNode => <svg className="mark" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.6L6.4 12L13 4.6" /></svg>;

/** Heading, words and actions of one stop. The heading takes the focus when the camera moves on. */
export function Words({ title, hero = false, children }: { title: string; hero?: boolean; children?: ReactNode }) {
  return <><h1 tabIndex={-1} className={hero ? "is-hero" : undefined}>{title}</h1>{children}</>;
}

const best = (models: Model[] | null): Model | undefined =>
  models?.find((m) => m.active) ?? models?.find((m) => m.state !== "available") ?? models?.find((m) => m.recommended && m.fits) ?? models?.find((m) => m.fits);

/** The recogniser that comes with the model, where there is memory for both. It only knows English. */
export const earsFor = (models: Model[] | null, language: string = navigator.language): Model | undefined =>
  /^en\b/i.test(language) ? models?.find((m) => m.kind === "voice" && m.fits) : undefined;

// ---- 1. Foot of the tree -----------------------------------------------------------------------

export function Foot({ onNext }: { onNext: () => void }) {
  return (
    <Words title="Hi, I’m Tip." hero>
      <p className="stop-lead">I can use your Mac for you.</p>
      <p className="stop-text">Say it, and I do it: the clicking, the typing, the lot. Touch the mouse and it’s all yours again.</p>
      <div className="stop-actions"><Button kind="primary" size="large" onClick={onNext}>Climb up</Button></div>
    </Words>
  );
}

// ---- 2. It stays here --------------------------------------------------------------------------

export function Stays({ models, ears, onNext }: { models: Models; ears?: Model; onNext: () => void }) {
  const model = best(models.models) ?? models.models?.[0];
  return (
    <Words title="It all stays on this Mac">
      <p className="stop-text">I listen, look and think right here, with a model on your own disk.</p>
      <dl className="facts">
        <div>
          <dt>Comes in, once</dt>
          <dd>
            {model ? <><b>{model.name}</b>, {size(model.download_bytes)}, from <span className="source">{model.source}</span>. Licence: {model.license}.{ears && <> With it <b>{ears.name}</b> for listening, {size(ears.download_bytes)}, if you like.</>}</> : models.failed ? <>The model. <Button kind="plain" onClick={models.reload}>Try again</Button></> : "Looking up the model"}
          </dd>
        </div>
        <div>
          <dt>Goes out</dt>
          <dd className="stays"><Check />Nothing. No account, no reports.</dd>
        </div>
        <div>
          <dt>I keep</dt>
          <dd>A list of what you asked for. No sound, no pictures.</dd>
        </div>
      </dl>
      <div className="stop-actions"><Button kind="primary" size="large" onClick={onNext}>Climb on</Button></div>
    </Words>
  );
}

// ---- 3. A model for this Mac -------------------------------------------------------------------

export interface Machine { value: Hardware | null; failed: boolean; reload: () => void }

export function Bar({ value, label }: { value: number; label: string }) {
  return <div className="bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(value * 100)}><i style={{ transform: `scaleX(${value})` }} /></div>;
}

const Described = ({ model: m }: { model: Model }): ReactNode => <>
  <b>{m.name}</b>{m.recommended && <span className="models-pick">My pick for this Mac</span>}
  <span className="models-note">{m.note}</span>
  <span className="models-note">{size(m.download_bytes)} from {m.source}. {m.license}. Uses {gigabytes(m.memory_gb)} of memory.</span>
</>;

export function ModelStop({ models, ears, machine, onNext }: { models: Models; ears?: Model; machine: Machine; onNext: () => void }) {
  const [picked, setPicked] = useState<string | null>(null);
  const [listen, setListen] = useState(true);
  const [open, setOpen] = useState(false);
  const name = useId();
  const row = useKeepFocus();
  const mac = machine.value;
  const all = models.models;

  if (machine.failed || (models.failed && !all)) {
    return (
      <Words title="A model for this Mac">
        <p className="stop-text" role="alert">I could not read what this Mac has. Try again, or pick a model later under Models.</p>
        <div className="stop-actions">
          <Button kind="primary" size="large" onClick={() => { machine.reload(); models.reload(); }}>Try again</Button>
          <Button size="large" onClick={onNext}>Climb on</Button>
        </div>
      </Words>
    );
  }
  if (!mac || !all) return <Words title="A model for this Mac"><p className="stop-text" role="status">Reading this Mac’s chip and memory</p></Words>;
  if (!mac.supported) {
    return (
      <Words title="This Mac can’t run me">
        <p className="stop-text">{mac.expectation} It has {/^[aeiou]/i.test(mac.chip) ? "an" : "a"} {mac.chip} and {mac.memory_gb} GB of memory.</p>
        <p className="stop-text">I need Apple silicon. You’re welcome to look around.</p>
        <div className="stop-actions"><Button kind="primary" size="large" onClick={onNext}>Look around</Button></div>
      </Words>
    );
  }

  const fits = all.filter((m) => m.fits).sort((a, b) => Number(b.recommended) - Number(a.recommended));
  const model = fits.find((m) => m.id === picked) ?? best(fits);
  const progress = model && models.progress.get(model.id);
  const extra = listen && ears?.state === "available" ? ears : undefined;
  const total = model ? model.download_bytes + (extra?.download_bytes ?? 0) : 0;
  const need = (total - (progress?.done_bytes ?? 0)) / 1e9;
  const cramped = model !== undefined && model.state === "available" && need > mac.free_disk_gb;
  // The small one first: it is there in a minute.
  const fetch = (...all: (Model | undefined)[]): void => void models.run(async () => { for (const m of all) if (m) await bridge.downloadModel(m.id); }, "The download could not start.");

  return (
    <Words title="A model for this Mac">
      <p className="stop-text">This is {/^[aeiou]/i.test(mac.chip) ? "an" : "a"} {mac.chip} with {mac.memory_gb} GB of memory. {model?.recommended ? mac.expectation : ""}</p>
      {model && !open && <div><Described model={model} /></div>}
      {open && (
        <fieldset className="models">
          <legend className="sr-only">Model</legend>
          {fits.map((m) => (
            <label key={m.id}>
              <input tabIndex={0} type="radio" name={name} checked={m.id === model?.id} onChange={() => setPicked(m.id)} />
              <span><Described model={m} /></span>
            </label>
          ))}
        </fieldset>
      )}
      <p className="stop-note choices">
        {fits.length > 1 && <button tabIndex={0} type="button" className="link" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Show only this one" : `${fits.length - 1} more that fit${fits.length === 2 ? "s" : ""}`}</button>}
        <button tabIndex={0} type="button" className="link" onClick={() => void models.run(async () => { const m = await bridge.addLocalModel(); if (m) setPicked(m.id); }, "That file did not work. It has to be a GGUF model.")}>Use a file I already have</button>
      </p>
      {ears && model?.state === "available" && ears.state === "available" && (
        <Switch label="With better ears" hint={`${ears.name} makes fewer mistakes with what you say, above all in a noisy room. ${size(ears.download_bytes)} more, and ${gigabytes(ears.memory_gb)} of memory. ${ears.license}.`} checked={listen} onChange={setListen} />
      )}
      {model && model.state !== "available" && (
        <div className="stop-progress">
          {model.state !== "ready" && <Bar value={progress ? share(progress) : 0} label={`Download of ${model.name}`} />}
          <p className={model.state === "failed" ? "stop-error" : undefined}>{model.state === "ready" && <Check />}{downloadWords(model, progress)}</p>
          {ears && (ears.state === "available"
            ? <p><button tabIndex={0} type="button" className="link" onClick={() => fetch(ears)}>Get better ears, too: {size(ears.download_bytes)}</button></p>
            : <p className={ears.state === "failed" ? "stop-error" : undefined}>{ears.state === "ready" && <Check />}{ears.name}: {downloadWords(ears, models.progress.get(ears.id))}{(ears.state === "failed" || ears.state === "paused") && <> <button tabIndex={0} type="button" className="link" onClick={() => fetch(ears)}>Carry on</button></>}</p>)}
        </div>
      )}
      {cramped && <p className="stop-error" role="alert">This needs {size(total)} and the disk has {mac.free_disk_gb} GB free. Make room, or pick a smaller one.</p>}
      {models.error && <p className="stop-error" role="alert">{models.error}</p>}
      <div className="stop-actions" ref={row}>
        {model?.state === "available" && (cramped
          ? <Button size="large" onClick={machine.reload}>Check again</Button>
          : <Button kind="primary" size="large" onClick={() => fetch(extra, model)}>Download {size(total)}</Button>)}
        {(model?.state === "paused" || model?.state === "failed") && <Button size="large" onClick={() => fetch(model)}>Carry on downloading</Button>}
        {model?.state === "downloading" && <Button size="large" onClick={() => void models.run(() => bridge.pauseDownload(model.id), "The download could not be paused.")}>Pause</Button>}
        {model && model.state !== "available" && <Button kind="primary" size="large" onClick={onNext}>Climb on</Button>}
      </div>
      {model && ["downloading", "queued"].includes(model.state) && <p className="stop-note">It carries on while we climb.</p>}
    </Words>
  );
}

// ---- 4. What macOS wants a yes for --------------------------------------------------------------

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
    const timer = setTimeout(() => next.current(), 1600);
    return () => clearTimeout(timer);
  }, [permissions, done, current]);

  if (!permissions) return <Words title="Hand me the keys"><p className="stop-text" role="status">Looking at what macOS allows</p></Words>;

  const view = kind ? viewOf(permissions[kind], waiting, waited) : "on";
  const pane = kind ? paneOf(kind, permissions) : "";
  const whole = permissions.per_app_control;
  const names: Record<PermissionKind, [string, string]> = {
    microphone: ["Microphone", "to hear you"],
    screen: ["Screen", "to see what I’m doing"],
    control: [whole && permissions.control !== "some_apps" ? "The whole Mac" : "Your apps", "to click and type for you"],
  };
  const guided = waiting && (kind === "control" || view === "late");
  const settings = (): void => void bridge.openPermissionSettings(kind!).catch(() => setFailed(true));
  const start = (): void => {
    setPast([]);
    setAsked(null);
    setWalking(true);
  };
  const words = failed ? "System Settings did not open. Open it yourself, then follow the steps here."
    : !waiting ? walking && !done && kind === null ? "You can type to me for now. The microphone is one click away in Settings." : ""
    : view === "late" ? LATE[kind]
    : kind === "control" ? "I’ll see it the moment it’s on."
    : "macOS is asking you now.";

  return (
    <Words title={done ? "I have the keys" : "Hand me the keys"}>
      {!guided && <p className="stop-text" role="status">{done ? "That was all of it. I won’t ask again." : "macOS wants a yes from you for three things. Do it once, and I can work everywhere."}</p>}
      <ul className="keys" data-short={guided || undefined}>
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
      {guided && (kind === "control" && whole ? <OverrideGuide key={String(single)} whole={!single} /> : <SwitchGuide pane={pane} />)}
      <p className="stop-note" role="status">{words}</p>
      <div className="stop-actions" ref={row}>
        {done || (walking && kind === null) ? <Button kind="primary" size="large" onClick={onNext}>Climb on</Button>
          : guided ? <Button kind="primary" size="large" onClick={settings}>Open System Settings</Button>
          : <Button kind="primary" size="large" aria-disabled={walking || undefined} onClick={() => { if (!walking) start(); }}>{walking ? "Waiting for macOS" : allowed(permissions.microphone) ? "Carry on" : "Let’s do it"}</Button>}
        {guided && kind === "control" && whole && <button tabIndex={0} type="button" className="link is-small" onClick={() => setSingle(!single)}>{single ? "The whole Mac" : "Only some apps"}</button>}
      </div>
    </Words>
  );
}

/** What helps when a grant does not arrive. */
const LATE: Record<PermissionKind, string> = {
  microphone: "Turn Tippamitt on in System Settings, and I’ll carry on.",
  screen: "Turn Tippamitt on. If it’s on already, quit and open it again. I’ll keep your place.",
  control: "Is Tippamitt missing from the list? Press +, then Choose App…, and pick it in Applications.",
};

// ---- 5. Say hello ------------------------------------------------------------------------------

export function Hello({ climb, microphone, current, onNext }: { climb: Climb; microphone: boolean; current: boolean; onNext: () => void }) {
  const [state, setState] = useState<"idle" | "listening" | "heard">("idle");
  const [quiet, setQuiet] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [said, setSaid] = useState("");
  const headline = useRef<HTMLParagraphElement>(null);
  const voice = useRef<VoiceText | null>(null);
  const listening = useRef(false);

  useEffect(() => {
    const text = new VoiceText(headline.current!, { placeholder: "Hello, Tip", lines: 3 });
    voice.current = text;
    let loud = 0;
    const greet = (): void => {
      listening.current = false;
      setState("heard");
      climb.act({ phase: "resting" });
      void climb.tip.play("wave");
    };
    const offs = [
      bridge.onEvent((event) => {
        // Started from here or with the shortcut: both are a hello. Practice is on, so none of it becomes a task.
        if (event.type === "problem") {
          listening.current = false;
          setState("idle");
          setProblem(`${event.title}. ${event.fix}`);
          climb.act({ phase: "resting" });
          return;
        }
        if (event.type !== "practice") return;
        if (event.listening && !listening.current) {
          listening.current = true;
          loud = 0;
          text.setText("", "");
          setState("listening");
          setQuiet(false);
          setProblem(null);
          climb.act({ phase: "listening" });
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
          climb.act({ phase: "resting" });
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
    if (state !== "listening") return;
    const timer = setTimeout(() => setQuiet(true), 7000);
    return () => clearTimeout(timer);
  }, [state]);

  const start = (): void => {
    setProblem(null);
    setTyped("");
    void bridge.send({ type: "start_listening" }).catch(() => setProblem("The microphone did not start. Type to me instead."));
  };
  const cancel = (): void => {
    listening.current = false;
    setState("idle");
    voice.current?.setText("", "");
    climb.act({ phase: "resting" });
    void bridge.send({ type: "stop" });
  };

  return (
    <Words title="Say hello">
      <p className="stop-text">{microphone ? "The louder you speak, the wider your words." : "Type to me. That works just as well, everywhere."}</p>
      {/* Not a live region: VoiceOver would talk into the open microphone. The answer below repeats the words. */}
      <p ref={headline} className="hello" />
      <p className="stop-text hello-answer" role="status">
        {state === "heard" && <span className="sr-only">You said: {said}. </span>}
        {state === "heard" ? "Hello to you, too." : state === "listening" ? quiet ? "I hear nothing yet. Is the right microphone chosen in System Settings, under Sound?" : "I’m listening" : problem ?? ""}
      </p>
      <form className="hello-form" onSubmit={(e) => {
        e.preventDefault();
        const text = typed.trim();
        if (!text) return;
        voice.current?.setText(text, "");
        setTyped("");
        setSaid(text);
        setState("heard");
        climb.act({ phase: "resting" });
        void climb.tip.play("wave");
      }}>
        <TextField label={microphone ? "Or type it" : "Type hello"} value={typed} autoComplete="off" onChange={setTyped} onFocus={(e) => { const box = e.currentTarget.getBoundingClientRect(); climb.tip.lookAt({ x: box.left + 60, y: box.top }); }} />
        <Button type="submit" size="large">Say it</Button>
      </form>
      <div className="stop-actions">
        {microphone && (state === "listening"
          ? <Button size="large" onClick={cancel}>Stop listening</Button>
          : <Button kind={state === "heard" ? "normal" : "primary"} size="large" onClick={start}>{state === "heard" ? "Say something else" : "Start listening"}</Button>)}
        {(state === "heard" || !microphone) && <Button kind="primary" size="large" onClick={onNext}>Climb on</Button>}
      </div>
    </Words>
  );
}

// ---- 7. Home -----------------------------------------------------------------------------------

export interface Missing { stop: number; words: string; action: string }

/** What still keeps Tip from working, with the stop where it is put right. */
export function missing(models: Model[] | null, permissions: Permissions | null, supported: boolean): Missing[] {
  const out: Missing[] = [];
  if (supported && models && !models.some((m) => m.state !== "available" && m.state !== "failed")) out.push({ stop: 2, words: "I still need a model.", action: "Pick one" });
  if (permissions) {
    const off = KINDS.filter((kind) => !allowed(permissions[kind])).map((kind) => ({ microphone: "the microphone", screen: "the screen", control: "your apps" })[kind]);
    if (off.length > 0) out.push({ stop: 3, words: `I still need ${list(off)}.`, action: "Turn on" });
  }
  return out;
}

export function Home({ shortcut, handsFree, notch, left, current, onGo, onFinish }: { shortcut: string; handsFree: boolean; notch: boolean; left: Missing[]; current: boolean; onGo: (stop: number) => void; onFinish: () => void }) {
  const [started, setStarted] = useState(false);
  const [stopped, setStopped] = useState(false);
  useEffect(() => {
    if (!current) return;
    let last = -Infinity;
    const key = (e: KeyboardEvent): void => {
      if (matches(e, shortcut)) {
        e.preventDefault();
        setStarted(true);
      } else if (e.code === "Escape" && !e.repeat) {
        if (performance.now() - last < 700) setStopped(true);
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
  return (
    <Words title="That’s my home, up there">
      <p className="stop-text">{notch ? "I live in the notch at the top of your screen." : "I live at the top edge of your screen."} Two things to remember. Try them now.</p>
      <dl className="learn">
        <div>
          <dt><Keys shortcut={shortcut} lit={started} /></dt>
          <dd role="status">{started ? <span className="stays"><Check />That’s it. I’d be listening now.</span> : <>Wakes me, in any app.<span className="sr-only"> Press {spoken(shortcut)}.</span> {handsFree ? "Then just talk. I hear when you’re done, and I listen until I go home." : "Hold it while you speak."}</>}</dd>
        </div>
        <div>
          <dt><Keys shortcut="Esc+Esc" lit={stopped} /></dt>
          <dd role="status">{stopped ? <span className="stays"><Check />That’s it. I stop.</span> : "Stops me. So does moving the mouse."}</dd>
        </div>
      </dl>
      {left.length > 0 && (
        <ul className="left">
          {left.map((l) => <li key={l.stop}>{l.words} <button tabIndex={0} type="button" className="link" onClick={() => onGo(l.stop)}>{l.action}</button></li>)}
        </ul>
      )}
      <div className="stop-actions"><Button kind="primary" size="large" onClick={onFinish}>Finish</Button></div>
    </Words>
  );
}
