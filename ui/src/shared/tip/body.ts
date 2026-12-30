import {
  BufferAttribute, type BufferGeometry, CustomBlending, DataTexture, DoubleSide, FloatType, GLSL3, InstancedBufferGeometry, type IUniform, LinearFilter, LinearMipmapLinearFilter, Mesh, NearestFilter,
  NoBlending, OneFactor, OneMinusSrcAlphaFactor, RawShaderMaterial, RepeatWrapping, RGBAFormat, SRGBColorSpace, Texture,
} from "three";
import type { MeshData, Model } from "./model.ts";
import type { Prop } from "./pose.ts";
import { furFragment, furVertex, type Lamps, solidFragment, solidVertex } from "./shader.ts";
import { KEYS, type Skeleton } from "./skeleton.ts";

/** What one Tip wants drawn. */
export interface Shot {
  skeleton: Skeleton;
  prop: Prop | null;
  /** Side of Tip's box in CSS pixels, and device pixels for each of them. */
  size: number;
  density: number;
}
export type Uniforms = Record<string, IUniform>;

/** Tip on the graphics card. Every scene that shows him draws from the same buffers. */
export interface Shapes {
  joints: Model["joints"];
  solid: InstancedBufferGeometry;
  fur: InstancedBufferGeometry;
  /** Triangles of the fur with the lighter head for small sizes, and all of them. */
  light: BufferAttribute; full: BufferAttribute;
  props: Record<Prop, InstancedBufferGeometry>;
  morphs: Map<BufferGeometry, DataTexture>;
  strands: Texture; knit: Texture; iris: Texture;
}

/** Fur layers for a size in CSS pixels. Small Tips have fewer and coarser strands, so that each can be seen. */
function furFor(size: number): { layers: number; coarse: number; lengthen: number; light: boolean } {
  const t = Math.min(1, Math.max(0, (size - 48) / 190));
  return { layers: Math.round(4 + 8 * t), coarse: 0.34 + 0.56 * t, lengthen: 1.35 - 0.3 * t, light: size <= 80 };
}

export async function loadShapes(model: Model): Promise<Shapes> {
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
  const [a, b, c] = await Promise.all([read(strands), read(knit), read(iris, true)]);
  const morphs = new Map<BufferGeometry, DataTexture>();
  const shape = (data: MeshData): InstancedBufferGeometry => {
    const made = geometry(data);
    morphs.set(made, table(data));
    return made;
  };
  const fur = shape(model.fur);
  return {
    joints: model.joints, solid: shape(model.solid), fur, light: new BufferAttribute(model.fur.light, 1), full: fur.index!,
    props: Object.fromEntries(Object.entries(model.props).map(([name, data]) => [name, shape(data)])) as Record<Prop, InstancedBufferGeometry>,
    morphs, strands: a, knit: b, iris: c,
  };
}

/** Tip in one scene, under the lamps of that scene. */
export class Body {
  readonly meshes: Mesh<BufferGeometry, RawShaderMaterial>[] = [];
  readonly #shapes: Shapes;
  readonly #set: Uniforms;
  readonly #held: Uniforms;
  readonly #props: Record<Prop, Mesh<BufferGeometry, RawShaderMaterial>>;

  /** `uniforms` has at least `view` and `eye`, in Tip's own space, and whatever the lamps ask for. */
  constructor(shapes: Shapes, lamps: Lamps, uniforms: Uniforms, order = 0) {
    this.#shapes = shapes;
    const count = shapes.joints.length;
    this.#set = {
      ...uniforms, bones: { value: new Float32Array(count * 12) }, keys: { value: new Float32Array(KEYS.length * 2) }, shaders: { value: new Float32Array(16) }, relief: { value: 1 },
      strands: { value: shapes.strands }, knit: { value: shapes.knit }, iris: { value: shapes.iris }, layers: { value: 0 }, grow: { value: 1 }, lengthen: { value: 1 }, coarse: { value: 1 },
    };
    // A prop hangs on one matrix of its own, the first of its bones.
    this.#held = { ...this.#set, bones: { value: new Float32Array(count * 12) }, shaders: { value: new Float32Array(16) } };
    const vertexShader = solidVertex(count, lamps), fragmentShader = solidFragment(lamps);
    const solid = (shape: BufferGeometry, set: Uniforms): Mesh<BufferGeometry, RawShaderMaterial> => this.#add(shape, order, new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader, fragmentShader, blending: NoBlending, side: DoubleSide, uniforms: { ...set, morphs: { value: shapes.morphs.get(shape) } },
    }));
    solid(shapes.solid, this.#set);
    this.#props = Object.fromEntries(Object.entries(shapes.props).map(([name, shape]) => [name, solid(shape, this.#held)])) as Record<Prop, Mesh<BufferGeometry, RawShaderMaterial>>;
    this.#add(shapes.fur, order + 1, new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader: furVertex(count, lamps), fragmentShader: furFragment(lamps), transparent: true, blending: CustomBlending, blendSrc: OneFactor, blendDst: OneMinusSrcAlphaFactor,
      uniforms: { ...this.#set, morphs: { value: shapes.morphs.get(shapes.fur) } },
    }));
  }

  /** Takes on a pose. Call it right before drawing: the buffers are shared between scenes. `most` is the most layers of fur. */
  pose({ skeleton, prop, size }: Pick<Shot, "skeleton" | "prop" | "size">, most = Infinity): void {
    const { layers: wanted, coarse, lengthen, light } = furFor(size), layers = Math.min(wanted, most), set = this.#set, { fur, full, light: few } = this.#shapes;
    set.bones!.value = skeleton.bones;
    set.keys!.value = skeleton.keys;
    set.shaders!.value = skeleton.shaders;
    set.layers!.value = layers;
    set.coarse!.value = coarse;
    set.lengthen!.value = lengthen;
    set.grow!.value = skeleton.size;
    set.relief!.value = size < 90 ? 0.6 : 1;
    fur.setIndex(light ? few : full);
    fur.instanceCount = layers + 1;
    const holds = skeleton.held > 0.02 ? prop : null;
    for (const [name, held] of Object.entries(this.#props)) held.visible = name === holds;
    if (holds) {
      (this.#held.bones!.value as Float32Array).set(skeleton.prop);
      (this.#held.shaders!.value as Float32Array).set(skeleton.shaders);
    }
  }

  /** Frees the programs. The shapes stay: they belong to the page. */
  dispose(): void {
    for (const { material } of this.meshes) material.dispose();
  }

  #add(shape: BufferGeometry, order: number, material: RawShaderMaterial): Mesh<BufferGeometry, RawShaderMaterial> {
    const mesh = new Mesh(shape, material);
    mesh.frustumCulled = false;
    mesh.matrixAutoUpdate = false;
    mesh.renderOrder = order;
    mesh.onBeforeRender = () => { material.uniformsNeedUpdate = true; };
    this.meshes.push(mesh);
    return mesh;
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

/** The numbers of the model as three.js takes them. */
export function geometry(data: MeshData): InstancedBufferGeometry {
  const made = new InstancedBufferGeometry();
  made.instanceCount = 1;
  for (const [name, { data: numbers, size, normalized }] of Object.entries(data.attributes)) made.setAttribute(NAMES[name] ?? name, new BufferAttribute(numbers, size, normalized));
  made.setIndex(new BufferAttribute(data.full, 1));
  return made;
}
