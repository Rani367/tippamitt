import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it } from "vitest";
import { useKeepFocus } from "./keep-focus.ts";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function Row({ going }: { going: boolean }) {
  const row = useKeepFocus();
  return <div><div ref={row}>{!going && <button tabIndex={0}>Download</button>}{going && <button tabIndex={0}>Pause</button>}</div><button tabIndex={0} id="other">Other</button></div>;
}

it("hands the focus to the next button, and leaves it alone anywhere else", async () => {
  const host = document.body.appendChild(document.createElement("div"));
  const root = createRoot(host);
  await act(() => root.render(<Row going={false} />));
  host.querySelector("button")!.focus();
  await act(() => root.render(<Row going />));
  expect(document.activeElement?.textContent).toBe("Pause");
  host.querySelector<HTMLElement>("#other")!.focus();
  await act(() => root.render(<Row going={false} />));
  expect(document.activeElement?.id).toBe("other");
  await act(() => root.unmount());
});
