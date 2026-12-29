import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { type Gesture, type PlayOptions, score } from "../../../ui/src/shared/tip/gestures.ts";
import { readModel } from "../../../ui/src/shared/tip/model.ts";
import { arm, both, PARAMS, type Partly, poseOf, type Prop, propIn, type TipPhase } from "../../../ui/src/shared/tip/pose.ts";
import { KEYS, Skeleton } from "../../../ui/src/shared/tip/skeleton.ts";

/*
 * Writes the app's poses as skin matrices, so that Blender can render exactly what the app shows:
 *   node assets/tip/source/poses.ts out.json
 */
const out = process.argv[2];
if (!out) throw new Error("usage: node poses.ts out.json");
const bytes = readFileSync(resolve(import.meta.dirname, "../../../ui/src/shared/tip/tip.glb"));
const { joints } = readModel(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
const skeleton = new Skeleton(joints);

const take = (pose: Partly, prop: Prop | null = null) => {
  const whole = { ...poseOf("resting"), ...pose };
  skeleton.solve(PARAMS.map((name) => whole[name]));
  return {
    joints: Object.fromEntries(joints.map(({ name }, i) => [name, [...skeleton.bones.subarray(i * 12, i * 12 + 12)]])),
    keys: Object.fromEntries(KEYS.map((key, i) => [key, [skeleton.keys[i * 2], skeleton.keys[i * 2 + 1]]])),
    prop: prop && skeleton.held > 0.02 ? { name: prop, at: [...skeleton.prop] } : null,
    size: skeleton.size,
  };
};
const phase = (name: TipPhase, given: Prop | null = null) => take(poseOf(name, given), propIn(name, given));
const gesture = (name: Gesture, options: PlayOptions = {}) => take(score(name, options).still, options.prop ?? null);

const POSES_OUT = {
  lean: {
    bow: 9, lean: 0, hx: 0, hy: -0.24, hz: 1.22, nod: 3, tilt: 6, look: 15, gazeX: 0, grin: 0.75, browL: 0.8, browR: 0.6,
    ...both(arm("L", [0.52, -0.20, 0.72], [0.52, -0.50, 0.82], [-0.08, -0.20, -1], [0.05, 1, -0.2], 10, 8)),
  },
};
const phases: TipPhase[] = ["resting", "listening", "thinking", "driving", "ready", "asking", "yielded", "done", "stuck", "asleep"];
const props: Prop[] = ["acorn", "card", "microphone", "screen", "key"];
writeFileSync(out, JSON.stringify({
  ...Object.fromEntries(phases.map((name) => [name, phase(name)])),
  ...Object.fromEntries(props.flatMap((prop, i) => [[`hold-${prop}`, phase("resting", prop)], [`up-${prop}`, gesture("hold_up", { prop, side: i % 2 ? "left" : "right" })]])),
  wave: gesture("wave"), climb: gesture("climb"), peek: gesture("peek"), clap: gesture("clap"),
  hero: take({ yaw: -13, look: 5, tilt: 6, gazeX: 0.6 }), side: take({ yaw: -76 }), back: take({ yaw: 180 }), blink: take({ lidTop: 1 }), half: take({ lidTop: 0.4 }), happy: take({ lidLow: 1 }),
  // For pictures outside the app's pages: the icon and the menu bar
  icon: take({ ...POSES_OUT.lean, y: 0 }), perched: take({ ...POSES_OUT.lean, look: 14, tilt: 0, turn: 0 }), gliding: take({ ...poseOf("driving"), turn: 0, tilt: 0, open: 0 }),
  cupping: take({ ...poseOf("listening"), tilt: -9 }), "mitts-up": take({ ...poseOf("yielded"), tilt: 0, look: 14, ...both(arm("L", [0.62, -0.08, 0.74], [0.98, -0.20, 0.96], [0.16, -0.12, 1], [-0.1, -1, 0], 2, 14)) }),
}));
