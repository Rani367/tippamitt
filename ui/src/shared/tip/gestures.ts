import type { Point } from "../bridge.ts";
import { arm, both, GLIDE, leg, mirror, type Partly, poseOf, POSES, type Prop, REST, tail } from "./pose.ts";

export type Gesture = "clap" | "wave" | "leap" | "peek" | "climb" | "let_go" | "hold_up" | "toss";
export type Side = "left" | "right";

export interface PlayOptions {
  /** wave, hold_up: which mitt, as we see it. Default "right". */
  side?: Side;
  /** hold_up: what is in the mitt. */
  prop?: Prop;
  /** hold_up, peek, let_go: stay until the next phase or gesture. */
  hold?: boolean;
  /** leap: where Tip's middle lands, in page (client) pixels. null glides home. */
  to?: Point | null;
  /** leap: size on landing, relative to now. Default 1. */
  scale?: number;
  /** wave: number of waves. climb: number of reaches. */
  times?: number;
  /** leap: flight time in milliseconds. */
  duration?: number;
}

export interface Frame { at: number; pose: Partly; snap?: boolean }
export interface Score { frames: Frame[]; length: number; still: Partly; hold: boolean; haste?: number; clip?: boolean; prop?: Prop }

/** From one reach of a climb to the next, in milliseconds. */
export const REACHING = 300;

/** When a tossed acorn lies in the store, in milliseconds. */
export const TOSSED = 640;

/** One step up the trunk, seen from behind: one mitt and the other foot reach. */
function reach(n: number): Partly {
  const step: Partly = {
    y: 0.12, yaw: 194, turn: 4, bow: 2, lean: 3, twist: 0, nod: -9, tilt: -3, look: 0, hx: 0, hy: -0.06, hz: 1.27, earL: 6, earR: 6, squash: -0.04, grin: 0.3,
    ...arm("L", [0.62, -0.20, 1.00], [0.74, -0.38, 1.34], [0.05, -0.12, 1], [0, -1, 0], 10, 8), ...arm("R", [-0.60, -0.20, 0.62], [-0.78, -0.40, 0.74], [-0.05, -0.12, 1], [0, -1, 0], 10, 8),
    ...leg("L", [0.34, -0.22, 0.02], [-50, 0, 20]), ...leg("R", [-0.36, -0.26, 0.20], [-50, 0, -20]),
  };
  // The tail hangs to one side and only sways: swapping sides would fold it through itself.
  const hang = (sway: number): Partly => tail([0.02, 0.44, 0], [0.10 + sway * 0.3, 0.55, -0.24], [0.32 + sway * 0.7, 0.57, -0.36], [0.60 + sway, 0.57, -0.26 - sway * 0.6], [0, 1, 0.15]);
  return n % 2 === 0 ? { ...step, ...hang(0) } : { ...mirror(step), yaw: 194, ...hang(-0.14) };
}

export function score(gesture: Gesture, options: PlayOptions): Score {
  // Gestures are written for the mitt on our right, which is Tip's left. We stand a little to the right of
  // him, so a plain mirror picture would turn his far eye out of sight.
  const face = (pose: Partly): Partly => {
    if (options.side !== "left") return pose;
    const turned = mirror(pose);
    return { ...turned, look: (turned.look ?? 0) + 9, gazeX: (turned.gazeX ?? 0) * 0.75 };
  };
  const hold = options.hold ?? false;
  switch (gesture) {
    case "clap": {
      const glad: Partly = { lidLow: 1, open: 0.8, browL: 1, browR: 1, look: 11, tilt: 7 };
      const apart: Partly = { ...glad, ...both(arm("L", [0.58, -0.14, 0.60], [0.42, -0.42, 0.56], [-0.02, -0.40, 1], [-1, -0.1, 0], 0, 6)), squash: -0.04 };
      const together: Partly = { ...glad, ...POSES.done, squash: 0.05, perk: 0.4, open: 1 };
      return { frames: [{ at: 0, pose: apart }, { at: 190, pose: together }, { at: 330, pose: { ...together, squash: -0.03, y: 0.06 } }], length: 600, still: together, hold: false, haste: 1.5 };
    }
    case "wave": {
      const up = (angle: number): Partly => {
        const a = (angle * Math.PI) / 180;
        return face({ ...arm("L", [0.62, -0.08, 0.80], [0.88, -0.20, 1.04], [Math.sin(a), -0.12, Math.cos(a)], [0, -1, 0], 2, 12), look: 13, tilt: 4, lidLow: 0.1, open: 0.8, browL: 1, browR: 1, perk: 0.25 });
      };
      const times = options.times ?? 3;
      const frames: Frame[] = [{ at: 0, pose: up(8) }];
      for (let i = 0; i < times; i++) frames.push({ at: 180 + i * 300, pose: up(44) }, { at: 330 + i * 300, pose: up(-18) });
      return { frames, length: 330 + times * 300, still: up(10), hold };
    }
    case "leap":
      return { frames: [{ at: 0, pose: { squash: 0.15, gazeY: 0.4, nod: -4 } }, { at: 130, pose: { ...REST, ...GLIDE } }], length: 130 + (options.duration ?? 720), still: {}, hold: false };
    case "peek": {
      const edge: Partly = { ...both(arm("L", [0.50, -0.20, 0.62], [0.50, -0.42, 0.80], [-0.02, -1, -0.12], [0, -0.15, -1], 26, 6)), look: 12, bow: 6, hy: -0.16, perk: 0.25 };
      const low: Partly = { ...edge, y: -0.86, eye: 0.9, browL: 0.8, browR: 0.8 };
      const out: Partly = { ...edge, y: -0.52, gazeX: 0, lidLow: 0.1, open: 0.75, browL: 1, browR: 1 };
      return {
        frames: [
          { at: 0, pose: { ...edge, y: -2.4 }, snap: true },
          { at: 30, pose: { ...low, gazeX: -0.8 } },
          { at: 650, pose: { ...low, gazeX: 0.8 } },
          { at: 1200, pose: out },
        ],
        length: 1800, still: out, hold, clip: true,
      };
    }
    case "climb": {
      const times = options.times ?? 6;
      return { frames: Array.from({ length: times }, (_, i) => ({ at: i * REACHING, pose: reach(i) })), length: times * REACHING, still: reach(0), hold };
    }
    case "let_go": {
      const up = poseOf("yielded");
      return { frames: [{ at: 0, pose: up }], length: 900, still: up, hold, haste: 3.4 };
    }
    case "toss": {
      // An acorn flies into the store beside him, and the next one comes out of his fur.
      const eyes: Partly = { look: 20, gazeX: 0.85, gazeY: -0.1 };
      const free: Partly = { ...eyes, ...arm("L", [0.62, -0.18, 0.72], [0.96, -0.32, 0.98], [0.70, -0.20, 0.66], [-0.10, -1, 0.1], 4, 14), lean: 4, grin: 0.6, browL: 0.9, browR: 0.7 };
      const own: Partly = { px: 0, py: -0.74, pz: 0.50, pa: 0, pw: 6, pt: -8, ps: 0 };
      return {
        frames: [
          { at: 0, pose: { ...eyes, ...arm("L", [0.58, -0.14, 0.44], [0.50, -0.46, 0.34], [0.30, -0.60, 0.60], [-0.4, 0.2, 1], 14, 10), px: 0.42, py: -0.70, pz: 0.44, pa: -20, squash: 0.06, lean: -3 } },
          { at: 210, pose: { ...free, px: 1.35, py: -0.42, pz: 1.75, pa: -140, squash: -0.03 } },
          { at: 350, pose: { ...free, px: 2.14, py: -0.03, pz: 1.35, pa: -260 } },
          { at: 470, pose: { ...free, px: 2.14, py: -0.03, pz: 0.76, pa: -330 } },
          { at: TOSSED, pose: { ...free, ps: 0, px: 2.14, py: -0.03, pz: 0.76, pa: -330 } },
          { at: TOSSED + 160, pose: own, snap: true },
          { at: TOSSED + 180, pose: { lidLow: 0.3, grin: 0.6, squash: 0.03 } },
        ],
        length: TOSSED + 700, still: {}, hold: false, prop: "acorn",
      };
    }
    case "hold_up": {
      const empty = options.prop === undefined;
      // A wide thing goes further out, clear of the eye. Seen from here the right mitt is nearer the face.
      const right = options.side !== "left", wide = options.prop === "screen" || options.prop === "card";
      const [out, down] = wide ? (right ? [0.16, 0.06] : [0.10, 0]) : [empty ? 0.08 : 0, 0];
      const up = face({
        ...arm("L", [0.64 + out / 2, -0.12, 0.72], [0.79 + out, -0.36, (empty ? 0.98 : 0.84) - down], [0.16, -0.30, 1], [-0.10, -1, 0.1], empty ? 6 : 26, 12),
        px: 0.88 + out, py: -0.66, pz: 1.20 - down, pa: 5, pw: 10, pt: 0, ps: empty ? 0 : 1.1, look: 10, gazeX: 0.45, gazeY: 0.2, tilt: -4, grin: 0.5, browL: 0.8, browR: 0.6,
      });
      // The tail swings to the free side, so the raised mitt has room.
      if (right) Object.assign(up, tail([-0.36, 0.60, 0.09], [-0.71, 0.62, 0.56], [-0.70, 0.50, 1.02], [-0.84, 0.72, 1.42], [0.2, -1, 0.15]));
      return { frames: [{ at: 0, pose: up }], length: 1600, still: up, hold: options.hold ?? true, prop: options.prop };
    }
  }
}
