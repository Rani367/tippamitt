import { Matrix4, PerspectiveCamera, Scene, Vector2, Vector3, Vector4 } from "three";
import { forestLight, FOREST_VELVET } from "../forest/shaders.ts";
import { add, axesOf, dot, type V3, WAIST } from "../space.ts";
import { Body, type Shot, type Uniforms } from "./body.ts";
import type { Beam, Light } from "./light.ts";
import { type Cut, Outline, type Sight } from "./outline.ts";
import { ENCODE, type Lamps, STUDIO_AT, studioLight } from "./shader.ts";
import { RAISED, type Stage, TURNED } from "./stage.ts";

/** The light of the forest and that of his home, and the dark into which he goes. */
const LAMPS: Lamps = {
  key: "uniform vec3 KEY_AT;\n",
  light: /* glsl */ `
uniform float VELVET;
uniform float home;
uniform vec3 homeKey, homeFill, homeRimR, homeRimL, homeUp;
uniform vec4 darkUp, darkAcross;             // two ways in the picture, and how far he has to go there to the lip of the dark and to its middle
uniform float darkDeep;${ENCODE}${forestLight("outside")}${studioLight("inside", { key: "homeKey", fill: "homeFill", rimR: "homeRimR", rimL: "homeRimL", up: "homeUp" })}
vec3 daylight(vec3 n, vec3 p, float open, float shone, float wrap) {
  return mix(outside(n, p, open, shone, wrap), inside(n, p, open, shone, wrap), home);
}
vec3 finish(vec3 lit, vec3 p) {
  // It begins like the arch of a hollow: a little higher in the middle than at its sides.
  vec3 own = p - vec3(0.0, 0.0, ${WAIST});
  float up = dot(own, darkUp.xyz) - darkUp.w, across = dot(own, darkAcross.xyz) - darkAcross.w;
  return encode(lit * (1.0 - smoothstep(0.22, 0.92, up / darkDeep + 0.35 * min(1.0, across * across))));
}`,
};
/** Layers of his fur, as in the forest. */
const FUR = 7;
/** Between the front and the back of him, in units, whichever way he is turned. */
const DEEP = 4;
/** The lamps of his home as they lie in the picture there. */
const STUDIO = (() => {
  const a = (TURNED * Math.PI) / 180, b = (RAISED * Math.PI) / 180;
  const across: V3 = [Math.cos(a), Math.sin(a), 0], ahead: V3 = [-Math.sin(a) * Math.cos(b), Math.cos(a) * Math.cos(b), -Math.sin(b)], above: V3 = [-Math.sin(a) * Math.sin(b), Math.cos(a) * Math.sin(b), Math.cos(b)];
  const seen = (v: V3): V3 => [dot(v, across), dot(v, ahead), dot(v, above)], lamp = (at: V3): V3 => seen(add(at, [0, 0, -WAIST]));
  return { homeKey: lamp(STUDIO_AT.key), homeFill: lamp(STUDIO_AT.fill), homeRimR: lamp(STUDIO_AT.rimR), homeRimL: lamp(STUDIO_AT.rimL), up: seen([0, 0, 1]) };
})();

/** Draws Tip outside of every scene: turned any way, as near as he likes, under the light that he comes from and goes to. */
export class Airborne {
  readonly #stage: Stage;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera();
  readonly #body: Body;
  readonly #set: Uniforms;
  readonly #outline: Outline;
  readonly #own = new Matrix4();
  readonly #size = new Vector2(1, 1);
  #light: Light | null = null;

  constructor(stage: Stage) {
    this.#stage = stage;
    const v3 = (): { value: Vector3 } => ({ value: new Vector3() });
    this.#set = {
      view: { value: new Matrix4() }, eye: v3(), KEY_AT: v3(), keyLight: v3(), rimAt: v3(), rimLight: v3(), lampNear: v3(), lampLight: v3(), fillAt: v3(), fillLight: v3(), sunNear: v3(), sun: v3(), upward: v3(), under: v3(), over: v3(),
      VELVET: { value: 1 }, home: { value: 0 }, homeKey: v3(), homeFill: v3(), homeRimR: v3(), homeRimL: v3(), homeUp: v3(), darkUp: { value: new Vector4() }, darkAcross: { value: new Vector4() }, darkDeep: { value: 1 },
    };
    this.#body = new Body(stage.shapes, LAMPS, this.#set);
    this.#scene.add(...this.#body.meshes);
    this.#outline = new Outline(stage.shapes);
  }

  /** Makes everything ready for pictures up to this size. */
  async prepare(most: number): Promise<void> {
    this.#fit(most, most);
    await this.#stage.compile(this.#scene, this.#camera);
  }

  /** What shone on him where he comes from. */
  set light(light: Light) { this.#light = light; }

  /** A part of the picture with all of him in it. */
  around(shot: Pick<Shot, "skeleton">, sight: Sight): Cut { return this.#outline.around(shot, sight); }

  /** Draws that part of the picture into the upper left corner of a canvas. */
  draw(shot: Shot, sight: Sight, { left, top, width, height }: Cut, into: CanvasRenderingContext2D): void {
    const { renderer } = this.#stage;
    this.#fit(width, height);
    this.#body.pose(shot, FUR);
    this.#aim(sight, { left, top, width, height });
    this.#stage.paint(width, height, 0, () => renderer.render(this.#scene, this.#camera));
    into.clearRect(0, 0, into.canvas.width, into.canvas.height);
    into.drawImage(renderer.domElement, 0, renderer.domElement.height - height, width, height, 0, 0, width, height);
  }

  #fit(width: number, height: number): void {
    if (width <= this.#size.x && height <= this.#size.y) return;
    this.#size.set(Math.max(width, this.#size.x), Math.max(height, this.#size.y));
    this.#stage.renderer.setSize(this.#size.x, this.#size.y, false);
  }

  #aim({ turn, far, unit, beside: [bx, bz], home, dark }: Sight, { left, top, width, height }: Cut): void {
    const u = this.#set, [x, y, z] = axesOf(turn), light = this.#light!, f = unit * far, near = far - DEEP, end = far + DEEP;
    // From his own space to the picture around his middle.
    this.#own.set(x[0], y[0], z[0], -WAIST * z[0], x[1], y[1], z[1], -WAIST * z[1], x[2], y[2], z[2], -WAIST * z[2], 0, 0, 0, 1);
    // The eye is `far` before him and a little beside, and the picture is not turned to him.
    const [px, pz] = [f * bx, f * bz], sx = 2 / width, sz = 2 / height;
    (u.view!.value as Matrix4).set(
      sx * f, -sx * (px + left) - 1, 0, sx * f * bx * far - (sx * (px + left) + 1) * far,
      0, sz * (top - pz) + 1, sz * f, sz * f * bz * far + (sz * (top - pz) + 1) * far,
      0, (end + near) / (end - near), 0, (end + near) / (end - near) * far - 2 * end * near / (end - near),
      0, 1, 0, far,
    ).multiply(this.#own);
    const own = (v: V3): V3 => [dot(v, x), dot(v, y), dot(v, z)], point = (v: V3): V3 => add(own(v), [0, 0, WAIST]), put = (name: string, v: V3): void => { (u[name]!.value as Vector3).set(...v); };
    put("eye", point([-bx * far, -far, -bz * far]));
    // Lamps keep their place in the picture while he turns.
    const lamp = ({ at, colour }: Beam, to: string, shines: string, main = false): void => {
      put(to, point(add(at, [0, 0, -WAIST])));
      if (!main) { const v = u[to]!.value as Vector3; v.z -= 1; v.normalize(); }
      put(shines, colour);
    };
    lamp(light.key, "KEY_AT", "keyLight", true);
    lamp(light.rim, "rimAt", "rimLight");
    lamp(light.lamp, "lampNear", "lampLight");
    lamp(light.fill, "fillAt", "fillLight");
    put("sunNear", own(light.sun.at));
    put("sun", light.sun.colour);
    put("upward", own([0, 0, 1]));
    put("under", light.under);
    put("over", light.over);
    for (const name of ["homeKey", "homeFill", "homeRimR", "homeRimL"] as const) put(name, point(STUDIO[name]));
    put("homeUp", own(STUDIO.up));
    u.VELVET!.value = FOREST_VELVET + (1 - FOREST_VELVET) * home;
    u.home!.value = home;
    (u.darkUp!.value as Vector4).set(...own([0, 0, 1]), dark.lip);
    (u.darkAcross!.value as Vector4).set(...own([1, 0, 0]), dark.beside);
    u.darkDeep!.value = dark.deep;
  }
}
