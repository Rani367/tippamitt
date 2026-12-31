import { type ReactNode, useEffect, useState } from "react";
import { type AskMe, bridge, type Permissions, type Settings, type SpeechLanguage, type TextSize, type Tongue } from "../shared/index.ts";
import { Button, Dialog, type Option, Segmented, Select, Switch } from "../shared/controls/index.tsx";
import { ShortcutField } from "../shared/controls/shortcut.tsx";
import { useFocusNext } from "../shared/controls/keep-focus.ts";
import { isFirst, spoken } from "../shared/controls/shortcut.ts";
import { forced } from "../shared/tongue.ts";
import { locale, OFFERED, t, TONGUES } from "../shared/words.ts";
import { allowed, paneOf, VITAL } from "../onboarding/permission.ts";
import { sentence, type SettingsHandle, turnOn, useLoaded, usePermissions } from "./data.ts";
import { list } from "./format.ts";
import { Failed, Heading, Mark, Problem, Waiting } from "./parts.tsx";

const asks = (): Option<AskMe>[] => [{ value: "never", label: t("Never") }, { value: "surprises", label: t("Only about surprises") }, { value: "always", label: t("Before anything final") }];

function askWords(ask: AskMe): string {
  switch (ask) {
    case "never": return t("Tip gets on with it. Something final you didn’t mention comes with a two-second heads-up.");
    case "surprises": return t("Tip does what you ask. Before sending, buying or deleting for good you get a two-second heads-up. Tip only asks about something final that wasn’t your idea.");
    case "always": return t("Tip asks before sending, buying, deleting for good or installing.");
  }
}

const sizes = (): Option<TextSize>[] => [{ value: "normal", label: t("Normal") }, { value: "large", label: t("Large") }, { value: "larger", label: t("Larger") }];

/** In a browser with ?lang=he the unfinished languages can be looked at, too. */
const offered = (): readonly Tongue[] => (forced() ? (Object.keys(TONGUES) as Tongue[]) : OFFERED);

const Group = ({ title, children }: { title: string; children: ReactNode }) => <section className="group"><h2>{title}</h2>{children}</section>;
const Act = ({ title, hint, children }: { title: string; hint: string; children: ReactNode }) => <div className="act"><p><b>{title}</b><span className="field-hint">{hint}</span></p>{children}</div>;

export function SettingsPage({ handle, onRestart, onAbout }: { handle: SettingsHandle; onRestart: () => void; onAbout: (details: boolean) => void }) {
  const { settings: s, slow, failed, reload, save } = handle;
  const permissions = usePermissions();
  const { value: languages, reload: askAgain } = useLoaded(() => bridge.speechLanguages());
  const isComing = languages?.some((l) => l.state === "adding") ?? false;
  useEffect(() => {
    if (!isComing) return;
    const timer = setInterval(askAgain, COMES);
    return () => clearInterval(timer);
  }, [isComing, askAgain]);
  const [error, setError] = useState<string | null>(null);
  const [forgetting, setForgetting] = useState(false);
  const [forgotten, setForgotten] = useState(false);
  const focusNext = useFocusNext();

  if (failed && !s) return <><Heading title={t("Settings")} /><Failed title={t("Your settings could not be loaded")} retry={reload} /></>;
  if (!s) return <><Heading title={t("Settings")} /><Waiting slow={slow} /></>;

  const change = (patch: Partial<Settings>) => async (): Promise<void> => {
    setError(null);
    const wrong = await save(patch);
    if (wrong !== null) setError(wrong || t("That could not be saved. Try again."));
  };
  const flip = (key: "hands_free" | "spoken_replies" | "sounds" | "music" | "open_at_login" | "keep_history") => (on: boolean): void => void change({ [key]: on })();
  const tour = async (): Promise<void> => {
    setError(null);
    // It stays finished: whoever leaves the tour halfway has the app the next time, and not the tour.
    const wrong = await save({ onboarding_step: 0 });
    if (wrong === null) onRestart();
    else setError(wrong || t("The tour did not start. Try again."));
  };
  const attempt = async (action: () => Promise<void>): Promise<boolean> => {
    setError(null);
    try {
      await action();
      return true;
    } catch (cause) {
      setError(sentence(cause) || t("Something was left behind. Try again."));
      return false;
    }
  };
  const forget = async (): Promise<void> => {
    setForgetting(false);
    const isDone = await attempt(async () => {
      await bridge.saveMemory({ instructions: "", notes: [] });
      for (const routine of await bridge.routines()) await bridge.removeRoutine(routine.id);
      await bridge.clearHistory();
    });
    if (isDone) focusNext(".forgotten");
    setForgotten(isDone);
  };
  const heard = understood(languages);
  const missing = permissions ? VITAL.filter((kind) => !allowed(permissions[kind])) : [];

  return (
    <>
      <Heading title={t("Settings")} />
      <Problem words={error} />
      {permissions && missing.length > 0 && <Group title={t("macOS is holding Tip back")}><Missing kinds={missing} permissions={permissions} onError={setError} /></Group>}
      <Group title={t("Talking to Tip")}>
        <p className="field-hint">{t("Talk or type, whichever you like. When you type, the microphone turns off until you press its button in the field.")}</p>
        <ShortcutField label={t("Shortcut")} hint={s.shortcut_before ? t("Wakes Tip in any app. Something else on this Mac uses {keys}, so Tip took this one.", { keys: spoken(s.shortcut_before) }) : t("Wakes Tip in any app.")} value={s.shortcut} onChange={(shortcut) => save({ shortcut })} />
        <Switch label={t("Keep listening")} hint={`${t("Press the shortcut once and just talk. The microphone closes when Tip leaves, or after half a minute of silence. Turned off, you press again when you’re done.")} ${isFirst(s.shortcut) ? t("You can also hold the second press while you talk.") : t("You can also hold the shortcut while you talk.")}`} checked={s.hands_free} onChange={flip("hands_free")} />
        <Switch label={t("Tip’s voice")} hint={t("Tip answers out loud, too.")} checked={s.spoken_replies} onChange={flip("spoken_replies")} />
        <Switch label={t("Sounds")} hint={t("You hear when Tip listens, needs you, finishes or stops.")} checked={s.sounds} onChange={flip("sounds")} />
        <Switch label={t("Music")} hint={t("It plays while Tip shows you around.")} checked={s.music} onChange={flip("music")} />
      </Group>
      {(heard || offered().length > 1) && (
        <Group title={t("Languages")}>
          {heard && <p className="field-hint" role="status">{heard}</p>}
          {offered().length > 1 && (
            <Select label={t("Tippamitt in")} value={s.language ?? "mac"} options={[{ value: "mac", label: t("Same as macOS") }, ...offered().map((code) => ({ value: code, label: TONGUES[code] }))]}
              onChange={(code) => void change({ language: code === "mac" ? null : code })()} />
          )}
        </Group>
      )}
      <Group title={t("While Tip works")}>
        <div className="pace">
          <Segmented label={t("Ask me")} value={s.ask_me} options={asks()} onChange={(ask_me) => void change({ ask_me })()} />
          <p className="field-hint" role="status">{askWords(s.ask_me)}</p>
        </div>
      </Group>
      <Group title={t("On this Mac")}>
        <div className="pace">
          <Segmented label={t("Text size")} value={s.text_size} options={sizes()} onChange={(text_size) => void change({ text_size })()} />
          <p className="field-hint">{t("Here and at the notch. Command + and Command − work, too.")}</p>
        </div>
        <Switch label={t("Open at login")} hint={t("Tip is ready when you are.")} checked={s.open_at_login} onChange={flip("open_at_login")} />
      </Group>
      <Group title={t("What Tip remembers")}>
        <Switch label={t("Keep activity")} hint={t("What you asked for and what got done. It stays on this Mac.")} checked={s.keep_history} onChange={flip("keep_history")} />
        <Act title={t("Forget everything")} hint={forgotten ? "" : t("Your notes, your routines and the list of what Tip did.")}>
          {forgotten ? <p className="forgotten" role="status" tabIndex={-1}>{t("Forgotten.")}</p> : <Button onClick={() => setForgetting(true)}>{t("Forget everything")}</Button>}
        </Act>
      </Group>
      <Group title={t("Tippamitt")}>
        <Act title={t("The tour")} hint={t("Meet Tip again.")}><Button onClick={() => void tour()}>{t("Repeat the tour")}</Button></Act>
        <Act title={t("About")} hint={t("Who made the parts that Tip is built with.")}><Button onClick={(e) => onAbout(e.altKey)}>{t("About Tippamitt")}</Button></Act>
        <Act title={t("Remove")} hint={t("Removes the app and everything it keeps on this Mac.")}><Button onClick={() => void attempt(() => bridge.uninstall())}>{t("Remove Tippamitt")}</Button></Act>
      </Group>
      <Dialog open={forgetting} title={t("Forget everything?")} onClose={() => setForgetting(false)} actions={<>
        <Button data-safe onClick={() => setForgetting(false)}>{t("Keep it")}</Button>
        <Button kind="primary" onClick={() => void forget()}>{t("Forget everything")}</Button>
      </>}>
        <p>{t("Your notes, your routines and the list of what Tip did go for good. This cannot be undone.")}</p>
      </Dialog>
    </>
  );
}

/** How often to look whether a language that is on its way has come, in milliseconds. */
const COMES = 10_000;

/** Nobody picks a language to speak in. This only says which ones Tip understands. */
function understood(languages: readonly SpeechLanguage[] | null): string {
  const names = new Intl.DisplayNames(locale(), { type: "language" });
  const named = (state: SpeechLanguage["state"]): string[] => [...new Set(languages?.filter((l) => l.state === state).map((l) => names.of(l.code.split(/[-_]/)[0]!) ?? l.name))];
  const ready = named("ready");
  const coming = named("adding");
  return [
    ready.length === 1 && t("Tip understands {languages}.", { languages: list(ready) }),
    ready.length > 1 && t("Tip understands {languages}. Speak whichever you like.", { languages: list(ready) }),
    coming.length > 0 && t("{languages} will be ready in a moment.", { languages: list(coming) }),
  ].filter(Boolean).join(" ");
}

type Vital = (typeof VITAL)[number];

function Missing({ kinds, permissions, onError }: { kinds: readonly Vital[]; permissions: Permissions; onError: (words: string) => void }) {
  const what: Record<Vital, string> = { screen: t("Tip can’t see the screen"), control: t("Tip can’t use your Mac") };
  const open = (kind: Vital): void => void turnOn(kind, permissions[kind] === "unknown").catch(() => onError(t("System Settings did not open. Open it yourself and go to Privacy & Security.")));
  const where = (kind: Vital): string => {
    const pane = t(paneOf(kind, permissions));
    // Since macOS 27.3 that page is a list to add to, without a switch.
    return kind === "control" && permissions.per_app_control ? t("Press + under “{pane}”, and choose Tippamitt.", { pane }) : t("Turn on Tippamitt under “{pane}”.", { pane });
  };
  const reopen = (): void => void bridge.restart().catch(() => onError(t("That did not work. Quit Tippamitt, and open it again.")));
  return (
    <ul className="missing">
      {kinds.map((kind) => (
        <li key={kind}>
          <Mark kind="no" />
          <p><b>{what[kind]}</b><span className="field-hint">{where(kind)}</span></p>
          {/* macOS shows an app the screen only after it was opened again. */}
          {kind === "screen" && <Button kind="plain" onClick={reopen}>{t("It’s on already")}</Button>}
          <Button onClick={() => open(kind)}>{t("Open System Settings")}<span className="sr-only"> {t(paneOf(kind, permissions))}</span></Button>
        </li>
      ))}
    </ul>
  );
}
