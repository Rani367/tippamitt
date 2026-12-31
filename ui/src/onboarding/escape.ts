import { useEffect, useRef } from "react";

/** Two presses of Esc within this time stop everything, as `DOUBLE` in crates/app/src/talk.rs. */
const DOUBLE_MS = 500;

/** Hears Esc as Tip does while he works: twice, quickly, means stop. */
export function useEscape(isOn: boolean, onPress: (isSecond: boolean) => void): void {
  const press = useRef(onPress);
  press.current = onPress;
  useEffect(() => {
    if (!isOn) return;
    let last = -Infinity;
    const key = (e: KeyboardEvent): void => {
      if (e.code !== "Escape") return;
      // Or a window in full screen would leave it.
      e.preventDefault();
      if (e.repeat) return;
      const isSecond = performance.now() - last < DOUBLE_MS;
      last = performance.now();
      press.current(isSecond);
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [isOn]);
}
