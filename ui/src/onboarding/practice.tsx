import { type RefObject, useCallback, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { HeadsUp } from "../companion/state.ts";
import { Button } from "../shared/controls/index.tsx";
import type { Climb } from "./climb.ts";
import { type Notice, openHeadsUp } from "./heads-up.ts";
import { tell } from "./moments.ts";
import { Interrupted, Pointer } from "./pointer.ts";
import { t } from "../shared/words.ts";
import { useEscape } from "./escape.ts";
import { Onward } from "./stops.tsx";

type Mode = "ready" | "moving" | "sending" | "sent" | "packing" | "yielded" | "packed";

const things = (): string[] => [t("Blanket"), t("Sandwiches"), t("Lemonade"), t("Cups"), t("Acorns")];

/** In English, as Rust sends it. */
const HEADS_UP: HeadsUp = { id: "practice", verb: "Sending", target: "to Sam", app: "the practice window", seconds: 2 };

/**
 * One small job, one heads-up and one stop. All of it happens inside this window: nothing
 * is sent to Rust, no other app is touched.
 */
export function Practice({ climb, over, current, onNext }: {
  climb: Climb;
  over: RefObject<HTMLDivElement | null>;
  /** The stop in view. The others keep still. */
  current: boolean;
  onNext: () => void;
}) {
  const [mode, setMode] = useState<Mode>("ready");
  const [doing, setDoing] = useState("");
  const [sunday, setSunday] = useState(false);
  const [sent, setSent] = useState<boolean | null>(null);
  const [packed, setPacked] = useState(0);
  /** Esc was pressed once. */
  const [half, setHalf] = useState(false);
  const pointer = useRef<Pointer | null>(null);
  const notice = useRef<Notice | null>(null);
  const picnic = useRef<HTMLDivElement>(null);
  const slot = useRef<HTMLDivElement>(null);
  const send = useRef<HTMLSpanElement>(null);
  const basket = useRef<HTMLUListElement>(null);
  const main = useRef<HTMLButtonElement>(null);
  const frame = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const made = new Pointer(over.current!, climb.still);
    pointer.current = made;
    return () => {
      made.destroy();
      notice.current?.close();
      notice.current = null;
      climb.show(true);
      climb.perch(null);
    };
  }, [climb, over]);

  // The button that comes next gets the focus, so the keyboard never loses its place.
  useEffect(() => {
    if (mode !== "moving" && mode !== "sent" && mode !== "packing" && mode !== "yielded" && mode !== "packed") return;
    main.current?.focus({ preventScroll: true });
    main.current?.scrollIntoView?.({ block: "nearest" });
  }, [mode]);

  // It sounds like the real thing.
  useEffect(() => {
    const what = mode === "sending" ? "heads_up" : mode === "sent" ? (sent ? "sent" : "stopped") : mode === "yielded" ? "stopped" : mode === "packed" ? "pleased" : null;
    if (what) tell({ type: "practice", what });
  }, [mode]);
  useEffect(() => { if (packed > 0) tell({ type: "practice", what: "tick" }); }, [packed]);

  /** Tip glides off its branch and becomes the mitt. */
  const goOut = useCallback(async (near: Element): Promise<number> => {
    const p = pointer.current!;
    const run = p.begin();
    near.scrollIntoView?.({ block: "nearest" });
    const box = near.getBoundingClientRect();
    const layer = over.current!.getBoundingClientRect();
    if (!climb.still) {
      climb.act({ phase: "driving" });
      climb.perch({ x: box.right - layer.left + 30, feet: box.top - layer.top + 60, size: 84 });
      await p.wait(run, 460);
    }
    p.appear(climb.at);
    climb.show(false);
    return run;
  }, [climb, over]);

  /** The mitt lets go of everything, and he is on his branch again. */
  const comeBack = useCallback((phase: "resting" | "yielded" | "done") => {
    pointer.current?.stop();
    notice.current?.close();
    notice.current = null;
    picnic.current?.style.removeProperty("transform");
    climb.perch(null, true);
    climb.show(true);
    climb.act({ phase });
  }, [climb]);

  const anew = useCallback((): void => {
    setMode("ready");
    setSunday(false);
    setSent(null);
    setPacked(0);
    setHalf(false);
  }, []);

  // Whoever climbs on in the middle of it takes him along. Whoever turns back before he has arrived finds everything as at first.
  useEffect(() => (current ? anew() : comeBack("resting")), [current, anew, comeBack]);

  const guard = async (script: () => Promise<void>): Promise<void> => {
    try {
      await script();
    } catch (error) {
      if (!(error instanceof Interrupted)) throw error;
    }
  };

  const start = (): Promise<void> => guard(async () => {
    anew();
    setMode("moving");
    setDoing(t("Finding the picnic"));
    const p = pointer.current!;
    const run = await goOut(picnic.current!);
    await p.to(run, picnic.current!, t("Pick up “Picnic”"));
    await p.pat(run);
    setDoing(t("Moving the picnic to Sunday"));
    await p.to(run, slot.current!, t("Drop on Sunday"), picnic.current!);
    flushSync(() => setSunday(true));
    picnic.current!.style.transform = "";
    await p.pat(run);
    setDoing(t("The picnic is on Sunday. Now the note to Sam"));
    await p.to(run, send.current!, t("Send"));

    // The heads-up: said out loud for two seconds, then done.
    const again = p.begin();
    setHalf(false);
    setMode("sending");
    const box = frame.current!.getBoundingClientRect();
    const layer = over.current!.getBoundingClientRect();
    const opened = openHeadsUp(over.current!, box.left - layer.left + box.width / 2, HEADS_UP, climb.still, cancel);
    notice.current = opened;
    climb.perch(opened.seat, true);
    climb.show(true);
    climb.act({ phase: "ready" });
    await p.wait(again, HEADS_UP.seconds * 1000);
    opened.close();
    notice.current = null;
    const last = await goOut(send.current!);
    await p.to(last, send.current!, t("Send"));
    await p.pat(last);
    setSent(true);
    comeBack("done");
    setMode("sent");
  });

  /** Stopped before it went out. */
  const cancel = useCallback((): void => {
    comeBack("yielded");
    setSent(false);
    setMode("sent");
  }, [comeBack]);

  const pack = (): Promise<void> => guard(async () => {
    setPacked(0);
    setHalf(false);
    setMode("packing");
    setDoing(t("Packing the basket"));
    const p = pointer.current!;
    const rows = [...basket.current!.children];
    const run = await goOut(rows[0]!);
    for (const [i, row] of rows.entries()) {
      await p.to(run, row, t("Tick “{name}”", { name: things()[i]! }));
      await p.pat(run);
      setPacked(i + 1);
      await p.wait(run, 260);
    }
    comeBack("done");
    setMode("packed");
  });

  /** Whatever he was doing, nothing moves after this. */
  const stop = useCallback((): void => {
    if (mode === "sending") return cancel();
    comeBack("yielded");
    setMode("yielded");
  }, [mode, comeBack, cancel]);
  // As on the whole Mac: Esc twice, or Stop. The mouse and the other keys stay theirs, and he goes on.
  useEscape(current && (mode === "moving" || mode === "packing" || mode === "sending"), (isSecond) => (isSecond ? stop() : setHalf(true)));

  const again = half && t("Now twice, quickly.");
  const words: Record<Mode, string> = {
    ready: t("This is only practice, and nothing is really sent. I’ll move the picnic to Sunday and tell Sam. Just watch."),
    moving: again || doing,
    sending: again || t("Before I send something, I show it to you for two seconds. Then it goes, unless you stop me."),
    sent: `${sent ? t("Sent.") : t("You stopped me, so nothing was sent.")} ${t("Now the most important thing: I stop when you say so. While I pack the basket, press Esc twice, or press Stop.")}`,
    packing: again || `${doing}. ${t("Press Esc twice, or Stop")}`,
    yielded: t("I stopped at once, and so I do in every app. The mouse and the keys stay yours while I work: using them doesn’t stop me."),
    packed: t("All packed. Want to try stopping me? Press “Pack again”, and then Esc twice, or Stop."),
  };

  return (
    <>
      <div ref={frame} className="play" role="group" aria-label={t("Practice window")}>
        <div className="play-bar" aria-hidden="true"><i /><i /><i /></div>
        <div className="play-body">
          <div className="play-days">
            {[t("Saturday"), t("Sunday")].map((day, i) => (
              <div key={day}>
                <h3>{day}</h3>
                <div className="play-slot" ref={i ? slot : undefined}>
                  {sunday === Boolean(i) && <div ref={picnic} className="play-event">{t("Picnic with Sam")}</div>}
                </div>
              </div>
            ))}
          </div>
          <div className="play-pack">
            <h3>{t("Basket")}</h3>
            <ul ref={basket}>
              {things().map((thing, i) => (
                <li key={thing} data-done={i < packed || undefined}>
                  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 2H14V14H2Z" />{i < packed && <path d="M4.5 8.4L7 11L11.8 5.4" />}</svg>
                  {thing}{i < packed && <span className="sr-only">{t(", packed")}</span>}
                </li>
              ))}
            </ul>
          </div>
          <div className="play-note">
            <div><h3>{t("To Sam")}</h3><p>{t("The picnic is on Sunday now. Same place, same sandwiches.")}</p></div>
            <span ref={send} className="play-send">{sent ? t("Sent") : t("Send")}</span>
          </div>
        </div>
      </div>
      <p className="play-words" role="status">{words[mode]}</p>
      <div className="stop-actions">
        {mode === "ready" && <Button kind="primary" size="large" onClick={() => void start()}>{t("Show me")}</Button>}
        {mode === "sent" && <Button ref={main} kind="primary" size="large" onClick={() => void pack()}>{t("Pack the basket")}</Button>}
        {/* A Return that is still held down from the button before means nothing here. */}
        {(mode === "moving" || mode === "packing") && <Button ref={main} size="large" onKeyDown={(e) => { if (e.repeat) e.preventDefault(); }} onClick={stop}>{t("Stop")}</Button>}
        {(mode === "yielded" || mode === "packed") && <Onward ref={main} onClick={onNext} />}
        {mode === "packed" && <Button size="large" onClick={() => void pack()}>{t("Pack again")}</Button>}
        {mode === "yielded" && <Button kind="plain" size="large" onClick={() => void start()}>{t("Start again")}</Button>}
      </div>
    </>
  );
}
