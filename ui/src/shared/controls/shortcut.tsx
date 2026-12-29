import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { t } from "../words.ts";
import { Button } from "./index.tsx";
import { heldBy, partsOf, read, signOf, spoken } from "./shortcut.ts";
import "./shortcut.css";

/** A shortcut drawn as the keys to press. `lit` marks keys that were pressed. */
export function Keys({ shortcut, lit = false }: { shortcut: string; lit?: boolean }) {
  return (
    <span className="keys" dir="ltr" data-lit={lit || undefined}>
      <span className="sr-only">{spoken(shortcut)}</span>
      {partsOf(shortcut).map((part, i) => (
        <kbd key={i} aria-hidden="true">{signOf(part) && <span className="keys-sign">{signOf(part)}</span>}{!["Up", "Down", "Left", "Right"].includes(part) && part}</kbd>
      ))}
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
    setError(null);
    stop();
    if (spoken(reading.shortcut) === spoken(value)) return;
    const wrong = await onChange(reading.shortcut);
    if (wrong === null) setSaved(t("The shortcut is now {keys}.", { keys: spoken(reading.shortcut) }));
    else setError(wrong || t("{keys} could not be set. Another app may be using it, so try different keys.", { keys: spoken(reading.shortcut) }));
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
        <div className="shortcut-row">
          <div ref={box} className="shortcut-box" role="textbox" aria-readonly="true" tabIndex={0} aria-label={t("Press the new shortcut. Escape keeps the old one.")} onKeyDown={(e) => void onKeyDown(e)} onKeyUp={(e) => setHeld(heldBy(e.nativeEvent))} onBlur={() => { setRecording(false); setHeld([]); }}>
            {held.length ? <Keys shortcut={held.join("+")} /> : t("Press the new keys")}
          </div>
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
