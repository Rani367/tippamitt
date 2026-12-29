import { Clock } from "../../../../ui/src/gallery/clock.ts";
import { MARGIN, openStage } from "../../../../ui/src/shared/tip/figure.ts";
import { type Gesture, type PlayOptions, score } from "../../../../ui/src/shared/tip/gestures.ts";
import { PARAMS, type Pose, poseOf, type Prop, propIn, type TipPhase } from "../../../../ui/src/shared/tip/pose.ts";
import { Skeleton } from "../../../../ui/src/shared/tip/skeleton.ts";
import { Tip } from "../../../../ui/src/shared/tip/index.ts";

/** Draws the live Tip on request, for review sheets and for the stills. Used from the console. */
const opened = await openStage();
if (!opened) throw new Error("this browser has no WebGL 2");
const stage = opened;
const skeleton = new Skeleton(stage.joints);

interface Look { pose: Partial<Pose>; prop?: Prop | null }

const phase = (name: TipPhase, given: Prop | null = null): Look => ({ pose: poseOf(name, given), prop: propIn(name, given) });
const gesture = (name: Gesture, options: PlayOptions = {}): Look => ({ pose: { ...poseOf("resting"), ...score(name, options).still }, prop: options.prop ?? null });

function draw({ pose, prop = null }: Look, size: number, density = 2): HTMLCanvasElement {
  const whole = { ...poseOf("resting"), ...pose };
  skeleton.solve(PARAMS.map((name) => whole[name]));
  const canvas = document.createElement("canvas");
  stage.draw({ skeleton, prop, size, density }, canvas);
  return canvas;
}

/** Fills the page with looks side by side. */
function sheet(looks: Record<string, Look>, size: number, { ground = "#dce5ef", tight = false, density = 2 } = {}): void {
  const into = document.getElementById("sheet")!;
  into.replaceChildren(...Object.entries(looks).map(([name, look]) => {
    const canvas = draw(look, size, density);
    const side = size * (1 + 2 * MARGIN);
    canvas.style.cssText = `width:${side}px;height:${side}px;display:block;margin:${tight ? -size * MARGIN * 0.6 : 0}px`;
    const words = document.createElement("figcaption");
    words.textContent = name;
    const figure = document.createElement("figure");
    figure.append(canvas, words);
    return figure;
  }));
  document.body.style.background = ground;
}

async function save(name: string, canvas: HTMLCanvasElement, type = "image/png", quality?: number): Promise<number> {
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, type, quality));
  // WebKit answers with a PNG when it is asked for WebP.
  if (blob?.type !== type) throw new Error(`this browser cannot write ${name} as ${type}`);
  const sent = await fetch(`/save/${name}`, { method: "POST", body: blob });
  if (!sent.ok) throw new Error(await sent.text());
  return blob.size;
}

/** One picture of several looks, saved as a file. */
async function strip(name: string, looks: Look[], size: number, ground = "#dce5ef", density = 1): Promise<number> {
  const side = Math.round(size * (1 + 2 * MARGIN) * density), canvas = document.createElement("canvas");
  canvas.width = side * looks.length;
  canvas.height = side;
  const into = canvas.getContext("2d")!;
  into.fillStyle = ground;
  into.fillRect(0, 0, canvas.width, side);
  looks.forEach((look, i) => into.drawImage(draw(look, size, density), i * side, 0));
  return save(name, canvas);
}

/** For the smallest sizes: a bigger head and bigger mitts, about the neck and the wrists. */
function bolder(): void {
  stage.joints.forEach(({ name }, i) => {
    const head = /^(head|jaw|tuft|ear|lid|eye)/.test(name), side = name.at(-1);
    const hand = /^(hand|fingers|thumb|cuff)/.test(name);
    if (!head && !hand) return;
    const k = head ? 1.1 : 1.2;
    const root = stage.joints.findIndex((j) => j.name === (head ? "head" : `hand.${side}`));
    const at = stage.joints[root]!.bind, from = skeleton.bones.subarray(root * 12, root * 12 + 12);
    const low = head ? -0.10 : 0;
    const pivot = pivots.get(root) ?? [0, 4, 8].map((r) => from[r]! * at[3]! + from[r + 1]! * at[7]! + from[r + 2]! * (at[11]! + low) + from[r + 3]!);
    pivots.set(root, pivot);
    const bone = skeleton.bones.subarray(i * 12, i * 12 + 12);
    for (let r = 0; r < 3; r++) for (let c = 0; c < 4; c++) bone[r * 4 + c] = bone[r * 4 + c]! * k + (c === 3 ? pivot[r]! * (1 - k) : 0);
  });
  pivots.clear();
}
const pivots = new Map<number, number[]>();

/** The acorn by itself: it keeps Tip's place in the hollow while he is out. */
function acorn(): HTMLCanvasElement {
  const whole = { ...poseOf("resting"), px: 0.16, py: 0, pz: 0.82, pa: -8, pt: 6, pw: 14, ps: 3.4 };
  skeleton.solve(PARAMS.map((param) => whole[param]));
  // Without bones, shade and shadow nothing of Tip is left in the picture.
  for (const part of [skeleton.bones, skeleton.shaders, skeleton.ground]) part.fill(0);
  const from = document.createElement("canvas"), to = document.createElement("canvas");
  stage.draw({ skeleton, prop: "acorn", size: 200, density: 2 }, from);
  const { data } = from.getContext("2d")!.getImageData(0, 0, from.width, from.height);
  let [left, top, right, low] = [from.width, from.height, 0, 0];
  for (let i = 3; i < data.length; i += 4) {
    if (data[i]! < 8) continue;
    const x = (i >> 2) % from.width, y = Math.floor((i >> 2) / from.width);
    [left, top, right, low] = [Math.min(left, x), Math.min(top, y), Math.max(right, x + 1), Math.max(low, y + 1)];
  }
  // As tall as the picture, in its middle.
  const high = low - top, k = 120 / high;
  to.width = 96;
  to.height = 120;
  const into = to.getContext("2d")!;
  into.imageSmoothingQuality = "high";
  into.drawImage(from, left, top, right - left, high, (96 - (right - left) * k) / 2, 0, (right - left) * k, 120);
  return to;
}

/** Every still the app needs, as WebP with a transparent ground. */
async function stills(): Promise<Record<string, number>> {
  const phases: TipPhase[] = ["resting", "listening", "thinking", "driving", "ready", "asking", "yielded", "done", "stuck", "asleep"];
  const props: Prop[] = ["acorn", "card", "microphone", "screen", "key"];
  const large: Record<string, Look> = {
    ...Object.fromEntries(phases.map((name) => [name, phase(name)])),
    ...Object.fromEntries(props.flatMap((prop) => [[`hold-${prop}`, phase("resting", prop)], [`up-${prop}-right`, gesture("hold_up", { prop, side: "right" })], [`up-${prop}-left`, gesture("hold_up", { prop, side: "left" })]])),
    "wave-right": gesture("wave", { side: "right" }), "wave-left": gesture("wave", { side: "left" }), climb: gesture("climb"), peek: gesture("peek"),
  };
  const sizes: Record<string, number> = {};
  for (const [name, look] of Object.entries(large)) sizes[name] = await save(`large/${name}.webp`, draw(look, 230, 2), "image/webp", 0.9);
  for (const name of phases) {
    const { pose, prop = null } = phase(name), whole = { ...poseOf("resting"), ...pose };
    skeleton.solve(PARAMS.map((param) => whole[param]));
    bolder();
    const canvas = document.createElement("canvas");
    stage.draw({ skeleton, prop, size: 64, density: 3 }, canvas);
    sizes[`small ${name}`] = await save(`small/${name}.webp`, canvas, "image/webp", 0.92);
  }
  sizes.acorn = await save("acorn.webp", acorn(), "image/webp", 0.92);
  return sizes;
}

/** Frames of a movement at a fixed interval, played by the app's own Tip on a virtual clock. */
async function film(name: string, from: TipPhase, act: (tip: Tip) => void, every: number, frames = 12, size = 150, ground = "#dce5ef"): Promise<number> {
  const host = document.createElement("div"), box = Math.round(size * (1 + 2 * MARGIN)), out = document.createElement("canvas");
  host.style.cssText = `position:fixed;left:0;top:0;width:${size}px;height:${size}px`;
  document.body.append(host);
  const clock = new Clock(), tip = new Tip(host, { size, phase: from, reducedMotion: false });
  // The model has long been loaded here, so Tip turns live within a few microtasks.
  await new Promise((done) => setTimeout(done, 60));
  clock.advance(200);
  act(tip);
  out.width = box * Math.min(frames, 12);
  out.height = box * Math.ceil(frames / 12);
  const into = out.getContext("2d")!;
  into.fillStyle = ground;
  into.fillRect(0, 0, out.width, out.height);
  for (let i = 0; i < frames; i++) {
    into.drawImage(tip.element.querySelector("canvas")!, (i % 12) * box, Math.floor(i / 12) * box, box, box);
    clock.advance(every);
  }
  tip.destroy();
  clock.release();
  host.remove();
  return save(name, out);
}

/**
 * Milliseconds per frame while Tip moves. `pose` is the skeleton, `script` everything up to the last
 * call into WebGL and the copy, `whole` that and the graphics card, over batches that end in one wait.
 */
function measure(size: number, density = 2): { pose: number; script: number; whole: number } {
  const canvas = document.createElement("canvas"), gl = stage.renderer.getContext(), pixel = new Uint8Array(4);
  const from = poseOf("thinking"), to = poseOf("driving"), batch = 24;
  const runs: [number, number, number][] = [];
  for (let run = 0; run < 24; run++) {
    let pose = 0;
    const start = performance.now();
    for (let i = 0; i < batch; i++) {
      const t = 0.5 + 0.5 * Math.sin((run * batch + i) / 9), before = performance.now();
      skeleton.solve(PARAMS.map((name) => from[name] + (to[name] - from[name]) * t));
      pose += performance.now() - before;
      stage.draw({ skeleton, prop: "acorn", size, density }, canvas);
    }
    const issued = performance.now();
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
    canvas.getContext("2d")!.getImageData(0, 0, 1, 1);
    if (run >= 6) runs.push([pose / batch, (issued - start) / batch, (performance.now() - start) / batch]);
  }
  const middle = (k: 0 | 1 | 2): number => Number(runs.map((r) => r[k]).toSorted((a, b) => a - b)[runs.length >> 1]!.toFixed(2));
  return { pose: middle(0), script: middle(1), whole: middle(2) };
}

const studio = { stills, acorn, film, measure, Tip, stage, skeleton, phase, gesture, draw, sheet, strip, save };
declare global { interface Window { studio: typeof studio } }
window.studio = studio;
sheet({ resting: phase("resting") }, 320);
