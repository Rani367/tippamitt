import { type Ref, useEffect, useImperativeHandle, useLayoutEffect, useRef } from "react";
import type { Point } from "../bridge.ts";
import type { Prop, TipPhase } from "./pose.ts";
import { Tip } from "./tip.ts";

export interface TipViewProps {
  size: number;
  phase?: TipPhase;
  prop?: Prop | null;
  /** Follow the pointer anywhere in the window. */
  watchesPointer?: boolean;
  /** Names Tip for VoiceOver. Leave out when nearby words already say it. */
  label?: string;
  reducedMotion?: boolean;
  className?: string;
  /** Gives the Tip instance itself, for play(), lookAt() and setSignal(). */
  ref?: Ref<Tip>;
}

/** Thin wrapper: React sets the phase, Tip does all the moving outside React. */
export function TipView({ size, phase = "resting", prop = null, watchesPointer = false, label, reducedMotion, className, ref }: TipViewProps) {
  const host = useRef<HTMLDivElement>(null);
  const tip = useRef<Tip | null>(null);

  useLayoutEffect(() => {
    if (!host.current) return;
    const made = new Tip(host.current, { size, label, reducedMotion, phase });
    made.setProp(prop);
    made.settle();
    tip.current = made;
    return () => {
      made.destroy();
      tip.current = null;
    };
    // Phase and prop are applied below. Only these need a new drawing.
  }, [size, label, reducedMotion]);

  useImperativeHandle(ref, () => tip.current!, [size, label, reducedMotion]);
  useEffect(() => tip.current?.setPhase(phase), [phase]);
  useEffect(() => tip.current?.setProp(prop), [prop]);
  useEffect(() => {
    if (!watchesPointer) return;
    const look = (e: PointerEvent): void => tip.current?.lookAt({ x: e.clientX, y: e.clientY } satisfies Point);
    const away = (): void => tip.current?.lookAt(null);
    addEventListener("pointermove", look, { passive: true });
    document.documentElement.addEventListener("pointerleave", away);
    return () => {
      removeEventListener("pointermove", look);
      document.documentElement.removeEventListener("pointerleave", away);
    };
  }, [watchesPointer]);

  return <div ref={host} className={className} style={{ width: size, height: size, flex: "none", position: "relative" }} />;
}
