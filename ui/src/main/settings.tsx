import { type ReactNode, useState } from "react";
import { type AskMe, bridge, type PermissionKind, type Permissions, type Settings, type TextSize } from "../shared/index.ts";
import { Button, type Option, Segmented, Switch } from "../shared/controls/index.tsx";
import { ShortcutField } from "../shared/controls/shortcut.tsx";
import { paneOf } from "../onboarding/permission.ts";
import { type SettingsHandle, useLoaded, usePermissions } from "./data.ts";
import { Failed, Heading, Mark, Waiting } from "./parts.tsx";

const PACE: Record<Settings["pace"], string> = {
  deliberate: "Slow enough to follow along.",
  balanced: "Quick, and you still see each step.",
  fast: "Flat out.",
};

const MODE: Record<Settings["engine_mode"], string> = {
  steady: "Best at hitting the right button.",
  fast: "Quicker answers, and a few more wrong buttons.",
};

const ASK: Record<AskMe, string> = {
  never: "Tip gets on with it. Something final you didn’t mention comes with a two-second heads-up.",
  surprises: "Tip does what you ask. Before sending, buying or deleting for good you get a two-second heads-up. Tip only asks about something final that wasn’t your idea.",
  always: "Tip asks before sending, buying, deleting for good or installing.",
};
const ASKS: readonly Option<AskMe>[] = [{ value: "never", label: "Never" }, { value: "surprises", label: "Only about surprises" }, { value: "always", label: "Before anything final" }];

const SIZES: readonly Option<TextSize>[] = [{ value: "normal", label: "Normal" }, { value: "large", label: "Large" }, { value: "larger", label: "Larger" }];

const Group = ({ title, children }: { title: string; children: ReactNode }) => <section className="group"><h2>{title}</h2>{children}</section>;

export function SettingsPage({ handle, onRestart }: { handle: SettingsHandle; onRestart: () => void }) {
  const { settings: s, slow, failed, reload, save } = handle;
  const permissions = usePermissions();
  const { value: mac } = useLoaded(() => bridge.hardware());
  const [error, setError] = useState<string | null>(null);

  if (failed && !s) return <><Heading title="Settings" /><Failed what="Your settings" retry={reload} /></>;
  if (!s) return <><Heading title="Settings" /><Waiting slow={slow} what="your settings" /></>;

  const change = (patch: Partial<Settings>) => async (): Promise<void> => {
    setError(null);
    const wrong = await save(patch);
    if (wrong !== null) setError(wrong || "That could not be saved. Try again.");
  };
  const flip = (key: "hands_free" | "spoken_replies" | "sounds" | "open_at_login" | "keep_history") => (on: boolean): void => void change({ [key]: on })();
  const tour = async (): Promise<void> => {
    const wrong = await save({ onboarded: false, onboarding_step: 0 });
    if (wrong === null) onRestart();
    else setError(wrong || "The tour did not start. Try again.");
  };
  const uninstall = async (): Promise<void> => {
    setError(null);
    try {
      await bridge.uninstall();
    } catch (cause) {
      setError(typeof cause === "string" && cause ? cause : "Something was left behind. Try again.");
    }
  };

  return (
    <>
      <Heading title="Settings" />
      {error && <p className="problem" role="alert">{error}</p>}
      <Group title="Talking to Tip">
        <ShortcutField label="Shortcut" hint="Wakes Tip in any app." value={s.shortcut} onChange={(shortcut) => save({ shortcut })} />
        <Switch label="Hands-free" hint="Wake Tip once and just talk. The microphone closes when Tip leaves, or after half a minute of silence. Turned off, you hold the shortcut while you speak." checked={s.hands_free} onChange={flip("hands_free")} />
        <Switch label="Spoken replies" hint="Tip answers out loud, too." checked={s.spoken_replies} onChange={flip("spoken_replies")} />
        <Switch label="Sounds" hint="Short taps when Tip listens, needs you, finishes or stops." checked={s.sounds} onChange={flip("sounds")} />
      </Group>
      <Group title="While Tip works">
        <div className="pace">
          <Segmented label="Ask me" value={s.ask_me} options={ASKS} onChange={(ask_me) => void change({ ask_me })()} />
          <p className="field-hint" role="status">{ASK[s.ask_me]}</p>
        </div>
        <div className="pace">
          <Segmented label="Pace" value={s.pace} options={[{ value: "deliberate", label: "Deliberate" }, { value: "balanced", label: "Balanced" }, { value: "fast", label: "Fast" }]} onChange={(pace) => void change({ pace })()} />
          <p className="field-hint" role="status">{PACE[s.pace]}</p>
        </div>
        {mac?.engine_modes && (
          <div className="pace">
            <Segmented label="Answers" value={s.engine_mode} options={[{ value: "steady", label: "Steady" }, { value: "fast", label: "Fast" }]} onChange={(engine_mode) => void change({ engine_mode })()} />
            <p className="field-hint" role="status">{MODE[s.engine_mode]} Switching reloads the model.</p>
          </div>
        )}
      </Group>
      <Group title="On this Mac">
        <div className="pace">
          <Segmented label="Text size" value={s.text_size} options={SIZES} onChange={(text_size) => void change({ text_size })()} />
          <p className="field-hint">Here and at the notch. Command + and Command − work, too.</p>
        </div>
        <Switch label="Open at login" hint="Tip is ready when you are." checked={s.open_at_login} onChange={flip("open_at_login")} />
        <Switch label="Keep activity" hint="What you asked for and what got done. It stays on this Mac." checked={s.keep_history} onChange={flip("keep_history")} />
      </Group>
      {permissions && <Group title="What macOS allows"><Allowed permissions={permissions} onError={setError} /></Group>}
      <Group title="Tippamitt">
        <div className="act"><p><b>The tour</b><span className="field-hint">Meet Tip again.</span></p><Button onClick={() => void tour()}>Repeat the tour</Button></div>
        <div className="act"><p><b>Uninstall</b><span className="field-hint">Removes the app, its models, settings and activity.</span></p><Button onClick={() => void uninstall()}>Uninstall Tippamitt</Button></div>
      </Group>
    </>
  );
}

const WHAT: Record<PermissionKind, string> = { microphone: "Hear you", screen: "See the screen", control: "Use your Mac" };

function Allowed({ permissions, onError }: { permissions: Permissions; onError: (words: string) => void }) {
  return (
    <ul className="allowed">
      {(["microphone", "screen", "control"] as const).map((kind) => {
        const state = permissions[kind];
        const on = state === "granted" || state === "some_apps";
        return (
          <li key={kind}>
            <Mark kind={on ? "ok" : "no"} />
            <p><b>{WHAT[kind]}</b><span className="field-hint">{paneOf(kind, permissions)}: {state === "some_apps" ? "on for the apps you chose" : on ? "on" : "off"}</span></p>
            <Button onClick={() => void bridge.openPermissionSettings(kind).catch(() => onError("System Settings did not open. Open it yourself and go to Privacy & Security."))}>{on ? "Change" : "Turn on"}<span className="sr-only"> {paneOf(kind, permissions)}</span></Button>
          </li>
        );
      })}
    </ul>
  );
}
