import { WebGLRenderer } from "three";
import { loadForest, type Scheme } from "./forest.ts";

/*
 * ?stop=0..6 (parts are fine) &scheme=dusk|morning. In the console:
 *   await studio.save("start.png", 0, "dusk", 1620, 1080)
 *   await studio.measure(2160, 1440)
 */
const canvas = document.querySelector<HTMLCanvasElement>("#forest")!;
const renderer = new WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: true });
renderer.setClearColor(0, 1);
const asked = new URLSearchParams(location.search);
const forest = await loadForest("../export");

function draw(stop: number, scheme: Scheme, w: number, h: number, dense = 1): void {
  renderer.setPixelRatio(dense);
  renderer.setSize(w, h);
  forest.at(stop, w / h, scheme);
  renderer.render(forest.scene, forest.camera);
}
const studio = {
  forest, renderer, draw,
  async save(name: string, stop: number, scheme: Scheme, w = 1620, h = 1080): Promise<string> {
    draw(stop, scheme, w, h);
    const { calls, triangles } = renderer.info.render;
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done));
    if (!blob) throw new Error("no picture");
    const answer = await fetch(`/save/${name}`, { method: "POST", body: blob });
    return `${name} ${answer.status}, ${calls} draw calls, ${triangles} triangles`;
  },
  /** Median milliseconds of a frame at each stop, script and graphics card together. */
  measure(w: number, h: number, frames = 40): Record<string, number> {
    const gl = renderer.getContext(), dot = new Uint8Array(4), out: Record<string, number> = {};
    for (let stop = 0; stop <= 6; stop += 0.5) {
      const times: number[] = [];
      for (let i = 0; i < frames; i++) {
        const from = performance.now();
        draw(stop + (i % 2) * 0.001, "dusk", w, h);
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, dot);
        times.push(performance.now() - from);
      }
      out[stop] = Math.round(times.sort((a, b) => a - b)[frames >> 1]! * 100) / 100;
    }
    return out;
  },
};
declare global { interface Window { studio: typeof studio } }
window.studio = studio;
const show = () => draw(Number(asked.get("stop") ?? 0), asked.get("scheme") === "morning" ? "morning" : "dusk", innerWidth, innerHeight, devicePixelRatio);
addEventListener("resize", show);
show();
