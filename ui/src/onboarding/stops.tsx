import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import type { Models } from "../main/data.ts";
import { downloadWords, gigabytes, list, share, size } from "../main/format.ts";
import { bridge, type AppEntry, type Hardware, type Model, type PermissionKind, type Permissions } from "../shared/index.ts";
import { Button, TextField } from "../shared/controls/index.tsx";
import { useKeepFocus } from "../shared/controls/keep-focus.ts";
import { Keys } from "../shared/controls/shortcut.tsx";
import { matches, spoken } from "../shared/controls/shortcut.ts";
import { VoiceText } from "../shared/voice-text.ts";
import type { Climb } from "./climb.ts";
import { OverrideGuide, SwitchGuide } from "./guide.tsx";
import { allowed, KINDS, LATE_MS, paneOf, viewOf } from "./permission.ts";

export const Check = (): ReactNode => <svg className="mark" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.6L6.4 12L13 4.6" /></svg>;

/** Heading, words and actions of one stop. The heading takes the focus when the camera moves on. */
export function Words({ title, hero = false, children }: { title: string; hero?: boolean; children?: ReactNode }) {
  return <><h1 tabIndex={-1} className={hero ? "is-hero" : undefined}>{title}</h1>{children}</>;
}

const best = (models: Model[] | null): Model | undefined =>
  models?.find((m) => m.active) ?? models?.find((m) => m.state !== "available") ?? models?.find((m) => m.recommended && m.fits) ?? models?.find((m) => m.fits);

// ---- 1. Foot of the tree -----------------------------------------------------------------------

export function Foot({ onNext }: { onNext: () => void }) {
  return (
    <Words title="Hi, I’m Tip." hero>
      <p className="stop-lead">I can use your Mac for you.</p>
      <p className="stop-text">Say what you want done. I show you each move before I make it, and I stop the moment you touch the mouse.</p>
      <div className="stop-actions"><Button kind="primary" size="large" onClick={onNext}>Climb up</Button></div>
    </Words>
  );
}

// ---- 2. It stays here --------------------------------------------------------------------------

export function Stays({ models, onNext }: { models: Models; onNext: () => void }) {
  const model = best(models.models) ?? models.models?.[0];
  return (
    <Words title="It all stays on this Mac">
      <p className="stop-text">I listen, look and think with a model that runs right here.</p>
      <dl className="facts">
        <div>
          <dt>Comes in, once</dt>
          <dd>
            {model ? <><b>{model.name}</b>, {size(model.download_bytes)}, from <span className="source">{model.source}</span>. Its licence is {model.license}.</> : models.failed ? <>The model. I could not read its details. <Button kind="plain" onClick={models.reload}>Try again</Button></> : "Looking up the model"}
          </dd>
        </div>
        <div>
          <dt>Goes out</dt>
          <dd className="stays"><Check />Nothing. There is no account, and I don’t report back.</dd>
        </div>
        <div>
          <dt>I keep</dt>
          <dd>A list of what you asked for, which you can turn off. No sound and no pictures of your screen.</dd>
        </div>
      </dl>
      <p className="stop-note">After the download I don’t use the network myself. Apps I open for you, like Mail, still do.</p>
      <div className="stop-actions"><Button kind="primary" size="large" onClick={onNext}>Climb on</Button></div>
    </Words>
  );
}

// ---- 3. A model for this Mac -------------------------------------------------------------------

export interface Machine { value: Hardware | null; failed: boolean; reload: () => void }

export function Bar({ value, label }: { value: number; label: string }) {
  return <div className="bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(value * 100)}><i style={{ transform: `scaleX(${value})` }} /></div>;
}

export function ModelStop({ models, machine, onNext }: { models: Models; machine: Machine; onNext: () => void }) {
  const [picked, setPicked] = useState<string | null>(null);
  const name = useId();
  const row = useKeepFocus();
  const mac = machine.value;
  const all = models.models;

  if (machine.failed || (models.failed && !all)) {
    return (
      <Words title="A model for this Mac">
        <p className="stop-text" role="alert">I could not read what this Mac has. You can try again, or climb on and pick a model later under Models.</p>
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
        <p className="stop-text">Tippamitt needs a Mac with Apple silicon. You can still look around, but I won’t be able to do anything here.</p>
        <div className="stop-actions"><Button kind="primary" size="large" onClick={onNext}>Look around</Button></div>
      </Words>
    );
  }

  const fits = all.filter((m) => m.fits).sort((a, b) => Number(b.recommended) - Number(a.recommended));
  const big = all.length - fits.length;
  const model = fits.find((m) => m.id === picked) ?? best(fits);
  const progress = model && models.progress.get(model.id);
  const need = model ? (model.download_bytes - (progress?.done_bytes ?? 0)) / 1e9 : 0;
  const cramped = model !== undefined && model.state === "available" && need > mac.free_disk_gb;
  const fetch = (m: Model): void => void models.run(() => bridge.downloadModel(m.id), "The download could not start.");

  return (
    <Words title="A model for this Mac">
      <p className="stop-text">This is {/^[aeiou]/i.test(mac.chip) ? "an" : "a"} {mac.chip} with {mac.memory_gb} GB of memory. {model?.recommended ? mac.expectation : ""}</p>
      {fits.length > 0 && (
        <fieldset className="models">
          <legend className="sr-only">Model</legend>
          {fits.map((m) => (
            <label key={m.id}>
              <input tabIndex={0} type="radio" name={name} checked={m.id === model?.id} onChange={() => setPicked(m.id)} />
              <span>
                <b>{m.name}</b>{m.recommended && <span className="models-pick">My pick for this Mac</span>}
                <span className="models-note">{m.note}</span>
                <span className="models-note">{size(m.download_bytes)} from {m.source}. {m.license}. Uses {gigabytes(m.memory_gb)} of memory.</span>
              </span>
            </label>
          ))}
        </fieldset>
      )}
      <p className="stop-note">
        {big > 0 && `${big === 1 ? "One larger model needs" : `${big} larger models need`} more memory than this Mac has. `}
        <button tabIndex={0} type="button" className="link" onClick={() => void models.run(async () => { const m = await bridge.addLocalModel(); if (m) setPicked(m.id); }, "That file could not be added. It has to be a GGUF model.")}>Use a model file I already have</button>
      </p>
      {model && model.state !== "available" && (
        <div className="stop-progress">
          {model.state !== "ready" && <Bar value={progress ? share(progress) : 0} label={`Download of ${model.name}`} />}
          <p className={model.state === "failed" ? "stop-error" : undefined}>{model.state === "ready" && <Check />}{downloadWords(model, progress)}</p>
        </div>
      )}
      {cramped && <p className="stop-error" role="alert">This needs {size(model.download_bytes)} and the disk has {mac.free_disk_gb} GB free. Make room and check again, or pick a smaller model.</p>}
      {models.error && <p className="stop-error" role="alert">{models.error}</p>}
      <div className="stop-actions" ref={row}>
        {model?.state === "available" && (cramped
          ? <Button size="large" onClick={machine.reload}>Check again</Button>
          : <Button kind="primary" size="large" onClick={() => fetch(model)}>Download {size(model.download_bytes)}</Button>)}
        {(model?.state === "paused" || model?.state === "failed") && <Button size="large" onClick={() => fetch(model)}>Carry on downloading</Button>}
        {model?.state === "downloading" && <Button size="large" onClick={() => void models.run(() => bridge.pauseDownload(model.id), "The download could not be paused.")}>Pause</Button>}
        {model && model.state !== "available" && <Button kind="primary" size="large" onClick={onNext}>Climb on</Button>}
      </div>
      {model && ["downloading", "queued"].includes(model.state) && <p className="stop-note">It carries on while we climb.</p>}
    </Words>
  );
}

// ---- 4. Three permissions ----------------------------------------------------------------------

const ASKS: Record<PermissionKind, { title: string; on: string; why: string; allow: string; without: string }> = {
  microphone: {
    title: "May I hear you?", on: "I can hear you", allow: "Allow the microphone",
    why: "I listen only after you start me. Your words become text on this Mac, and the sound is thrown away.",
    without: "Without it, you can type to me instead.",
  },
  screen: {
    title: "May I see the screen?", on: "I can see the screen", allow: "Allow screen recording",
    why: "I look at the window I am working in, so that I press the right thing. Pictures are never saved.",
    without: "Without it, I can only use apps that describe their buttons to me. macOS may ask to quit and reopen Tippamitt. That is fine, I keep your place.",
  },
  control: {
    title: "May I use your apps?", on: "I can use your apps", allow: "Open System Settings",
    why: "This one lets me press buttons and type. Without it I can only look.",
    without: "",
  },
};

export interface PermissionProps {
  kind: PermissionKind;
  permissions: Permissions | null;
  /** The stop in view. The others keep still. */
  current: boolean;
  onNext: () => void;
}

export function Permission({ kind, permissions, current, onNext }: PermissionProps) {
  const [asked, setAsked] = useState(false);
  const [waited, setWaited] = useState(0);
  const [whole, setWhole] = useState(false);
  const [failed, setFailed] = useState(false);
  const [apps, setApps] = useState<AppEntry[]>([]);
  const before = useRef<boolean | null>(null);
  const row = useKeepFocus();
  const next = useRef(onNext);
  next.current = onNext;
  const words = ASKS[kind];
  const state = permissions?.[kind] ?? "unknown";
  const view = viewOf(state, asked, waited);
  const on = view === "on";

  // A grant that arrives while the person is here moves on by itself. One from before does not.
  useEffect(() => {
    if (!permissions || !current) return;
    before.current ??= on;
    if (!on || before.current) return;
    const timer = setTimeout(() => next.current(), 1600);
    return () => clearTimeout(timer);
  }, [permissions, on, current]);

  useEffect(() => {
    if (!asked || on) return;
    const timer = setTimeout(() => setWaited(LATE_MS), LATE_MS);
    return () => clearTimeout(timer);
  }, [asked, on]);

  useEffect(() => {
    if (kind === "control" && state === "some_apps") void bridge.apps().then((all) => setApps(all.filter((a) => a.allowed_by_macos)), () => {});
  }, [kind, state]);

  if (!permissions) return <Words title={words.title}><p className="stop-text" role="status">Checking what is allowed</p></Words>;
  const pane = paneOf(kind, permissions);

  const ask = async (): Promise<void> => {
    setAsked(true);
    setFailed(false);
    try {
      await bridge.requestPermission(kind);
      if (kind === "control") await bridge.openPermissionSettings(kind);
    } catch {
      setFailed(true);
    }
  };
  const settings = (): void => {
    setAsked(true);
    void bridge.openPermissionSettings(kind).catch(() => setFailed(true));
  };

  if (on) {
    return (
      <Words title={words.on}>
        <p className="stop-text stays" role="status">
          <Check />
          {state === "some_apps" ? apps.length > 0 ? `macOS allows ${list([...apps.slice(0, 5).map((a) => a.name), ...(apps.length > 5 ? [`${apps.length - 5} more`] : [])])}. You can add others at any time.` : "macOS allows the apps you chose. You can add others at any time." : `${pane} is on.`}
        </p>
        <div className="stop-actions" ref={row}><Button kind="primary" size="large" onClick={onNext}>Climb on</Button></div>
      </Words>
    );
  }

  const override = kind === "control" && permissions.per_app_control;
  const guide = override ? <OverrideGuide key={String(whole)} whole={whole} /> : kind === "control" || view === "denied" || view === "late" ? <SwitchGuide pane={pane} /> : null;
  const help: Record<PermissionKind, string> = {
    microphone: "Nothing has changed yet. If macOS did not ask, turn Tippamitt on in System Settings.",
    screen: "Nothing has changed yet. If Tippamitt is already on there, quit and reopen it. I keep your place.",
    control: "Nothing has changed yet. If Tippamitt is not in the list, press + and find it with Choose App… in your Applications folder.",
  };
  return (
    <Words title={words.title}>
      <p className="stop-text">{words.why}{override && !whole && <> <b>Choose a few apps</b> to begin with.</>}{override && whole && <> With the whole Mac I can work in any app, and macOS will warn you about that.</>}</p>
      {guide}
      <p className="stop-note" role="status">
        {failed ? "System Settings did not open. Open it yourself and follow the steps here." : view === "late" ? help[kind] : view === "waiting" ? kind === "control" ? "Follow the steps in System Settings. I notice when it’s on and climb on." : "macOS is asking you now. I climb on as soon as it’s allowed." : view === "denied" ? "macOS won’t ask again by itself, so this one is turned on in System Settings." : words.without}
      </p>
      <div className="stop-actions" ref={row}>
        {kind === "control" || view === "denied" || view === "late"
          ? <Button kind="primary" size="large" onClick={kind === "control" && !asked ? () => void ask() : settings}>{asked ? "Open System Settings again" : "Open System Settings"}</Button>
          : <Button kind="primary" size="large" aria-disabled={view === "waiting" || undefined} onClick={() => { if (view !== "waiting") void ask(); }}>{view === "waiting" ? "Waiting for macOS" : words.allow}</Button>}
        {override && <Button kind="plain" size="large" onClick={() => setWhole(!whole)}>{whole ? "Choose a few apps instead" : "Allow the whole Mac instead"}</Button>}
      </div>
    </Words>
  );
}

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
    void bridge.send({ type: "start_listening" }).catch(() => setProblem("The microphone did not start. Type to me instead, or check it in System Settings."));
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
      <p className="stop-text">{microphone ? "The louder you speak, the wider your words. Nothing you say here is a task yet." : "The microphone is off, so type to me. That works just as well, everywhere."}</p>
      {/* Not a live region: VoiceOver would talk into the open microphone. The answer below repeats the words. */}
      <p ref={headline} className="hello" />
      <p className="stop-text hello-answer" role="status">
        {state === "heard" && <span className="sr-only">You said: {said}. </span>}
        {state === "heard" ? "Hello to you, too. That stayed on this Mac." : state === "listening" ? quiet ? "I hear nothing yet. Check which microphone is chosen in System Settings, under Sound." : "I’m listening" : problem ?? ""}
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
  if (supported && models && !models.some((m) => m.state !== "available" && m.state !== "failed")) out.push({ stop: 2, words: "I have no model yet, so I can’t work.", action: "Pick one" });
  if (permissions) {
    KINDS.forEach((kind, i) => {
      if (allowed(permissions[kind])) return;
      out.push({ stop: 3 + i, words: { microphone: "The microphone is off. You can type to me.", screen: "I can’t see the screen, so some apps won’t work.", control: "I can’t use any apps yet." }[kind], action: "Turn it on" });
    });
  }
  return out;
}

export function Home({ shortcut, notch, left, current, onGo, onFinish }: { shortcut: string; notch: boolean; left: Missing[]; current: boolean; onGo: (stop: number) => void; onFinish: () => void }) {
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
      <p className="stop-text">{notch ? "I live in the notch at the top of your screen." : "I live at the top edge of your screen."} When there is nothing to do, you won’t see me. Two things to remember, and you can try them now.</p>
      <dl className="learn">
        <div>
          <dt><Keys shortcut={shortcut} lit={started} /></dt>
          <dd role="status">{started ? <span className="stays"><Check />That’s it. I’d be listening now.</span> : <>Wakes me, in any app.<span className="sr-only"> Press {spoken(shortcut)}</span></>}</dd>
        </div>
        <div>
          <dt><Keys shortcut="Esc+Esc" lit={stopped} /></dt>
          <dd role="status">{stopped ? <span className="stays"><Check />That’s it. Everything stops.</span> : "Press Esc twice to stop me. Moving the mouse works, too."}</dd>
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
