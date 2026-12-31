import type { EngineStatus, PermissionKind, Permissions } from "../shared/bridge.ts";
import { allowed } from "../onboarding/permission.ts";
import { howFar, type Settle } from "../onboarding/settle.ts";
import { t } from "../shared/words.ts";

/** What stands under Tip as long as something is missing. No names, no parts, no choices. */
export interface Settling {
  title: string;
  words: string;
  /** From 0 to 1, while something is on its way. */
  share: number | null;
  /** The one thing that helps. */
  action: { label: string; does: "begin" | "anyway" | "storage" | "wake" | PermissionKind } | null;
}

/**
 * What macOS does not let Tip do, which can also be taken away long after the tour. Null when all is well, or when nothing
 * is known yet. Without the microphone people type, and may want it that way.
 */
export function locked(permissions: Permissions | null): Settling | null {
  if (!permissions) return null;
  const control = !allowed(permissions.control);
  if (!control && allowed(permissions.screen)) return null;
  const words = control ? t("macOS doesn’t let Tip click and type for you at the moment.") : t("macOS doesn’t let Tip see the screen at the moment.");
  return { title: t("Tip needs your yes"), words, share: null, action: { label: t("Turn on"), does: control ? "control" : "screen" } };
}

const upperFirst = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/** Null when Tip has all he needs, or when nothing is known yet. */
export function settling(now: Settle, engine: EngineStatus | null): Settling | null {
  // He can think. What is still on its way only makes him faster.
  if (now.state !== "here" && engine && (engine.state === "stopped" || engine.state === "starting" || engine.state === "ready")) return null;
  switch (now.state) {
    case "unknown": return null;
    case "here":
      if (engine?.state === "stuck") return { title: t("Out of action"), words: t("Restart your Mac, and Tip is back."), share: null, action: null };
      return engine?.state === "failed" ? { title: t("Out of action"), words: t("Tip can’t think right now. This usually helps:"), share: null, action: { label: t("Wake him up"), does: "wake" } } : null;
    case "unfit": return { title: t("Small jobs only"), words: t("On this Mac Tip can open apps, tidy your windows, change the volume and write down what you tell him."), share: null, action: null };
    case "new": return { title: t("New here"), words: t("Tip needs about {size} of room, and a while to settle in.", { size: now.room }), share: null, action: { label: t("Settle in"), does: "begin" } };
    case "full": return { title: t("Not enough room"), words: t("Make {size} of room, and Tip carries on.", { size: now.missing }), share: null, action: { label: t("See what takes up room"), does: "storage" } };
    case "costly": return { title: t("Waiting for Wi-Fi"), words: t("{size} are still to come, and your phone’s internet may cost you.", { size: now.rest }), share: null, action: { label: t("Use it anyway"), does: "anyway" } };
    case "damaged": return { title: t("Something is broken"), words: t("This copy of Tippamitt is damaged. Install it again, and Tip carries on."), share: null, action: null };
    case "coming": return { title: t("Settling in"), words: `${upperFirst(howFar(now))}.`, share: now.share, action: null };
  }
}
