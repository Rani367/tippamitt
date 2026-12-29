import { type RefObject, useCallback, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { Approval } from "../shared/bridge.ts";
import { Button } from "../shared/controls/index.tsx";
import { type Card, openCard } from "./card.ts";
import type { Climb } from "./climb.ts";
import { Interrupted, Pointer } from "./pointer.ts";

type Mode = "ready" | "moving" | "asking" | "answered" | "packing" | "yielded" | "packed";

const NOTE = "The picnic is on Sunday now. Same place, same sandwiches.";
const THINGS = ["Blanket", "Sandwiches", "Lemonade", "Cups", "Acorns"] as const;

const ASK: Approval = {
  id: "practice", risk: "external", app: "the practice window", verb: "Send", target: "Message to Sam",
  details: [["To", "Sam (pretend)"], ["Text", NOTE]],
  reason: "A real message can’t be taken back, so I always stop here and wait for you.",
  from_screen: null,
};

/** How long after the start a hand that was still moving from the click is ignored, and how far counts. */
const GRACE_MS = 500;
const NUDGE = 6;

/**
 * One small job, one real approval and one takeover. All of it happens inside this window: nothing
 * is sent to Rust, no other app is touched.
 */
export function Practice({ climb, over, onNext }: { climb: Climb; over: RefObject<HTMLDivElement | null>; onNext: () => void }) {
  const [mode, setMode] = useState<Mode>("ready");
  const [doing, setDoing] = useState("");
  const [sunday, setSunday] = useState(false);
  const [sent, setSent] = useState<boolean | null>(null);
  const [packed, setPacked] = useState(0);
  const pointer = useRef<Pointer | null>(null);
  const card = useRef<Card | null>(null);
  const picnic = useRef<HTMLDivElement>(null);
  const slot = useRef<HTMLDivElement>(null);
  const send = useRef<HTMLSpanElement>(null);
  const things = useRef<HTMLUListElement>(null);
  const main = useRef<HTMLButtonElement>(null);
  const frame = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const made = new Pointer(over.current!, climb.still);
    pointer.current = made;
    return () => {
      made.destroy();
      card.current?.close();
      card.current = null;
      climb.show(true);
      climb.perch(null);
    };
  }, [climb, over]);

  // The button that comes next gets the focus, so the keyboard never loses its place.
  useEffect(() => {
    if (mode !== "answered" && mode !== "yielded" && mode !== "packed") return;
    main.current?.focus({ preventScroll: true });
    main.current?.scrollIntoView?.({ block: "nearest" });
  }, [mode]);

  /** Tip glides off its branch and becomes the mitt. */
  const goOut = useCallback(async (near: Element): Promise<number> => {
    const p = pointer.current!;
    const run = p.begin();
    near.scrollIntoView?.({ block: "nearest" });
    const box = near.getBoundingClientRect();
    const layer = over.current!.getBoundingClientRect();
    if (!climb.still) {
      climb.act({ phase: "driving" });
      climb.perch({ front: true, x: box.right - layer.left + 30, feet: box.top - layer.top + 60, size: 84 });
      await p.wait(run, 460);
    }
    p.appear(climb.at);
    climb.show(false);
    return run;
  }, [climb, over]);

  const comeBack = useCallback((phase: "resting" | "yielded" | "done") => {
    pointer.current?.stop();
    climb.perch(null, true);
    climb.show(true);
    climb.act({ phase });
  }, [climb]);

  const guard = async (script: () => Promise<void>): Promise<void> => {
    try {
      await script();
    } catch (error) {
      if (!(error instanceof Interrupted)) throw error;
    }
  };

  const start = (): Promise<void> => guard(async () => {
    setSunday(false);
    setSent(null);
    setPacked(0);
    setMode("moving");
    setDoing("Finding the picnic");
    const p = pointer.current!;
    const run = await goOut(picnic.current!);
    await p.to(run, picnic.current!, "Pick up “Picnic”");
    await p.pat(run);
    setDoing("Moving the picnic to Sunday");
    await p.to(run, slot.current!, "Drop on Sunday", picnic.current!);
    flushSync(() => setSunday(true));
    picnic.current!.style.transform = "";
    await p.pat(run);
    setDoing("The picnic is on Sunday. Now the message to Sam");
    await p.to(run, send.current!, "Send, if you say so");
    p.stop();

    setMode("asking");
    const box = frame.current!.getBoundingClientRect();
    const layer = over.current!.getBoundingClientRect();
    const opened = openCard(over.current!, box.left - layer.left + box.width / 2, ASK, climb.still, (yes) => {
      opened.close();
      card.current = null;
      setSent(yes);
      setMode("answered");
      climb.perch(null);
      climb.act({ phase: "resting" });
    });
    card.current = opened;
    climb.perch(opened.seat, true);
    climb.show(true);
    climb.act({ phase: "asking" });
  });

  const pack = (): Promise<void> => guard(async () => {
    setPacked(0);
    setMode("packing");
    setDoing("Packing the basket");
    const p = pointer.current!;
    const rows = [...things.current!.children];
    const run = await goOut(rows[0]!);
    for (const [i, row] of rows.entries()) {
      await p.to(run, row, `Tick “${THINGS[i]!}”`);
      await p.pat(run);
      setPacked(i + 1);
      await p.wait(run, 260);
    }
    comeBack("done");
    setMode("packed");
  });

  // Taking over: any real movement of the mouse, or any key. The mitt stops in the same event.
  useEffect(() => {
    if (mode !== "packing") return;
    const began = performance.now();
    let from: { x: number; y: number } | null = null;
    const letGo = (): void => {
      comeBack("yielded");
      setMode("yielded");
    };
    const move = (e: PointerEvent): void => {
      if (performance.now() - began < GRACE_MS) return;
      from ??= { x: e.clientX, y: e.clientY };
      if (Math.hypot(e.clientX - from.x, e.clientY - from.y) >= NUDGE) letGo();
    };
    const key = (e: KeyboardEvent): void => {
      if (e.repeat || performance.now() - began < GRACE_MS) return;
      e.preventDefault();
      letGo();
    };
    addEventListener("pointermove", move, { passive: true });
    addEventListener("pointerdown", letGo);
    addEventListener("keydown", key);
    return () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerdown", letGo);
      removeEventListener("keydown", key);
    };
  }, [mode, comeBack]);

  const words: Record<Mode, string> = {
    ready: "This little window is pretend. I’ll move the picnic to Sunday, then write to Sam.",
    moving: doing,
    asking: "This is the moment to know. When something can’t be undone, everything stops until you answer. Both answers are fine here.",
    answered: `${sent ? "Sent, inside this window only." : "Not sent. The message is still there."} Now try to stop me: while I pack the basket, move the mouse or press any key.`,
    packing: `${doing}. Move the mouse or press any key to stop me`,
    yielded: "You have the mouse, and I let go. It works the same everywhere: move the mouse and I stop.",
    packed: "All packed, and you let me finish. To feel how I let go, start again and move the mouse.",
  };

  return (
    <>
      <div ref={frame} className="play" role="group" aria-label="Practice window">
        <div className="play-bar" aria-hidden="true"><i /><i /><i /></div>
        <div className="play-body">
          <div className="play-days">
            {["Saturday", "Sunday"].map((day, i) => (
              <div key={day}>
                <h3>{day}</h3>
                <div className="play-slot" ref={i ? slot : undefined}>
                  {sunday === Boolean(i) && <div ref={picnic} className="play-event">Picnic with Sam</div>}
                </div>
              </div>
            ))}
          </div>
          <div className="play-pack">
            <h3>Basket</h3>
            <ul ref={things}>
              {THINGS.map((thing, i) => (
                <li key={thing} data-done={i < packed || undefined}>
                  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 2H14V14H2Z" />{i < packed && <path d="M4.5 8.4L7 11L11.8 5.4" />}</svg>
                  {thing}{i < packed && <span className="sr-only">, packed</span>}
                </li>
              ))}
            </ul>
          </div>
          <div className="play-note">
            <div><h3>To Sam</h3><p>{NOTE}</p></div>
            <span ref={send} className="play-send">{sent ? "Sent" : "Send"}</span>
          </div>
        </div>
      </div>
      <p className="play-words" role="status">{words[mode]}</p>
      <div className="stop-actions">
        {mode === "ready" && <Button kind="primary" size="large" onClick={() => void start()}>Show me</Button>}
        {mode === "answered" && <Button ref={main} kind="primary" size="large" onClick={() => void pack()}>Pack the basket</Button>}
        {(mode === "yielded" || mode === "packed") && <Button ref={main} kind={mode === "yielded" ? "primary" : "normal"} size="large" onClick={mode === "yielded" ? onNext : () => void pack()}>{mode === "yielded" ? "Climb on" : "Pack again"}</Button>}
        {mode === "packed" && <Button size="large" onClick={onNext}>Climb on</Button>}
        {(mode === "answered" || mode === "yielded") && <Button kind="plain" size="large" onClick={() => void start()}>Start again</Button>}
      </div>
    </>
  );
}
