import { BufferAttribute, DoubleSide, GLSL3, InstancedBufferAttribute, InstancedBufferGeometry, Matrix3, Mesh, NoBlending, PerspectiveCamera, RawShaderMaterial, Scene, Sphere, Vector3 } from "three";
import { axesOf, facing, RAD, smooth, unit, type V3 } from "../shared/space.ts";
import type { Light } from "../shared/tip/light.ts";
import { ENCODE } from "../shared/tip/shader.ts";
import type { Stage } from "../shared/tip/stage.ts";
import { type Flight, LANDS, OFF } from "./flight.ts";

/*
 * A few leaves from the rim of his hollow that the leap takes along. They fly in his wake: where he was a moment ago, round
 * and round behind him, and are gone before he is home.
 */
interface Leaf {
  /** Seconds behind him, how far beside his way, in his units, and where on that circle, in degrees. */
  late: number; wide: number; from: number;
  /** Degrees a second around his way, and around itself. */
  round: number; spins: number;
  /** From stem to tip, in his units, and its green, linear. */
  long: number; green: V3;
}
const LEAVES: readonly Leaf[] = [
  { late: 0.10, wide: 0.95, from: 200, round: -260, spins: 330, long: 0.40, green: [0.085, 0.262, 0.250] },
  { late: 0.17, wide: 2.0, from: 335, round: -210, spins: -290, long: 0.33, green: [0.140, 0.360, 0.310] },
  { late: 0.25, wide: 0.70, from: 90, round: -300, spins: 410, long: 0.36, green: [0.060, 0.200, 0.215] },
  { late: 0.33, wide: 1.45, from: 250, round: -180, spins: 260, long: 0.29, green: [0.110, 0.310, 0.265] },
  { late: 0.42, wide: 1.8, from: 60, round: -240, spins: -370, long: 0.26, green: [0.160, 0.400, 0.330] },
];
/** Side of the picture of one leaf, in pixels, and how much of it the leaf fills at the most. */
const CELL = 160, FILLS = 0.46;
/** Pieces along and across. */
const LONG = 14, WIDE = 6;

const VERTEX = /* glsl */ `precision highp float;
uniform mat3 turns[${LEAVES.length}];
uniform vec3 bends[${LEAVES.length}];        // how far its sides fold up, how far it curls, and its length in the picture
in vec2 position;                            // along the leaf from 0 to 1, across from -1 to 1
in float leaf;
out vec3 at, colour;
out vec2 place;
uniform vec3 greens[${LEAVES.length}];
vec3 shape(vec2 p, vec3 bend) {
  float wide = 0.30 * pow(sin(3.14159 * pow(p.x, 0.80)), 0.85), across = p.y * wide, curl = bend.y * (p.x - 0.4);
  vec3 stem = abs(curl) < 1e-3 ? vec3(p.x - 0.5, 0.0, 0.0) : vec3(sin(curl) / bend.y - 0.1, 0.0, (1.0 - cos(curl)) / bend.y);
  return stem + vec3(0.0, across * cos(bend.x), abs(across) * sin(bend.x) + 0.02 * sin(p.x * 19.0) * abs(p.y));
}
void main() {
  int i = int(leaf);
  place = position;
  colour = greens[i];
  vec3 p = turns[i] * shape(position, bends[i]);
  at = p;
  // Side by side in one strip. The picture has x to the right, y into it and z up.
  gl_Position = vec4((leaf + 0.5 + p.x * bends[i].z) / ${LEAVES.length}.0 * 2.0 - 1.0, p.z * bends[i].z * 2.0, p.y * 0.5, 1.0);
}`;
const FRAGMENT = /* glsl */ `precision highp float;
uniform vec3 keyTo, keyLight, rimTo, rimLight, under, over;
in vec3 at, colour;
in vec2 place;
out vec4 result;${ENCODE}
void main() {
  vec3 n = normalize(cross(dFdx(at), dFdy(at)));
  if (n.y > 0.0) n = -n;                     // the side that we see
  float rib = 1.0 - smoothstep(0.02, 0.09, abs(place.y)), veins = smoothstep(0.86, 1.0, abs(sin((place.x * 7.0 - abs(place.y) * 1.1) * 3.14159)));
  vec3 c = mix(colour * vec3(0.66, 0.72, 0.84), colour * 1.18, smoothstep(0.0, 1.0, place.x));
  c = mix(c, c * 1.65 + 0.012, max(rib * 0.8, veins * 0.22));
  // A leaf is thin: what shines on its back comes through, warmer.
  float key = dot(n, keyTo), rim = dot(n, rimTo);
  vec3 lit = c * (mix(under, over, 0.5 + 0.5 * n.z) * 1.5 + keyLight * (max(key, 0.0) + 0.45 * max(-key, 0.0) * vec3(1.0, 1.08, 0.6)) + rimLight * (max(rim, 0.0) + 0.4 * max(-rim, 0.0)));
  result = vec4(encode(lit), 1.0);
}`;

export class Leaves {
  /** One small picture for each of them. They belong behind him, or they would hide his face. */
  readonly pictures: readonly HTMLCanvasElement[];
  readonly #stage: Stage;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera();
  readonly #material: RawShaderMaterial;

  constructor(stage: Stage) {
    this.#stage = stage;
    const shape = new InstancedBufferGeometry(), points: number[] = [], corners: number[] = [];
    for (let i = 0; i <= LONG; i++) for (let j = 0; j <= WIDE; j++) points.push(i / LONG, (j / WIDE) * 2 - 1);
    for (let i = 0; i < LONG; i++) for (let j = 0; j < WIDE; j++) { const a = i * (WIDE + 1) + j, b = a + WIDE + 1; corners.push(a, b, a + 1, a + 1, b, b + 1); }
    shape.setAttribute("position", new BufferAttribute(new Float32Array(points), 2));
    shape.setAttribute("leaf", new InstancedBufferAttribute(Float32Array.from(LEAVES, (_, i) => i), 1));
    shape.setIndex(corners);
    shape.instanceCount = LEAVES.length;
    // Its points are places on a leaf and not in space, so three.js must not measure them.
    shape.boundingSphere = new Sphere();
    const v3 = (): { value: Vector3 } => ({ value: new Vector3() });
    this.#material = new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader: VERTEX, fragmentShader: FRAGMENT, side: DoubleSide, blending: NoBlending,
      uniforms: { turns: { value: LEAVES.map(() => new Matrix3()) }, bends: { value: LEAVES.map(() => new Vector3()) }, greens: { value: LEAVES.map(({ green }) => new Vector3(...green)) }, keyTo: v3(), keyLight: v3(), rimTo: v3(), rimLight: v3(), under: v3(), over: v3() },
    });
    const mesh = new Mesh(shape, this.#material);
    mesh.frustumCulled = mesh.matrixAutoUpdate = false;
    mesh.onBeforeRender = () => { this.#material.uniformsNeedUpdate = true; };
    this.#scene.add(mesh);
    this.pictures = LEAVES.map(() => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = CELL;
      canvas.hidden = true;
      return canvas;
    });
  }

  prepare(): Promise<void> { return this.#stage.compile(this.#scene, this.#camera); }

  /** The light that they had in the tree. */
  set light({ key, rim, under, over }: Light) {
    const u = this.#material.uniforms, put = (name: string, v: V3): void => { (u[name]!.value as Vector3).set(...v); };
    put("keyTo", unit(key.at));
    put("keyLight", key.colour);
    put("rimTo", unit(rim.at));
    put("rimLight", rim.colour);
    put("under", under);
    put("over", over);
  }

  draw(flight: Flight): void {
    const t = flight.elapsed, isAway = t < OFF || t > LANDS;
    for (const canvas of this.pictures) canvas.hidden = isAway;
    if (isAway) return;
    const { renderer } = this.#stage, { turns, bends } = this.#material.uniforms as { turns: { value: Matrix3[] }; bends: { value: Vector3[] } }, sharp = Math.min(2, Math.max(1, devicePixelRatio || 1));
    const places = LEAVES.map(({ late, wide, from, round, spins, long }, i) => {
      const at = flight.spot(t - late), grown = smooth(OFF + late * 0.7, OFF + late * 0.7 + 0.22, t) * (1 - smooth(LANDS - 0.55, LANDS - 0.12 - late * 0.3, t)), way = (from + round * (t - OFF)) * RAD, off = wide * smooth(OFF, OFF + 0.6, t);
      const own = spins * RAD * (t - OFF), axis: V3 = unit([Math.cos(way * 0.6), Math.sin(own * 0.31) * 0.5, Math.sin(way * 0.6)]);
      const [x, y, z] = axesOf(facing(unit([Math.cos(own) * 0.8, -Math.sin(own), 0.35 * Math.cos(own * 1.7)]), axis));
      turns.value[i]!.set(z[0], x[0], y[0], z[1], x[1], y[1], z[2], x[2], y[2]);
      const size = at.unit * long * grown, share = Math.min(FILLS * 2, (size * sharp) / CELL);
      bends.value[i]!.set(0.42 + 0.22 * Math.sin(own * 1.3), 0.9 + 0.5 * Math.sin(own * 0.9 + i), Math.max(1e-3, share));
      return { x: at.x + Math.cos(way) * off * at.unit, y: at.y + (Math.sin(way) * 0.62 + 0.25) * off * at.unit, scale: share ? size / share / CELL : 0 };
    });
    this.#stage.paint(CELL * LEAVES.length, CELL, 0, () => renderer.render(this.#scene, this.#camera));
    places.forEach(({ x, y, scale }, i) => {
      const canvas = this.pictures[i]!, into = canvas.getContext("2d")!;
      into.clearRect(0, 0, CELL, CELL);
      into.drawImage(renderer.domElement, i * CELL, renderer.domElement.height - CELL, CELL, CELL, 0, 0, CELL, CELL);
      canvas.style.transform = `translate(${x - (CELL * scale) / 2}px, ${y - (CELL * scale) / 2}px) scale(${scale})`;
    });
  }
}
