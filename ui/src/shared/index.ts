import { isTauri } from "@tauri-apps/api/core";
import type { Bridge } from "./bridge.ts";
import { mockBridge } from "./bridge-mock.ts";
import { tauriBridge } from "./bridge-tauri.ts";

export type * from "./bridge.ts";

/** True inside the app, false in a plain browser. */
export const inApp: boolean = isTauri();

/** Rust inside the app, the scripted stand-in everywhere else. */
export const bridge: Bridge = inApp ? tauriBridge : mockBridge;
