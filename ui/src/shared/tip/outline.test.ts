import { readFileSync } from "node:fs";
import type { BufferGeometry } from "three";
import { expect, it } from "vitest";
import { facing, type V3, WAIST } from "../space.ts";
import { geometry } from "./body.ts";
import { readModel } from "./model.ts";
import { Outline, type Sight } from "./outline.ts";
import { INDEX, PARAMS, type Partly, POSES, poseOf, type TipPhase } from "./pose.ts";
import { Skeleton } from "./skeleton.ts";

const file = readFileSync("src/shared/tip/tip.glb"), model = readModel(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer);
const shapes = { joints: model.joints, solid: geometry(model.solid), fur: geometry(model.fur) };

/** Every point of him where the graphics card puts it, without the strands. */
function* pointsOf(shape: BufferGeometry, bones: Float32Array): Generator<V3> {
  const { position, joint, weight, fur } = shape.attributes;
  for (let i = 0; i < position!.count; i++) {
    const p = [position!.getX(i), position!.getY(i), position!.getZ(i)], lid = fur?.getY(i) ?? 0, k = lid > 0 ? lid / Math.hypot(...p) : 1, at = [0, 0, 0];
    for (let n = 0; n < 4; n++) {
      const w = weight!.getComponent(i, n), m = joint!.getComponent(i, n) * 12;
      for (let r = 0; r < 3; r++) at[r]! += w * (bones[m + r * 4]! * p[0]! * k + bones[m + r * 4 + 1]! * p[1]! * k + bones[m + r * 4 + 2]! * p[2]! * k + bones[m + r * 4 + 3]!);
    }
    yield at as unknown as V3;
  }
}

it("has all of him in it, whatever he does and however he is turned", () => {
  const outline = new Outline(shapes), skeleton = new Skeleton(model.joints), long: Partly = { squash: -0.25, hz: 1.4, perk: 1, earL: 40, earR: 40 };
  for (const phase of Object.keys(POSES) as TipPhase[]) for (const [ahead, up] of [[[0, -1, 0], [0, 0, 1]], [[0.7, -0.5, 0.2], [0.6, 0, 0.8]], [[-0.3, 0.9, 0], [-0.5, 0.2, 0.8]]] as const) {
    const pose = PARAMS.map((name) => long[name] ?? poseOf(phase)[name]), sight: Sight = { turn: facing(ahead, up), far: 11, unit: 100, beside: [0.1, -0.05], home: 0, dark: { lip: 9, beside: 0, deep: 1 } };
    // He is drawn as large as he is, wherever his pose puts him.
    pose[INDEX.size] = 1;
    skeleton.solve(pose);
    const { left, top, width, height } = outline.around({ skeleton }, sight), back = ahead.map((n) => -n / Math.hypot(...ahead)) as unknown as V3;
    const z = (() => { const d = up[0] * back[0] + up[1] * back[1] + up[2] * back[2], v = up.map((n, i) => n - back[i]! * d), l = Math.hypot(...v); return v.map((n) => n / l) as unknown as V3; })();
    const x: V3 = [back[1] * z[2] - back[2] * z[1], back[2] * z[0] - back[0] * z[2], back[0] * z[1] - back[1] * z[0]];
    let least = Infinity;
    for (const shape of [shapes.solid, shapes.fur]) for (const [a, b, c] of pointsOf(shape, skeleton.bones)) {
      const p = [0, 1, 2].map((i) => x[i]! * a + back[i]! * b + z[i]! * (c - WAIST)) as unknown as V3, k = (sight.unit * sight.far) / (sight.far + p[1]);
      const sx = (1.1 + p[0]) * k - 110, sy = -55 - (-0.55 + p[2]) * k;
      least = Math.min(least, sx - left, left + width - sx, sy - top, top + height - sy);
    }
    expect(least, `${phase}, ${ahead}`).toBeGreaterThan(0);
  }
});
