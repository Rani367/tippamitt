import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { t } from "../words.ts";
import { Button } from "./index.tsx";
import { FIRST, heldBy, isFirst, partsOf, read, signOf, spoken } from "./shortcut.ts";
import "./shortcut.css";

/** A shortcut drawn as the keys to press. `lit` marks keys that were pressed. Two of the same would look like keys that are held together. */
export function Keys({ shortcut, lit = false }: { shortcut: string; lit?: boolean }) {
  const parts = partsOf(shortcut);
  const isTwice = parts.length === 2 && parts[0] === parts[1];
  return (
    <span className="keys" dir="ltr" data-lit={lit || undefined}>
      <span className="sr-only">{spoken(shortcut)}</span>
      {(isTwice ? parts.slice(1) : parts).map((part, i) => (
        <kbd key={i} aria-hidden="true">{signOf(part) && <span className="keys-sign">{signOf(part)}</span>}{!["Up", "Down", "Left", "Right"].includes(part) && part}</kbd>
      ))}
      {isTwice && <span className="keys-twice" aria-hidden="true">{t("twice")}</span>}
    </span>
  );
}

export interface ShortcutFieldProps {
  label: ReactNode;
  hint?: ReactNode;
  value: string;
  /** Resolves to what went wrong, for example that another app has the shortcut, or to null. */
  onChange: (shortcut: string) => Promise<string | null>;
}

/** Press "Change", then the new keys. Esc keeps the old ones, and Tab still moves on. */
export function ShortcutField({ label, hint, value, onChange }: ShortcutFieldProps) {
  const id = useId();
  const [recording, setRecording] = useState(false);
  const [held, setHeld] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const change = useRef<HTMLButtonElement>(null);

  const stop = (): void => {
    setRecording(false);
    setHeld([]);
    requestAnimationFrame(() => change.current?.focus());
  };

  useEffect(() => {
    if (recording) box.current?.focus();
  }, [recording]);

  const choose = async (shortcut: string): Promise<void> => {
    setError(null);
    stop();
    if (spoken(shortcut) === spoken(value)) return;
    const wrong = await onChange(shortcut);
    if (wrong === null) setSaved(t("The shortcut is now {keys}.", { keys: spoken(shortcut) }));
    else setError(wrong || t("{keys} could not be set. Another app may be using it, so try different keys.", { keys: spoken(shortcut) }));
  };

  const onKeyDown = async (e: React.KeyboardEvent): Promise<void> => {
    if (e.code === "Tab" && !e.metaKey && !e.ctrlKey && !e.altKey) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.code === "Escape" && !e.metaKey) return stop();
    const press = e.nativeEvent;
    setHeld(heldBy(press));
    const reading = read(press);
    if (!reading) return;
    if (!reading.ok) return setError(reading.why);
    await choose(reading.shortcut);
  };

  return (
    <div className="shortcut">
      <div className="shortcut-words">
        <span className="field-label" id={id}>{label}</span>
        {hint && <span className="field-hint" id={`${id}h`}>{hint}</span>}
        <span role="alert" className={error ? "field-error" : undefined}>{error}</span>
        <span role="status" className="sr-only">{saved}</span>
      </div>
      {recording ? (
        <div className="shortcut-row" onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) { setRecording(false); setHeld([]); } }}>
          <div ref={box} className="shortcut-box" role="textbox" aria-readonly="true" tabIndex={0} aria-label={t("Press the new shortcut. Escape keeps the old one.")} onKeyDown={(e) => void onKeyDown(e)} onKeyUp={(e) => setHeld(heldBy(e.nativeEvent))}>
            {held.length ? <Keys shortcut={held.join("+")} /> : t("Press the new keys")}
          </div>
          {/* No key goes with two taps, so they cannot be recorded like the others. */}
          {!isFirst(value) && <Button kind="plain" onMouseDown={(e) => e.preventDefault()} onClick={() => void choose(FIRST)}>{t("Use Control twice")}</Button>}
          <Button kind="plain" onMouseDown={(e) => e.preventDefault()} onClick={stop}>{t("Keep the old one")}</Button>
        </div>
      ) : (
        <div className="shortcut-row">
          <Keys shortcut={value} />
          <Button ref={change} aria-describedby={id} onClick={() => { setError(null); setSaved(""); setRecording(true); }}>{t("Change")}</Button>
        </div>
      )}
    </div>
  );
}
