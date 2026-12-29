import type { PermissionKind, Permissions, PermissionState } from "../shared/bridge.ts";

/**
 * ask      the person has not been asked yet
 * waiting  macOS is asking, or System Settings is open
 * late     nothing was detected for a while, so say how to fix it
 * denied   macOS will not ask again by itself
 * on       allowed
 */
export type PermissionView = "ask" | "waiting" | "late" | "denied" | "on";

export const LATE_MS = 15_000;

export const allowed = (state: PermissionState): boolean => state === "granted" || state === "some_apps";

export function viewOf(state: PermissionState, asked: boolean, waited: number): PermissionView {
  if (allowed(state)) return "on";
  if (asked) return waited >= LATE_MS ? "late" : "waiting";
  return state === "denied" ? "denied" : "ask";
}

/** Permissions are asked for at three stops, in this order. */
export const KINDS: readonly PermissionKind[] = ["microphone", "screen", "control"];

/** The name of the page in System Settings. */
export function paneOf(kind: PermissionKind, permissions: Permissions): string {
  if (kind === "microphone") return "Microphone";
  if (kind === "screen") return "Screen & System Audio Recording";
  return permissions.control_name;
}
