import { type ButtonHTMLAttributes, type InputHTMLAttributes, type ReactNode, type Ref, type TextareaHTMLAttributes, useEffect, useId, useRef } from "react";
import { bridge } from "../index.ts";
import "./controls.css";

/*
 * Every control in this app says tabIndex={0}. Without it, a WKWebView only lets Tab reach text fields and
 * pop-up menus unless the person has turned on Keyboard Navigation in System Settings, which is off by
 * default. Links, buttons, switches and radio buttons would be out of reach. src/keyboard.test.ts checks it.
 */

const join = (...names: (string | false | undefined)[]): string => names.filter(Boolean).join(" ");

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** One primary button for each view at most. */
  kind?: "primary" | "normal" | "plain";
  size?: "normal" | "large";
  ref?: Ref<HTMLButtonElement>;
}

export function Button({ kind = "normal", size = "normal", className, type = "button", ...rest }: ButtonProps) {
  return <button tabIndex={0} type={type} className={join("btn", kind !== "normal" && `is-${kind}`, size === "large" && "is-large", className)} {...rest} />;
}

/** The loudspeaker takes a moment to open, which a sound must not. */
const ready = (): void => void bridge.moment({ type: "ready" }).catch(() => {});

export interface SwitchProps {
  label: ReactNode;
  hint?: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}

export function Switch({ label, hint, checked, onChange, disabled }: SwitchProps) {
  const id = useId();
  return (
    <div className="switch">
      <span className="switch-words">
        <label className="field-label" htmlFor={id}>{label}</label>
        {hint && <span className="field-hint" id={`${id}h`}>{hint}</span>}
      </span>
      <input tabIndex={0} id={id} type="checkbox" role="switch" checked={checked} disabled={disabled} aria-describedby={hint ? `${id}h` : undefined} onPointerDown={ready} onKeyDown={ready} onChange={(e) => {
        const on = e.currentTarget.checked;
        void bridge.moment({ type: "switch", on }).catch(() => {});
        onChange(on);
      }} />
    </div>
  );
}

export interface Option<T extends string> { value: T; label: string }

export interface SelectProps<T extends string> {
  label: ReactNode;
  /** Keep the label for VoiceOver only, when the row already names it. */
  hideLabel?: boolean;
  hint?: ReactNode;
  value: T;
  options: readonly Option<T>[];
  onChange: (value: T) => void;
  disabled?: boolean;
}

export function Select<T extends string>({ label, hideLabel, hint, value, options, onChange, disabled }: SelectProps<T>) {
  const id = useId();
  return (
    <div className="field">
      <label className={hideLabel ? "sr-only" : "field-label"} htmlFor={id}>{label}</label>
      <span className="select-box">
        <select tabIndex={0} id={id} className="select" value={value} disabled={disabled} aria-describedby={hint ? `${id}h` : undefined} onChange={(e) => {
          const picked = options.find((o) => o.value === e.currentTarget.value);
          if (picked) onChange(picked.value);
        }}>
          {options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
        </select>
      </span>
      {hint && <span className="field-hint" id={`${id}h`}>{hint}</span>}
    </div>
  );
}

export interface SegmentedProps<T extends string> {
  label: ReactNode;
  hideLabel?: boolean;
  value: T;
  options: readonly Option<T>[];
  onChange: (value: T) => void;
}

/** One choice out of two to four. Real radio buttons, so arrow keys and VoiceOver work as people expect. */
export function Segmented<T extends string>({ label, hideLabel, value, options, onChange }: SegmentedProps<T>) {
  const name = useId();
  return (
    <fieldset className="segmented">
      <legend className={hideLabel ? "sr-only" : undefined}>{label}</legend>
      <span className="segmented-row">
        {options.map((o) => (
          <label key={o.value}>
            <input tabIndex={0} type="radio" name={name} value={o.value} checked={o.value === value} onChange={() => onChange(o.value)} />
            {o.label}
          </label>
        ))}
      </span>
    </fieldset>
  );
}

/** The first letter decides on which side a text begins. An empty field stays on the side of the interface. */
const sideOf = (value: unknown): "auto" | undefined => (value ? "auto" : undefined);

export interface TextFieldProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "onChange"> {
  label: ReactNode;
  hideLabel?: boolean;
  hint?: ReactNode;
  /** What is wrong and what to do about it. */
  error?: ReactNode;
  onChange: (value: string) => void;
  ref?: Ref<HTMLInputElement>;
}

export function TextField({ label, hideLabel, hint, error, onChange, className, ...rest }: TextFieldProps) {
  const id = useId();
  const described = join(hint ? `${id}h` : undefined, error ? `${id}e` : undefined);
  return (
    <div className="field">
      <label className={hideLabel ? "sr-only" : "field-label"} htmlFor={id}>{label}</label>
      <input tabIndex={0} type="text" dir={sideOf(rest.value)} {...rest} id={id} className={join("input", className)} aria-invalid={error ? true : undefined} aria-describedby={described || undefined} onChange={(e) => onChange(e.currentTarget.value)} />
      {hint && <span className="field-hint" id={`${id}h`}>{hint}</span>}
      <span role="alert" id={`${id}e`} className={error ? "field-error" : undefined}>{error}</span>
    </div>
  );
}

export interface TextAreaProps extends Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "onChange"> {
  label: ReactNode;
  hint?: ReactNode;
  onChange: (value: string) => void;
}

export function TextArea({ label, hint, onChange, className, ...rest }: TextAreaProps) {
  const id = useId();
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>{label}</label>
      <textarea tabIndex={0} dir={sideOf(rest.value)} {...rest} id={id} className={join("input", "is-tall", className)} aria-describedby={hint ? `${id}h` : undefined} onChange={(e) => onChange(e.currentTarget.value)} />
      {hint && <span className="field-hint" id={`${id}h`}>{hint}</span>}
    </div>
  );
}

export interface DialogProps {
  open: boolean;
  title: ReactNode;
  children?: ReactNode;
  /** Buttons, safe one first. Mark it with `data-safe` and it gets the focus. */
  actions: ReactNode;
  /** Also called for Esc. */
  onClose: () => void;
}

/** A native modal dialog: focus stays inside, Esc closes, and focus goes back where it came from. */
export function Dialog({ open, title, children, actions, onClose }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      (dialog.querySelector<HTMLElement>("[data-safe]") ?? dialog.querySelector<HTMLElement>("h2"))?.focus();
    } else if (!open && dialog.open) dialog.close();
  }, [open]);
  return (
    <dialog ref={ref} className="dialog" aria-labelledby={id} onCancel={(e) => { e.preventDefault(); onClose(); }}>
      <h2 id={id} tabIndex={-1}>{title}</h2>
      <div className="dialog-body">{children}</div>
      <div className="dialog-actions">{actions}</div>
    </dialog>
  );
}
