import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Clock } from "../../gallery/clock.ts";
import { score } from "./gestures.ts";
import { readModel } from "./model.ts";
import { mirror, PARAMS, type Pose, POSES, poseOf, type TipPhase } from "./pose.ts";
import { Skeleton } from "./skeleton.ts";
import { Springs } from "./spring.ts";
import { Tip } from "./tip.ts";

const phases = Object.keys(POSES) as TipPhase[];

describe("springs", () => {
  it("lands on the target and stops, whatever the frame time", () => {
    for (const dt of [1 / 240, 1 / 60, 0.05, 0.5]) {
      const s = new Springs([0]);
      s.tune(0, 420, 34);
      s.target[0] = 100;
      let steps = 0;
      while (s.step(dt) && steps < 5000) steps++;
      expect(s.value[0]).toBe(100);
      expect(steps).toBeLessThan(5000);
    }
  });

  it("changes direction without a jump", () => {
    const s = new Springs([0]);
    s.tune(0, 300, 20);
    s.target[0] = 50;
    for (let i = 0; i < 10; i++) s.step(1 / 120);
    const before = s.value[0]!;
    s.target[0] = -50;
    s.step(1 / 120);
    expect(Math.abs(s.value[0]! - before)).toBeLessThan(5);
  });
});

const file = readFileSync("src/shared/tip/tip.glb");
const model = readModel(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer);
const values = (pose: Pose): number[] => PARAMS.map((name) => pose[name]);

describe("the model", () => {
  it("stays small enough to load at once", () => {
    expect(file.byteLength).toBeLessThan(3_000_000);
    expect((model.fur.full.length + model.solid.full.length) / 3).toBeLessThanOrEqual(25_000);
    expect(model.fur.light.length).toBeLessThan(model.fur.full.length);
  });

  it("gives every vertex whole weights on joints that exist", () => {
    for (const { attributes } of [model.fur, model.solid]) {
      const weights = attributes.WEIGHTS_0!.data, joints = attributes.JOINTS_0!.data;
      for (let i = 0; i < weights.length; i += 4) {
        expect(weights[i]! + weights[i + 1]! + weights[i + 2]! + weights[i + 3]!).toBe(255);
        expect(Math.max(...joints.subarray(i, i + 4))).toBeLessThan(model.joints.length);
      }
    }
  });

  it("refuses a file that is not a model", () => {
    expect(() => readModel(new ArrayBuffer(64))).toThrow("not a glTF file");
  });
});

describe("the skeleton", () => {
  it("bends to every pose, and to every pose in between", () => {
    const skeleton = new Skeleton(model.joints);
    for (const a of phases) for (const b of phases) for (const t of [0, 0.25, 0.5]) {
      const [p, q] = [values(poseOf(a)), values(poseOf(b))];
      skeleton.solve(p.map((n, i) => n + (q[i]! - n) * t));
      for (const n of [...skeleton.bones, ...skeleton.keys, ...skeleton.shaders, ...skeleton.ground]) expect(Number.isFinite(n)).toBe(true);
      // Nothing is torn off: every joint stays within reach of the body.
      for (let i = 0; i < model.joints.length; i++) {
        const { bind } = model.joints[i]!, bone = skeleton.bones.subarray(i * 12, i * 12 + 12);
        const from = /^(eye|lid)/.test(model.joints[i]!.name) ? [0, 0, 0] : [bind[3]!, bind[7]!, bind[11]!];
        for (let r = 0; r < 12; r += 4) expect(Math.abs(bone[r]! * from[0]! + bone[r + 1]! * from[1]! + bone[r + 2]! * from[2]! + bone[r + 3]!)).toBeLessThan(2.4);
      }
    }
  });

  it("shuts the eyes without blending two shut shapes", () => {
    const skeleton = new Skeleton(model.joints);
    for (const [lidTop, lidLow] of [[1, 0], [0, 1], [1, 1]] as const) {
      skeleton.solve(values({ ...poseOf("resting"), lidTop, lidLow }));
      const [blink, , half, , happy] = skeleton.keys;
      expect(blink! + half! + happy!).toBeCloseTo(1);
    }
  });

  it("mirrors a gesture and back again", () => {
    const pose = score("hold_up", { side: "right", prop: "key" }).still;
    expect(mirror(mirror(pose))).toEqual(pose);
  });
});

describe("Tip", () => {
  let clock: Clock;
  let host: HTMLElement;
  let tip: Tip;
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    clock = new Clock();
    host = document.createElement("div");
    document.body.append(host);
    tip = new Tip(host, { size: 96, reducedMotion: false });
  });
  afterEach(() => {
    tip.destroy();
    clock.release();
    vi.useRealTimers();
  });
  const drawing = (): string => JSON.stringify(tip.pose);

  it("comes to complete rest while asking, and stays there", () => {
    tip.setPhase("driving");
    clock.advance(500);
    tip.setPhase("asking");
    clock.advance(2500);
    expect(clock.pending).toBe(0);
    const before = drawing();
    tip.lookAt({ x: 900, y: 10 });
    clock.advance(1000);
    vi.advanceTimersByTime(30000);
    clock.advance(1000);
    expect(drawing()).toBe(before);
  });

  it("stops its loop in every phase that has nothing to show", () => {
    for (const phase of ["resting", "listening", "asking", "yielded", "done", "stuck", "asleep"] as const) {
      tip.setPhase(phase);
      clock.advance(24000);
      expect(clock.pending, phase).toBe(0);
    }
  });

  it("breathes at a quarter of the frames of a fast screen, and moves at all of them", async () => {
    let drawn = 0;
    // The clock begins where the page is. From here on the first blink comes at once, and the next one after the test.
    clock.advance(4000);
    const seen = new Tip(host, { size: 230, reducedMotion: false, drawer: Promise.resolve({ joints: model.joints, ready: true, watch: () => () => {}, draw: () => void drawn++ }) });
    await Promise.resolve();
    await Promise.resolve();
    clock.advance(1500);
    drawn = 0;
    clock.advance(1000);
    expect(seen.calm).toBe(true);
    expect(drawn).toBeGreaterThan(20);
    expect(drawn).toBeLessThanOrEqual(31);
    void seen.play("wave");
    drawn = 0;
    clock.advance(1000);
    expect(seen.calm).toBe(false);
    expect(drawn).toBeGreaterThan(110);
    seen.destroy();
  });

  it("follows the voice and is still in silence", () => {
    tip.setPhase("listening");
    clock.advance(3000);
    const quiet = drawing();
    tip.setSignal({ level: 0.8, speaking: true });
    clock.advance(200);
    expect(drawing()).not.toBe(quiet);
    tip.setSignal({ level: 0, speaking: false });
    clock.advance(3000);
    expect(drawing()).toBe(quiet);
    expect(clock.pending).toBe(0);
  });

  it("lets go within 120 ms", () => {
    tip.setPhase("driving");
    clock.advance(1000);
    tip.setPhase("yielded");
    clock.advance(120);
    for (const name of ["wxL", "wzL", "wxR", "wzR"] as const) expect(Math.abs(tip.pose[name] - poseOf("yielded")[name])).toBeLessThan(0.03);
  });

  it("resolves a gesture when it ends and when it is interrupted", async () => {
    const ended = vi.fn();
    void tip.play("wave").then(ended);
    clock.advance(3000);
    await Promise.resolve();
    expect(ended).toHaveBeenCalledOnce();
    const cut = vi.fn();
    void tip.play("peek").then(cut);
    clock.advance(100);
    tip.setPhase("yielded");
    await Promise.resolve();
    expect(cut).toHaveBeenCalledOnce();
  });

  it("lands a leap where it was going, also when interrupted", () => {
    void tip.play("leap", { to: { x: 248, y: 148 } });
    clock.advance(300);
    tip.setPhase("thinking");
    expect(tip.element.style.transform).toContain("translate(200.00px, 100.00px)");
    void tip.play("leap", { to: null });
    clock.advance(2000);
    expect(tip.element.style.transform).toBe("");
  });

  it("does not blink while somebody leads him, and blinks again afterwards", () => {
    const blinks = (): boolean => tip.pose.lidTop > 0.5;
    let shut = false;
    for (let t = 0; t < 9000; t += 20) { clock.advance(20); tip.lead(0.02, {}, () => {}); shut ||= blinks(); }
    expect(shut).toBe(false);
    tip.release();
    for (let t = 0; t < 9000; t += 20) { clock.advance(20); shut ||= blinks(); }
    expect(shut).toBe(true);
  });

  it("draws still poses with Reduce Motion", () => {
    const calm = new Tip(host, { size: 96, reducedMotion: true });
    calm.setPhase("thinking");
    const before = JSON.stringify(calm.pose);
    clock.advance(3000);
    expect(JSON.stringify(calm.pose)).toBe(before);
    calm.destroy();
  });

  it("leaves nothing behind", () => {
    tip.play("peek");
    tip.destroy();
    clock.advance(100);
    expect(host.childElementCount).toBe(0);
    expect(clock.pending).toBe(0);
  });
});
