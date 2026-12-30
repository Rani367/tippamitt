import { bridge, inApp } from "../shared/index.ts";
import { followTextSize, onTextSize } from "../shared/text-size.ts";
import { followTongue } from "../shared/tongue.ts";
import { onTongue } from "../shared/words.ts";
import { Companion } from "./companion.ts";
import "./page.css";

await Promise.all([followTextSize(), followTongue()]);
let notch = await bridge.notch().catch(() => null);
if (!inApp && !new URLSearchParams(location.search).has("desktop")) {
  // A plain stand-in for the top of a desktop, so the panel can be judged where it will live.
  const { pretendDesktop } = await import("./desktop.ts");
  pretendDesktop(notch);
}

// The panel is measured once for a text size and a language. They rarely change, and every stream starts with a full
// snapshot, so a new panel picks up exactly where the old one was. Another display only changes the notch, right when
// the panel comes in, so that must not start anything over.
let companion = new Companion(document.body, bridge, { notch });
const renew = (): void => {
  companion.destroy();
  companion = new Companion(document.body, bridge, { notch });
};
onTextSize(renew);
onTongue(renew);
bridge.onNotch((next) => {
  if (next?.width === notch?.width && next?.height === notch?.height) return;
  notch = next;
  companion.setNotch(notch);
});
