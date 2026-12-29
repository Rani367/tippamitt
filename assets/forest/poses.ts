import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { score } from "../../ui/src/shared/tip/gestures.ts";
import { readModel } from "../../ui/src/shared/tip/model.ts";
import { arm, both, leg, PARAMS, type Partly, poseOf, type Prop } from "../../ui/src/shared/tip/pose.ts";
import { KEYS, Skeleton } from "../../ui/src/shared/tip/skeleton.ts";

/* The three moments of the stills, from the app's own rig: node assets/forest/poses.ts poses.json */
const out = process.argv[2];
if (!out) throw new Error("usage: node poses.ts out.json");
const bytes = readFileSync(resolve(import.meta.dirname, "../../ui/src/shared/tip/tip.glb"));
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

writeFileSync(out, JSON.stringify({
  // Foot of the tree: at rest, eyes on the person
  start: take({ look: 8, tilt: 6, nod: 1, grin: 0.35, browL: 0.7, browR: 0.5 }),
  // A permission: one mitt up, with what it is for
  permissions: take({ ...score("hold_up", { side: "left", prop: "microphone" }).still }, "microphone"),
  mitt: take({ ...score("hold_up", { side: "left" }).still, open: 0.35 }),
  // Home: low on the legs, arms back, eyes on the notch
  home: take({
    squash: 0.13, bow: 10, lean: -5, hx: -0.05, hy: -0.17, hz: 1.24, nod: -13, tilt: 5, look: -5, gazeX: -0.45, gazeY: 0.75, open: 0.7, grin: 0.8, eye: 0.35, browL: 1.1, browR: 1.1, perk: 0.35, earL: 6, earR: 6,
    ...both({ ...arm("L", [0.60, 0.02, 0.66], [0.90, -0.10, 0.86], [0.55, -0.10, 0.82], [0, -1, -0.1], 0, 14), ...leg("L", [0.27, -0.24, 0.065], [0, 0, 20]) }),
  }),
}));
