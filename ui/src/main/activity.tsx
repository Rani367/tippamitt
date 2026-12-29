import { useEffect, useId, useMemo, useState } from "react";
import { bridge, type HistoryItem } from "../shared/index.ts";
import { Button, Dialog } from "../shared/controls/index.tsx";
import { Keys } from "../shared/controls/shortcut.tsx";
import { useLoaded } from "./data.ts";
import { advice, byDay, clock, facts } from "./format.ts";
import { Failed, Heading, Mark, Waiting } from "./parts.tsx";

const SIGN = { done: "ok", unverified: "open", stopped: "stop", stuck: "no" } as const;

export function Activity({ shortcut, keeps }: { shortcut: string; keeps: boolean }) {
  const { value: items, slow, failed, reload, set } = useLoaded(() => bridge.history());
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [cleared, setCleared] = useState(false);
  const days = useMemo(() => byDay(items ?? []), [items]);

  // A task that ends while the page is open appears by itself.
  useEffect(() => bridge.onEvent((event) => {
    if (event.type === "finished" || event.type === "problem" || (event.type === "phase" && event.phase === "resting")) reload();
  }), [reload]);

  const clear = async (): Promise<void> => {
    setAsking(false);
    setError(null);
    try {
      await bridge.clearHistory();
      set(() => []);
      setCleared(true);
    } catch {
      setError("The list could not be cleared. Nothing was removed. Try again.");
    }
  };

  return (
    <>
      <Heading title="Activity" aside={items && items.length > 0 ? <Button onClick={() => setAsking(true)}>Clear all</Button> : undefined} />
      {error && <p className="problem" role="alert">{error}</p>}
      {!keeps && <p className="notice">New tasks are not kept. You can change that in <a tabIndex={0} href="#settings">Settings</a>.</p>}
      {failed && !items ? <Failed what="Your activity" retry={reload} />
        : !items ? <Waiting slow={slow} what="your activity" />
        : items.length === 0 ? <Empty shortcut={shortcut} cleared={cleared} />
        : days.map((day) => (
          <section key={day.name} className="day">
            <h2>{day.name}</h2>
            <ul>{day.items.map((item) => <Row key={item.id} item={item} />)}</ul>
          </section>
        ))}
      <Dialog open={asking} title="Clear all activity?" onClose={() => setAsking(false)} actions={<>
        <Button data-safe onClick={() => setAsking(false)}>Keep it</Button>
        <Button kind="primary" onClick={() => void clear()}>Clear all</Button>
      </>}>
        <p>This removes the list of {items?.length === 1 ? "1 task" : `${items?.length ?? 0} tasks`} from this Mac. What Tip did in your apps stays as it is. The list can’t be brought back.</p>
      </Dialog>
    </>
  );
}

function Row({ item }: { item: HistoryItem }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const tip = advice(item);
  return (
    <li className="task">
      <button tabIndex={0} type="button" className="task-head" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <Mark kind={SIGN[item.outcome]} />
        <span className="task-words">
          <span className="task-title">{item.summary}</span>
          <span className="quiet">{facts(item)}</span>
        </span>
        <time className="quiet" dateTime={new Date(item.at * 1000).toISOString()}>{clock(item.at)}</time>
        <span className="chevron" />
      </button>
      <div id={id} className="task-more" hidden={!open}>
        <p>You asked: “{item.request}”</p>
        {item.steps.length > 0 && (
          <ol>
            {item.steps.map((step, i) => (
              <li key={i}>
                <Mark kind={step.ok ? "ok" : "no"} />
                <span>{step.label}{!step.ok && <b> (did not work)</b>}{step.approved && <span className="quiet"> (you allowed this)</span>}</span>
              </li>
            ))}
          </ol>
        )}
        {tip && <p>{tip}</p>}
      </div>
    </li>
  );
}

function Empty({ shortcut, cleared }: { shortcut: string; cleared: boolean }) {
  return (
    <div className="empty">
      <h2>{cleared ? "The list is empty" : "Nothing here yet"}</h2>
      {shortcut && <p>Press <Keys shortcut={shortcut} /> and say what you want done. For example:</p>}
      <ul>
        <li>“What is on my calendar tomorrow?”</li>
        <li>“Put the screenshots on my desktop into one folder.”</li>
        <li>“Start a reply to the last email, but don’t send it.”</li>
      </ul>
    </div>
  );
}
