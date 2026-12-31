import { Fragment, memo, type ReactNode, useCallback, useEffect, useId, useRef, useState } from "react";
import { type AppEntry, bridge, type Routine, type Schedule } from "../shared/index.ts";
import { Button, Dialog, Switch, TextField } from "../shared/controls/index.tsx";
import { useFocusNext } from "../shared/controls/keep-focus.ts";
import { t } from "../shared/words.ts";
import { AppIcon } from "./app-icon.tsx";
import { sentence, useLoaded, useTongue } from "./data.ts";
import { dayName, lastRun, rhythm, week } from "./format.ts";
import { Erased, Failed, Heading, Problem, Sentence, Waiting } from "./parts.tsx";

const SAVE_AFTER_MS = 800;

/** The first time a routine repeats: from the next full hour on, on that day. */
export function firstSchedule(values: readonly string[], now = new Date()): Schedule {
  const next = new Date(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours() + 1);
  return { days: [(next.getDay() + 6) % 7], at: `${String(next.getHours()).padStart(2, "0")}:00`, values: [...values] };
}

/** Without a day there is nothing to repeat. */
export function toggled(schedule: Schedule, day: number): Schedule | null {
  const days = schedule.days.includes(day) ? schedule.days.filter((d) => d !== day) : [...schedule.days, day].sort((a, b) => a - b);
  return days.length ? { ...schedule, days } : null;
}

/** The apps that a routine opens, as many as fit beside its name. Only those with an icon, because it is there to be recognised. */
export function appsOf(routine: Pick<Routine, "steps">, apps: readonly AppEntry[]): AppEntry[] {
  // Rust writes the same sentence without the marks that keep a name in its own direction.
  const opens = (app: AppEntry): string => t("Open {name}", { name: app.name }).replace(/[\u2068\u2069]/g, "");
  const opened = routine.steps.map((step) => apps.find((app) => app.icon_png_base64 && step === opens(app)));
  return [...new Set(opened)].filter((app) => app !== undefined).slice(0, 3);
}

/** What Tip can do again by name. */
export const Routines = memo(function Routines({ busy }: { busy: boolean }) {
  useTongue();
  const { value: routines, slow, failed, reload, set } = useLoaded(() => bridge.routines());
  const { value: apps } = useLoaded(() => bridge.apps());
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState<Routine | null>(null);
  const [erased, setErased] = useState<ReadonlyMap<string, Routine>>(new Map());
  const focusNext = useFocusNext();

  useEffect(() => bridge.onEvent((event) => { if (event.type === "finished" || event.type === "say") reload(); }), [reload]);

  const save = async (routine: Routine, name: string, schedule: Schedule | null): Promise<boolean> => {
    const show = (next: Routine): void => set((all) => all.map((r) => (r.id === next.id ? next : r)));
    setError(null);
    show({ ...routine, name, schedule });
    try {
      show(await bridge.saveRoutine(routine.id, name, schedule));
      return true;
    } catch (cause) {
      show(routine);
      setError(sentence(cause) || t("That could not be saved. Try again."));
      return false;
    }
  };
  const erase = async (routine: Routine): Promise<void> => {
    setError(null);
    try {
      await bridge.removeRoutine(routine.id);
      setErased((all) => new Map(all).set(routine.id, routine));
    } catch (cause) {
      setError(sentence(cause) || t("That could not be erased. Try again."));
    }
  };
  const undo = async (routine: Routine): Promise<void> => {
    setError(null);
    try {
      const back = await bridge.restoreRoutine(routine.id);
      set((all) => (all.some((r) => r.id === back.id) ? all.map((r) => (r.id === back.id ? back : r)) : [...all, back]));
      setErased((all) => { const next = new Map(all); next.delete(routine.id); return next; });
      focusNext(`[data-routine="${CSS.escape(routine.id)}"]`);
    } catch (cause) {
      setError(sentence(cause) || t("That could not be brought back."));
    }
  };
  const leave = (routine: Routine): void => {
    focusNext(`[data-run="${CSS.escape(routine.id)}"]`);
    setRunning(null);
  };
  const run = (routine: Routine, values: string[]): void => {
    leave(routine);
    setError(null);
    bridge.send({ type: "run", routine: routine.id, values }).catch((cause: unknown) => setError(sentence(cause) || t("That did not reach Tip")));
  };

  const all = [...(routines ?? []), ...[...erased.values()].filter((r) => !routines?.some((o) => o.id === r.id))];
  return (
    <>
      <Heading title={t("Routines")}><p className="page-lead">{t("Things Tip can do again, the way you like them.")}</p></Heading>
      <Problem words={error} />
      {failed && !routines ? <Failed title={t("Your routines could not be loaded")} retry={reload} />
        : !routines ? <Waiting slow={slow} />
        : all.length === 0 ? (
          <div className="empty">
            <h2>{t("Nothing learnt yet")}</h2>
            <ol className="steps">
              <li><span>{t("Ask Tip for something you need often, such as “Put my screenshots into one folder.”")}</span></li>
              <li><span>{t("When it’s done, tell him “Remember how you did that.”")}</span></li>
              <li><span>{t("From then on Tip does it whenever you ask, or by the clock.")}</span></li>
            </ol>
          </div>
        ) : (
          <ul className="routines">
            {all.map((routine) => {
              const gone = erased.get(routine.id);
              return (
                <li key={routine.id}>
                  {gone ? <Erased onUndo={() => void undo(gone)} /> : (
                    <Row routine={routine} apps={appsOf(routine, apps ?? [])} busy={busy} onSave={(name, schedule) => save(routine, name, schedule)} onErase={() => void erase(routine)}
                      onRun={() => (routine.say.some((piece) => typeof piece === "number") ? setRunning(routine) : run(routine, []))} />
                  )}
                </li>
              );
            })}
          </ul>
        )}
      {running && <Ask routine={running} onClose={() => leave(running)} onRun={(values) => run(running, values)} />}
    </>
  );
});

/** The sentence of a routine, with something in each gap. */
const spoken = (say: Routine["say"], gap: (index: number, before: string) => ReactNode): ReactNode =>
  say.map((piece, i) => <Fragment key={i}>{typeof piece === "string" ? piece : gap(piece, String(say[i - 1] ?? "").trim())}</Fragment>);

interface RowProps {
  routine: Routine;
  apps: readonly AppEntry[];
  busy: boolean;
  onSave: (name: string, schedule: Schedule | null) => Promise<boolean>;
  onErase: () => void;
  onRun: () => void;
}

function Row({ routine, apps, busy, onSave, onErase, onRun }: RowProps) {
  const [open, setOpen] = useState(false);
  const [naming, setNaming] = useState(false);
  const focusNext = useFocusNext();
  const id = useId();
  const { name, schedule, last } = routine;
  const facts = [schedule ? rhythm(schedule) : t("Runs when you ask"), ...(last ? [lastRun(last)] : [])].join(". ");
  const endNaming = (): void => {
    focusNext(`[data-rename="${CSS.escape(routine.id)}"]`);
    setNaming(false);
  };
  return (
    <>
      <div className="routine-head">
        <button tabIndex={0} type="button" className="task-head" data-routine={routine.id} aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
          <span className="task-words">
            <span className="task-title"><bdi>{name}</bdi></span>
            <span><Sentence text={t("“{words}”")} words={<bdi>{spoken(routine.say, (i) => <u>{routine.gaps[i]}</u>)}</bdi>} /></span>
            <span className="quiet">{facts}</span>
          </span>
          <span className="routine-apps">{apps.map((app) => <AppIcon key={app.bundle_id} name={app.name} png={app.icon_png_base64} size={28} />)}</span>
          <span className="chevron" />
        </button>
        <Button data-run={routine.id} disabled={busy} title={busy ? t("Tip is busy") : undefined} onClick={onRun}>{t("Run")}<span className="sr-only"> {name}</span></Button>
      </div>
      <div id={id} className="task-more routine-more" hidden={!open}>
        <ol className="steps">{routine.steps.map((step, i) => <li key={i}><span><bdi>{step}</bdi></span></li>)}</ol>
        {routine.stumbled !== null && <p className="field-hint">{t("Tip had to find another way at step {n} last time.", { n: routine.stumbled })}</p>}
        <Switch label={t("Repeat by itself")} checked={schedule !== null} onChange={(on) => void onSave(name, on ? firstSchedule(routine.gaps) : null)} />
        {schedule && <When say={routine.say} schedule={schedule} onChange={(next) => void onSave(name, next)} />}
        {naming ? <Rename name={name} onSave={(next) => onSave(next, schedule)} onDone={endNaming} /> : (
          <div className="routine-actions">
            <Button kind="plain" data-rename={routine.id} onClick={() => setNaming(true)}>{t("Rename")}</Button>
            <Button kind="plain" onClick={onErase}>{t("Erase")}</Button>
          </div>
        )}
      </div>
    </>
  );
}

function When({ say, schedule, onChange }: { say: Routine["say"]; schedule: Schedule; onChange: (next: Schedule | null) => void }) {
  const at = useId();
  const [values, setValues] = useState(schedule.values);
  const timer = useRef(0);
  const latest = useRef({ schedule, onChange });
  latest.current = { schedule, onChange };
  const open = useRef<string[] | null>(null);
  const flush = useCallback((): void => {
    clearTimeout(timer.current);
    const next = open.current;
    open.current = null;
    // A gap without a value cannot run by itself, so the last full sentence stays.
    if (next?.every((v) => v.trim())) latest.current.onChange({ ...latest.current.schedule, values: next });
  }, []);
  useEffect(() => flush, [flush]);
  const fill = (i: number, value: string): void => {
    const next = values.map((v, k) => (k === i ? value : v));
    setValues(next);
    open.current = next;
    clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, SAVE_AFTER_MS);
  };
  const kept = open.current?.every((v) => v.trim()) ? open.current : schedule.values;
  return (
    <div className="when">
      <div className="when-time">
        <fieldset className="segmented">
          <legend className="sr-only">{t("Days")}</legend>
          <span className="segmented-row">
            {week().map((day) => (
              <label key={day}>
                <input tabIndex={0} type="checkbox" aria-label={dayName(day, "long")} checked={schedule.days.includes(day)} onChange={() => onChange(toggled({ ...schedule, values: kept }, day))} />
                {dayName(day, "short")}
              </label>
            ))}
          </span>
        </fieldset>
        <label className="when-at" htmlFor={at}>{t("at")}</label>
        <input tabIndex={0} id={at} type="time" className="input" required value={schedule.at} onChange={(e) => { if (e.currentTarget.value) onChange({ ...schedule, values: kept, at: e.currentTarget.value }); }} />
      </div>
      {values.length > 0 && <Fill say={say} values={values} onFill={fill} onBlur={flush} />}
    </div>
  );
}

/** The sentence with a field in each gap. */
function Fill({ say, values, onFill, onBlur }: { say: Routine["say"]; values: readonly string[]; onFill: (i: number, value: string) => void; onBlur?: () => void }) {
  return (
    <p className="fill"><bdi>
      {spoken(say, (i, before) => (
        <input tabIndex={0} className="input" dir="auto" aria-label={before || t("Value {n}", { n: i + 1 })} size={Math.max(8, (values[i] ?? "").length)} autoComplete="off" value={values[i] ?? ""} onChange={(e) => onFill(i, e.currentTarget.value)} onBlur={onBlur} />
      ))}
    </bdi></p>
  );
}

function Rename({ name, onSave, onDone }: { name: string; onSave: (name: string) => Promise<boolean>; onDone: () => void }) {
  const [text, setText] = useState(name);
  const save = async (): Promise<void> => {
    const next = text.trim();
    if (!next || next === name || (await onSave(next))) onDone();
  };
  return (
    <form className="note-form" onSubmit={(e) => { e.preventDefault(); void save(); }} onKeyDown={(e) => { if (e.key === "Escape") onDone(); }}>
      <TextField label={t("Name")} hideLabel autoFocus maxLength={60} autoComplete="off" value={text} onChange={setText} />
      <Button type="submit">{t("Save")}</Button>
      <Button kind="plain" onClick={onDone}>{t("Cancel")}</Button>
    </form>
  );
}

/** Asks what goes into the gaps this time. It starts with what stood there last time. */
function Ask({ routine, onClose, onRun }: { routine: Routine; onClose: () => void; onRun: (values: string[]) => void }) {
  const form = useId();
  const [values, setValues] = useState<string[]>(routine.gaps);
  const ready = values.every((v) => v.trim());
  return (
    <Dialog open title={<bdi>{routine.name}</bdi>} onClose={onClose} actions={<>
      <Button onClick={onClose}>{t("Cancel")}</Button>
      <Button kind="primary" type="submit" form={form} data-safe disabled={!ready}>{t("Run")}</Button>
    </>}>
      <form id={form} onSubmit={(e) => { e.preventDefault(); if (ready) onRun(values.map((v) => v.trim())); }}>
        <Fill say={routine.say} values={values} onFill={(i, value) => setValues((all) => all.map((v, k) => (k === i ? value : v)))} />
      </form>
    </Dialog>
  );
}
