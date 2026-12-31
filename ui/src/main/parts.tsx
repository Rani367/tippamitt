import { Fragment, type ReactNode, useEffect, useRef } from "react";
import { Button } from "../shared/controls/index.tsx";
import { t } from "../shared/words.ts";

/** A sentence with something other than words in it, such as keys or a link. Its place is a gap: "Press {keys}". */
export const Sentence = ({ text, ...gaps }: { text: string } & Record<string, ReactNode>) =>
  <>{text.split(/\{(\w+)\}/).map((part, i) => <Fragment key={i}>{i % 2 ? gaps[part] : part}</Fragment>)}</>;

export function Heading({ title, children, aside }: { title: string; children?: ReactNode; aside?: ReactNode }) {
  return (
    <header className="page-head">
      <div><h1>{title}</h1>{children}</div>
      {aside}
    </header>
  );
}

/** Loading is only mentioned once it takes noticeable time. */
export const Waiting = ({ slow }: { slow: boolean }) => <p className="quiet" role="status">{slow ? t("One moment") : ""}</p>;

export function Failed({ title, retry }: { title: string; retry: () => void }) {
  return (
    <div className="failed" role="alert">
      <h2>{title}</h2>
      <p>{t("Try again, or quit Tippamitt and open it once more.")}</p>
      <Button onClick={retry}>{t("Try again")}</Button>
    </div>
  );
}

/** What went wrong, at the top of the page. Whoever pressed something further down is taken there, or it would look as if nothing had happened. */
export function Problem({ words }: { words: string | null }) {
  const line = useRef<HTMLParagraphElement>(null);
  useEffect(() => line.current?.scrollIntoView({ block: "nearest" }), [words]);
  return words && <p ref={line} className="problem" role="alert">{words}</p>;
}

/** In place of something that was erased, until the page is left. */
export const Erased = ({ onUndo }: { onUndo: () => void }) => (
  <p className="erased quiet" role="status">{t("Erased.")} <Button kind="plain" autoFocus onClick={onUndo}>{t("Undo")}</Button></p>
);

const MARKS = {
  ok: "M3 8.6L6.4 12L13 4.6",
  open: "M8 2.5A5.5 5.5 0 1 1 7.99 2.5Z",
  no: "M4 4L12 12M12 4L4 12",
  stop: "M3.5 3.5H12.5V12.5H3.5Z",
} as const;

export const Mark = ({ kind }: { kind: keyof typeof MARKS }) => <svg className={`sign is-${kind}`} viewBox="0 0 16 16" aria-hidden="true"><path d={MARKS[kind]} /></svg>;
