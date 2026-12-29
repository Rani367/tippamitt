import type { ReactNode } from "react";
import { Button } from "../shared/controls/index.tsx";

export function Heading({ title, children, aside }: { title: string; children?: ReactNode; aside?: ReactNode }) {
  return (
    <header className="page-head">
      <div><h1>{title}</h1>{children}</div>
      {aside}
    </header>
  );
}

/** Loading is only mentioned once it takes noticeable time. */
export const Waiting = ({ slow, what }: { slow: boolean; what: string }) => <p className="quiet" role="status">{slow ? `Loading ${what}` : ""}</p>;

export function Failed({ what, retry }: { what: string; retry: () => void }) {
  return (
    <div className="failed" role="alert">
      <h2>{what} could not be loaded</h2>
      <p>Try again. If it keeps happening, quit Tippamitt and open it once more.</p>
      <Button onClick={retry}>Try again</Button>
    </div>
  );
}

const MARKS = {
  ok: "M3 8.6L6.4 12L13 4.6",
  open: "M8 2.5A5.5 5.5 0 1 1 7.99 2.5Z",
  no: "M4 4L12 12M12 4L4 12",
  stop: "M3.5 3.5H12.5V12.5H3.5Z",
} as const;

export const Mark = ({ kind }: { kind: keyof typeof MARKS }) => <svg className={`sign is-${kind}`} viewBox="0 0 16 16" aria-hidden="true"><path d={MARKS[kind]} /></svg>;
