import { memo, useEffect, useId, useState } from "react";
import { bridge, type HistoryItem } from "../shared/index.ts";
import { Button, Dialog } from "../shared/controls/index.tsx";
import { Keys } from "../shared/controls/shortcut.tsx";
import { useFocusNext } from "../shared/controls/keep-focus.ts";
import { t } from "../shared/words.ts";
import { useLoaded, useTongue } from "./data.ts";
import { advice, byDay, clock, facts } from "./format.ts";
import { Failed, Heading, Mark, Problem, Sentence, Waiting } from "./parts.tsx";

const SIGN = { done: "ok", unverified: "open", stopped: "stop", stuck: "no" } as const;

/** Up to 200 rows, so they are not drawn again for every word that Tip hears. */
export const Activity = memo(function Activity({ shortcut, keeps }: { shortcut: string; keeps: boolean }) {
  useTongue();
  const { value: items, slow, failed, reload, set } = useLoaded(() => bridge.history());
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [cleared, setCleared] = useState(false);
  const focusNext = useFocusNext();
  const days = byDay(items ?? []);

  // A task that ends while the page is open appears by itself.
  useEffect(() => bridge.onEvent((event) => {
    if (event.type === "finished" || event.type === "problem" || (event.type === "phase" && event.phase === "resting")) reload();
  }), [reload]);

  const clear = async (): Promise<void> => {
    setAsking(false);
    setError(null);
    try {
      await bridge.clearHistory();
      // The button that opened the question goes with the list.
      focusNext(".empty h2");
      set(() => []);
      setCleared(true);
    } catch {
      setError(t("The list could not be cleared. Try again."));
    }
  };

  return (
    <>
      <Heading title={t("Activity")} aside={items && items.length > 0 ? <Button onClick={() => setAsking(true)}>{t("Clear all")}</Button> : undefined} />
      <Problem words={error} />
      {!keeps && <p className="notice"><Sentence text={t("New tasks aren’t kept. Turn that on in {settings}.")} settings={<a tabIndex={0} href="#settings">{t("Settings")}</a>} /></p>}
      {failed && !items ? <Failed title={t("Your activity could not be loaded")} retry={reload} />
        : !items ? <Waiting slow={slow} />
        : items.length === 0 ? <Empty shortcut={shortcut} cleared={cleared} />
        : days.map((day) => (
          <section key={day.name} className="day">
            <h2>{day.name}</h2>
            <ul>{day.items.map((item) => <Row key={item.id} item={item} />)}</ul>
          </section>
        ))}
      <Dialog open={asking} title={t("Clear all activity?")} onClose={() => setAsking(false)} actions={<>
        <Button data-safe onClick={() => setAsking(false)}>{t("Keep it")}</Button>
        <Button kind="primary" onClick={() => void clear()}>{t("Clear all")}</Button>
      </>}>
        <p>{items?.length === 1 ? t("1 task goes from the list for good. What Tip did in your apps stays.") : t("{n} tasks go from the list for good. What Tip did in your apps stays.", { n: items?.length ?? 0 })}</p>
      </Dialog>
    </>
  );
});

function Row({ item }: { item: HistoryItem }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const tip = advice(item);
  return (
    <li className="task">
      <button tabIndex={0} type="button" className="task-head" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <Mark kind={SIGN[item.outcome]} />
        <span className="task-words">
          <span className="task-title"><bdi>{item.summary}</bdi></span>
          <span className="quiet"><time dateTime={new Date(item.at * 1000).toISOString()}>{clock(item.at)}</time><span className="task-facts">{facts(item)}</span></span>
        </span>
        <span className="chevron" />
      </button>
      <div id={id} className="task-more" hidden={!open}>
        <p>{t("You asked: “{request}”", { request: item.request })}</p>
        {item.steps.length > 0 && (
          <ol>
            {item.steps.map((step, i) => (
              <li key={i}>
                <Mark kind={step.ok ? "ok" : "no"} />
                <span><bdi>{step.label}</bdi>{!step.ok && <b> {t("(did not work)")}</b>}{step.approved && <span className="quiet"> {t("(you said yes)")}</span>}</span>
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
      <h2 tabIndex={-1}>{cleared ? t("The list is empty") : t("Nothing here yet")}</h2>
      {shortcut && <p><Sentence text={t("Press {keys} and tell Tip what you want done:")} keys={<Keys shortcut={shortcut} />} /></p>}
      <ul>
        <li>{t("“What is on my calendar tomorrow?”")}</li>
        <li>{t("“Put the screenshots on my desktop into one folder.”")}</li>
        <li>{t("“Tell Sam that Friday works for me.”")}</li>
      </ul>
    </div>
  );
}
