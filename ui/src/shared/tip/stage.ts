import {
  BufferAttribute, type BufferGeometry, CustomBlending, DataTexture, DoubleSide, FloatType, GLSL3, InstancedBufferGeometry, type IUniform, LinearFilter, LinearMipmapLinearFilter, Matrix4, Mesh, NearestFilter,
  NoBlending, OneFactor, OneMinusSrcAlphaFactor, PerspectiveCamera, PlaneGeometry, RawShaderMaterial, RepeatWrapping, RGBAFormat, Scene, SRGBColorSpace, Texture, Vector3, WebGLRenderer,
} from "three";
import { MARGIN } from "./figure.ts";
import { type MeshData, type Model, readModel } from "./model.ts";
import type { Prop } from "./pose.ts";
import { furFragment, furVertex, groundFragment, groundVertex, solidFragment, solidVertex } from "./shader.ts";
import { KEYS, type Skeleton } from "./skeleton.ts";
import modelUrl from "./tip.glb?url";

/** What one Tip wants drawn. */
export interface Shot {
  skeleton: Skeleton;
  prop: Prop | null;
  /** Side of Tip's box in CSS pixels, and device pixels for each of them. */
  size: number;
  density: number;
}

/** The box around Tip is this many model units high. His feet stand at 95.5 % of it. */
const BOX = 2.2;
const MIDDLE = new Vector3(0.16, 0, 1.0);
const TURNED = 14;
const RAISED = 5;
const FAR = 13;
/** Fur layers for a size in CSS pixels. Small Tips have fewer and coarser strands, so that each can be seen. */
function furFor(size: number): { layers: number; coarse: number; lengthen: number; light: boolean } {
  const t = Math.min(1, Math.max(0, (size - 48) / 190));
  return { layers: Math.round(4 + 8 * t), coarse: 0.34 + 0.56 * t, lengthen: 1.35 - 0.3 * t, light: size <= 80 };
}

type Uniforms = Record<string, IUniform>;

/** The one WebGL context of a page. Every Tip is drawn here and copied into its own canvas. */
export class Stage {
  readonly #renderer: WebGLRenderer;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera();
  readonly #shared: Uniforms;
  readonly #fur: { mesh: Mesh<InstancedBufferGeometry, RawShaderMaterial>; full: BufferAttribute; light: BufferAttribute };
  readonly #props: Record<Prop, Mesh<BufferGeometry, RawShaderMaterial>>;
  readonly #held: Uniforms;
  readonly #ground: Mesh<BufferGeometry, RawShaderMaterial>;
  readonly #watchers = new Set<() => void>();
  readonly joints: Model["joints"];
  #ready = true;
  #side = 0;

  static async open(): Promise<Stage> {
    const file = await fetch(modelUrl);
    if (!file.ok) throw new Error(`tip.glb: ${file.status}`);
    const model = readModel(await file.arrayBuffer());
    const read = async (picture: Blob, colour = false): Promise<Texture> => {
      const texture = new Texture(await createImageBitmap(picture, { premultiplyAlpha: "none", colorSpaceConversion: "none" }));
      texture.wrapS = texture.wrapT = RepeatWrapping;
      texture.magFilter = LinearFilter;
      texture.minFilter = LinearMipmapLinearFilter;
      texture.flipY = false;
      // Fur on an outline is seen at a grazing angle, where plain mipmaps would blur its strands away.
      texture.anisotropy = 8;
      if (colour) texture.colorSpace = SRGBColorSpace;
      texture.needsUpdate = true;
      return texture;
    };
    const { strands, knit, iris } = model.pictures;
    return new Stage(model, await read(strands), await read(knit), await read(iris, true));
  }

  private constructor(model: Model, strands: Texture, knit: Texture, iris: Texture) {
    this.joints = model.joints;
    this.#renderer = new WebGLRenderer({ alpha: true, antialias: true, premultipliedAlpha: true, stencil: false, powerPreference: "low-power" });
    this.#renderer.autoClear = false;
    this.#renderer.setClearColor(0, 0);
    this.#renderer.info.autoReset = false;
    this.#frame();
    const eye = this.#camera.position;
    this.#shared = {
      view: { value: new Matrix4().multiplyMatrices(this.#camera.projectionMatrix, this.#camera.matrixWorldInverse) }, eye: { value: eye }, bones: { value: new Float32Array(model.joints.length * 12) }, keys: { value: new Float32Array(KEYS.length * 2) },
      shaders: { value: new Float32Array(16) }, relief: { value: 1 }, strands: { value: strands }, knit: { value: knit }, iris: { value: iris },
      layers: { value: 0 }, grow: { value: 1 }, lengthen: { value: 1 }, coarse: { value: 1 },
    };
    const count = model.joints.length;
    const solid = (data: MeshData, uniforms: Uniforms): Mesh<BufferGeometry, RawShaderMaterial> => {
      const mesh = new Mesh<BufferGeometry, RawShaderMaterial>(geometry(data), new RawShaderMaterial({
        glslVersion: GLSL3, vertexShader: solidVertex(count), fragmentShader: solidFragment, blending: NoBlending, side: DoubleSide, uniforms: { ...this.#shared, morphs: { value: table(data) }, ...uniforms },
      }));
      return this.#add(mesh, 0);
    };
    solid(model.solid, {});
    // A prop hangs on one matrix of its own, the first of its bones.
    this.#held = { bones: { value: new Float32Array(count * 12) }, shaders: { value: new Float32Array(16) } };
    this.#props = Object.fromEntries(Object.entries(model.props).map(([name, data]) => [name, solid(data, this.#held)])) as Record<Prop, Mesh<BufferGeometry, RawShaderMaterial>>;

    const coat = new Mesh<InstancedBufferGeometry, RawShaderMaterial>(geometry(model.fur), new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader: furVertex(count), fragmentShader: furFragment, transparent: true, blending: CustomBlending, blendSrc: OneFactor, blendDst: OneMinusSrcAlphaFactor,
      uniforms: { ...this.#shared, morphs: { value: table(model.fur) } },
    }));
    this.#fur = { mesh: this.#add(coat, 1), full: coat.geometry.index!, light: new BufferAttribute(model.fur.light, 1) };
    this.#ground = this.#add(new Mesh<BufferGeometry, RawShaderMaterial>(new PlaneGeometry(2, 2), new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader: groundVertex, fragmentShader: groundFragment, transparent: true, depthWrite: false, blending: CustomBlending, blendSrc: OneFactor, blendDst: OneMinusSrcAlphaFactor,
      uniforms: { view: this.#shared.view!, ground: { value: new Float32Array(4) } },
    })), -1);

    const canvas = this.#renderer.domElement;
    canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.#ready = false;
      this.#tell();
    });
    canvas.addEventListener("webglcontextrestored", () => {
      this.#ready = true;
      this.#side = 0;
      this.#tell();
    });
  }

  /** False while the graphics card has taken the context away. */
  get ready(): boolean {
    return this.#ready;
  }

  /** The renderer, for measuring and for tests of context loss. */
  get renderer(): WebGLRenderer {
    return this.#renderer;
  }

  /** Calls back when the context is lost and when it is back. */
  watch(changed: () => void): () => void {
    this.#watchers.add(changed);
    return () => void this.#watchers.delete(changed);
  }

  /** Draws a Tip into its canvas. The canvas shows the box and a margin around it. */
  draw(shot: Shot, canvas: HTMLCanvasElement): void {
    const side = Math.round(shot.size * (1 + 2 * MARGIN) * shot.density);
    if (canvas.width !== side) canvas.width = canvas.height = side;
    const into = canvas.getContext("2d");
    if (!into) return;
    // Small drawings are made twice as large and averaged down, which keeps single strands calm.
    const over = side <= 700 ? 2 : 1;
    const drawn = this.render(shot, side * over);
    into.clearRect(0, 0, side, side);
    into.imageSmoothingQuality = "high";
    into.drawImage(this.#renderer.domElement, 0, this.#side - drawn, drawn, drawn, 0, 0, side, side);
  }

  /** Draws into the lower left corner of the shared canvas and returns the side of that square. */
  render({ skeleton, prop, size }: Shot, side: number): number {
    const renderer = this.#renderer;
    if (side > this.#side) {
      this.#side = side;
      renderer.setSize(side, side, false);
    }
    const { layers, coarse, lengthen, light } = furFor(size);
    const set = this.#shared;
    set.bones!.value = skeleton.bones;
    set.keys!.value = skeleton.keys;
    set.shaders!.value = skeleton.shaders;
    set.layers!.value = layers;
    set.coarse!.value = coarse;
    set.lengthen!.value = lengthen;
    set.grow!.value = skeleton.size;
    set.relief!.value = size < 90 ? 0.6 : 1;
    const { mesh, full, light: few } = this.#fur;
    mesh.geometry.setIndex(light ? few : full);
    mesh.geometry.instanceCount = layers + 1;
    const holds = skeleton.held > 0.02 ? prop : null;
    for (const [name, held] of Object.entries(this.#props)) held.visible = name === holds;
    if (holds) {
      (this.#held.bones!.value as Float32Array).set(skeleton.prop);
      (this.#held.shaders!.value as Float32Array).set(skeleton.shaders);
    }
    this.#ground.visible = skeleton.ground[3]! > 0.01;
    this.#ground.material.uniforms.ground!.value = skeleton.ground;

    renderer.setViewport(0, 0, side, side);
    renderer.setScissor(0, 0, side, side);
    renderer.setScissorTest(true);
    renderer.clear();
    renderer.render(this.#scene, this.#camera);
    return side;
  }

  #tell(): void {
    for (const changed of [...this.#watchers]) changed();
  }

  #add<T extends Mesh>(mesh: T, order: number): T {
    mesh.frustumCulled = false;
    mesh.matrixAutoUpdate = false;
    mesh.renderOrder = order;
    mesh.onBeforeRender = () => { (mesh.material as RawShaderMaterial).uniformsNeedUpdate = true; };
    this.#scene.add(mesh);
    return mesh;
  }

  #frame(): void {
    const camera = this.#camera;
    const a = (TURNED * Math.PI) / 180, b = (RAISED * Math.PI) / 180;
    camera.up.set(0, 0, 1);
    camera.position.set(Math.sin(a) * Math.cos(b), -Math.cos(a) * Math.cos(b), Math.sin(b)).multiplyScalar(FAR).add(MIDDLE);
    camera.lookAt(MIDDLE);
    camera.fov = (2 * Math.atan((BOX * (0.5 + MARGIN)) / FAR) * 180) / Math.PI;
    camera.near = FAR - 3;
    camera.far = FAR + 3;
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
  }
}

/** Shape key changes, one texel each, read by the vertex shader. */
function table(data: MeshData): DataTexture {
  const wide = 1024, texels = Math.max(1, data.morphs.length / 4), high = Math.ceil(texels / wide);
  const cells = new Float32Array(wide * high * 4);
  cells.set(data.morphs);
  const texture = new DataTexture(cells, wide, high, RGBAFormat, FloatType);
  texture.minFilter = texture.magFilter = NearestFilter;
  texture.needsUpdate = true;
  return texture;
}

const NAMES: Record<string, string> = { POSITION: "position", NORMAL: "normal", TEXCOORD_0: "uv", COLOR_0: "color", JOINTS_0: "joint", WEIGHTS_0: "weight", _MASK: "mask", _COMB: "comb", _FUR: "fur", info: "info" };

function geometry(data: MeshData): InstancedBufferGeometry {
  const made = new InstancedBufferGeometry();
  made.instanceCount = 1;
  for (const [name, { data: numbers, size, normalized }] of Object.entries(data.attributes)) made.setAttribute(NAMES[name] ?? name, new BufferAttribute(numbers, size, normalized));
  made.setIndex(new BufferAttribute(data.full, 1));
  return made;
}
