import { type RefObject, useCallback, useLayoutEffect, useRef } from "react";

/**
 * For a row of buttons that change with what is going on: "Download" becomes "Pause". When the button that
 * has the focus goes away, the first one in the row takes it, so the keyboard keeps its place.
 */
export function useKeepFocus(): RefObject<HTMLDivElement | null> {
  const row = useRef<HTMLDivElement>(null);
  // Looked at while the old buttons are still there. By the time an effect runs the focus is already lost.
  const held = row.current?.contains(document.activeElement) ?? false;
  useLayoutEffect(() => {
    if (!held || (document.activeElement && document.activeElement !== document.body)) return;
    row.current?.querySelector<HTMLElement>("button:not(:disabled)")?.focus({ preventScroll: true });
  });
  return row;
}

/** For something that takes the place of what had the focus. Focuses the first match once it is on the page. */
export function useFocusNext(): (selector: string) => void {
  const wanted = useRef<string | null>(null);
  useLayoutEffect(() => {
    const next = wanted.current === null ? null : document.querySelector<HTMLElement>(wanted.current);
    if (!next) return;
    wanted.current = null;
    next.focus();
  });
  return useCallback((selector) => { wanted.current = selector; }, []);
}
