import { memo, useCallback, useEffect, useRef, useState } from "react";
import { bridge, type Memory, type Note } from "../shared/index.ts";
import { Button, Dialog, TextArea, TextField } from "../shared/controls/index.tsx";
import { useFocusNext } from "../shared/controls/keep-focus.ts";
import { t } from "../shared/words.ts";
import { sentence, useLoaded, useTongue } from "./data.ts";
import { dayOf } from "./format.ts";
import { Erased, Failed, Heading, Problem, Waiting } from "./parts.tsx";

/** The same limits as in Rust. */
const LONGEST_NOTE = 200;
const LONGEST_INSTRUCTIONS = 800;
const SAVE_AFTER_MS = 800;

/** Puts a note where its time says. A later one wins over an earlier one, so the order counts. */
export function put(notes: readonly Note[], note: Note): Note[] {
  const at = notes.findIndex((n) => n.at > note.at);
  return at < 0 ? [...notes, note] : [...notes.slice(0, at), note, ...notes.slice(at)];
}

/** Newest first. */
export const newest = (notes: readonly Note[]): Note[] => [...notes].reverse().sort((a, b) => b.at - a.at);

type Change = (edit: (memory: Memory) => Memory) => Promise<string | null>;

/** What Tip was told to remember. */
export const MemoryPage = memo(function MemoryPage({ onNotes }: { onNotes?: (count: number) => void }) {
  useTongue();
  const { value: memory, slow, failed, reload, set } = useLoaded(() => bridge.memory());
  const [erased, setErased] = useState<readonly Note[]>([]);
  const [editing, setEditing] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const focusNext = useFocusNext();
  const last = useRef<Promise<unknown>>(Promise.resolve());

  // What is said while the page is open appears by itself.
  useEffect(() => bridge.onEvent((event) => { if (event.type === "finished" || event.type === "say") reload(); }), [reload]);

  const count = memory?.notes.length;
  useEffect(() => { if (count !== undefined) onNotes?.(count); }, [count, onNotes]);

  /** One after the other, each on top of what is there by then: Tip may have been told something in the meantime. */
  const change: Change = useCallback((edit) => {
    const mine = last.current.then(async () => {
      const saved = await bridge.saveMemory(edit(await bridge.memory()));
      set(() => saved);
      return null;
    }).catch((cause: unknown) => sentence(cause) || t("That could not be saved. Try again."));
    last.current = mine;
    return mine;
  }, [set]);

  const erase = async (note: Note): Promise<void> => {
    setError(null);
    const wrong = await change((m) => ({ ...m, notes: m.notes.filter((n) => n.id !== note.id) }));
    setError(wrong);
    if (wrong === null) setErased((all) => [...all, note]);
  };
  const undo = async (note: Note): Promise<void> => {
    setError(null);
    const wrong = await change((m) => ({ ...m, notes: put(m.notes, note) }));
    setError(wrong);
    if (wrong !== null) return;
    focusNext(`[data-erase="${CSS.escape(note.id)}"]`);
    setErased((all) => all.filter((n) => n.id !== note.id));
  };
  const eraseAll = async (): Promise<void> => {
    setAsking(false);
    setError(null);
    const wrong = await change(() => ({ instructions: "", notes: [] }));
    setError(wrong);
    if (wrong !== null) return;
    // The button that opened the question is gone.
    focusNext(".page");
    setErased([]);
  };
  const stop = (id: string): void => {
    focusNext(`[data-edit="${CSS.escape(id)}"]`);
    setEditing(null);
  };

  const gone = new Set(erased.map((n) => n.id));
  const rows = newest([...(memory?.notes ?? []).filter((n) => !gone.has(n.id)), ...erased]);
  const isEmpty = !memory || (memory.notes.length === 0 && memory.instructions === "");
  return (
    <>
      <Heading title={t("Memory")} aside={isEmpty ? undefined : <Button onClick={() => setAsking(true)}>{t("Erase all")}</Button>}>
        <p className="page-lead">{t("What Tip knows about you. It stays on this Mac.")}</p>
      </Heading>
      <Problem words={error} />
      {failed && !memory ? <Failed title={t("Your notes could not be loaded")} retry={reload} /> : !memory ? <Waiting slow={slow} /> : (
        <>
          <Instructions saved={memory.instructions} change={change} />
          <section className="group">
            <h2>{t("What you told Tip")}</h2>
            <Add change={change} />
            {rows.length === 0 ? <p className="quiet">{t("Nothing yet. Tell Tip “Remember that Sam means Sam Okafor”, or write it here.")}</p> : (
              <ul className="rows">
                {rows.map((note) => (
                  <li key={note.id} className="note">
                    {gone.has(note.id) ? <Erased onUndo={() => void undo(note)} />
                      : editing === note.id ? <Edit note={note} change={change} onDone={() => stop(note.id)} />
                      : (
                        <>
                          <div className="note-words"><p><bdi>{note.text}</bdi></p><p className="quiet">{dayOf(note.at)}</p></div>
                          <div className="note-actions">
                            <Button kind="plain" data-edit={note.id} onClick={() => setEditing(note.id)}>{t("Edit")}<span className="sr-only"> {note.text}</span></Button>
                            <Button kind="plain" data-erase={note.id} onClick={() => void erase(note)}>{t("Erase")}<span className="sr-only"> {note.text}</span></Button>
                          </div>
                        </>
                      )}
                  </li>
                ))}
              </ul>
            )}
          </section>
        </>
      )}
      <Dialog open={asking} title={t("Erase everything Tip knows about you?")} onClose={() => setAsking(false)} actions={<>
        <Button data-safe onClick={() => setAsking(false)}>{t("Keep it")}</Button>
        <Button kind="primary" onClick={() => void eraseAll()}>{t("Erase all")}</Button>
      </>}>
        <p>{t("This cannot be undone.")}</p>
      </Dialog>
    </>
  );
});

/** Saves by itself, a moment after the last key or when the person goes somewhere else. */
function Instructions({ saved, change }: { saved: string; change: Change }) {
  // Null shows what is saved, also when that changes elsewhere.
  const [draft, setDraft] = useState<string | null>(null);
  const [status, setStatus] = useState("");
  const [error, setError] = useState<string | null>(null);
  const open = useRef<string | null>(null);
  const timer = useRef(0);

  const save = useCallback(async () => {
    clearTimeout(timer.current);
    const instructions = open.current;
    if (instructions === null) return;
    open.current = null;
    const wrong = await change((m) => ({ ...m, instructions }));
    setError(wrong);
    if (wrong !== null) return;
    setStatus(t("Saved"));
    if (open.current === null) setDraft(null);
  }, [change]);
  useEffect(() => () => void save(), [save]);

  const write = (words: string): void => {
    open.current = words;
    setDraft(words);
    setStatus("");
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void save(), SAVE_AFTER_MS);
  };
  const shown = draft ?? saved;
  const left = LONGEST_INSTRUCTIONS - shown.length;
  return (
    <div className="instructions">
      <TextArea label={t("How Tip should work")} rows={4} maxLength={LONGEST_INSTRUCTIONS} placeholder={t("For example: Keep mails short. Sign them with “Best, Robin”.")} value={shown} onChange={write} onBlur={() => void save()} />
      <p className="quiet" role="status">{left <= 100 ? t("{n} characters left", { n: left }) : status}</p>
      {error && <p className="problem" role="alert">{error}</p>}
    </div>
  );
}

function Add({ change }: { change: Change }) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const add = async (): Promise<void> => {
    const words = text.trim();
    if (!words) return;
    const now = Date.now();
    const wrong = await change((m) => ({ ...m, notes: [...m.notes, { id: `n${now.toString(36)}`, text: words, at: Math.floor(now / 1000) }] }));
    setError(wrong);
    if (wrong === null) setText("");
  };
  return (
    <form className="note-form" onSubmit={(e) => { e.preventDefault(); void add(); }}>
      <TextField label={t("Something to remember")} hideLabel placeholder={t("For example: Sam means Sam Okafor")} maxLength={LONGEST_NOTE} autoComplete="off" value={text} error={error} onChange={setText} />
      <Button type="submit">{t("Add")}</Button>
    </form>
  );
}

function Edit({ note, change, onDone }: { note: Note; change: Change; onDone: () => void }) {
  const [text, setText] = useState(note.text);
  const [error, setError] = useState<string | null>(null);
  const save = async (): Promise<void> => {
    const words = text.trim();
    if (!words || words === note.text) return onDone();
    const wrong = await change((m) => ({ ...m, notes: m.notes.map((n) => (n.id === note.id ? { ...n, text: words } : n)) }));
    if (wrong === null) onDone();
    else setError(wrong);
  };
  return (
    <form className="note-form" onSubmit={(e) => { e.preventDefault(); void save(); }} onKeyDown={(e) => { if (e.key === "Escape") onDone(); }}>
      <TextField label={t("Change this")} hideLabel autoFocus maxLength={LONGEST_NOTE} autoComplete="off" value={text} error={error} onChange={setText} />
      <Button type="submit">{t("Save")}</Button>
      <Button kind="plain" onClick={onDone}>{t("Cancel")}</Button>
    </form>
  );
}
