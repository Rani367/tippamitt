import { KEYS, type Affine, type Joint } from "./skeleton.ts";
import type { Prop } from "./pose.ts";

/** Something in tip.glb is not what this code expects. It only happens when the two are out of step. */
export class ModelError extends Error {
  override name = "ModelError";
}

interface View { byteOffset: number; byteLength: number }
interface Accessor {
  bufferView?: number; componentType: number; count: number; type: string; normalized?: boolean;
  sparse?: { count: number; indices: { bufferView: number }; values: { bufferView: number } };
}
interface Primitive { attributes: Record<string, number>; indices: number; targets?: { POSITION: number }[] }
interface Gltf {
  bufferViews: View[]; accessors: Accessor[];
  images: { name: string; bufferView: number; mimeType: string }[];
  meshes: { name: string; primitives: Primitive[]; extras?: { targetNames: string[] } }[];
  nodes: { name: string; translation?: number[]; rotation?: number[]; scale?: number[]; children?: number[] }[];
  skins: { joints: number[] }[];
}

type Numbers = Float32Array | Uint8Array | Uint16Array | Int16Array;
export interface Attribute { data: Numbers; size: number; normalized: boolean }
export interface MeshData {
  attributes: Record<string, Attribute>;
  /** Triangles at full detail, and with the lighter head for small sizes. */
  full: Uint16Array;
  light: Uint16Array;
  /** Shape keys: `keys.length` changes of position for every vertex that any key moves. */
  morphs: Float32Array;
}
export interface Model {
  joints: Joint[];
  fur: MeshData;
  solid: MeshData;
  props: Record<Prop, MeshData>;
  pictures: Record<"strands" | "knit" | "iris", Blob>;
}

const SIZE: Record<string, number> = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
const PROPS: readonly Prop[] = ["acorn", "card", "microphone", "screen", "key"];

/** Which of the round shapes that shade a vertex belongs to, so that it does not shade itself. */
function owner(joint: string): number {
  if (/^(head|jaw|tuft|ear|lid|eye)/.test(joint)) return 0;
  if (/^(pelvis|chest|leg|foot|armU)/.test(joint)) return 1;
  if (/^(hand|fingers|thumb|cuff)/.test(joint)) return joint.endsWith("L") ? 2 : 3;
  return -1;
}

function matrix(t: readonly number[] = [0, 0, 0], q: readonly number[] = [0, 0, 0, 1], s: readonly number[] = [1, 1, 1]): Affine {
  const [x, y, z, w] = q as [number, number, number, number];
  const [a, b, c] = s as [number, number, number];
  return [
    (1 - 2 * (y * y + z * z)) * a, 2 * (x * y - z * w) * b, 2 * (x * z + y * w) * c, t[0]!,
    2 * (x * y + z * w) * a, (1 - 2 * (x * x + z * z)) * b, 2 * (y * z - x * w) * c, t[1]!,
    2 * (x * z - y * w) * a, 2 * (y * z + x * w) * b, (1 - 2 * (x * x + y * y)) * c, t[2]!,
  ];
}

function under(a: Affine, b: Affine): Affine {
  return Array.from({ length: 12 }, (_, i) => {
    const r = i - (i % 4), c = i % 4;
    return a[r]! * b[c]! + a[r + 1]! * b[4 + c]! + a[r + 2]! * b[8 + c]! + (c === 3 ? a[r + 3]! : 0);
  });
}

/**
 * Reads tip.glb. The file is ours, so this handles exactly what assets/tip/source writes. Pictures stay
 * blobs: the app's content policy has no fetch from blob addresses, which rules out the stock loader.
 */
export function readModel(file: ArrayBuffer): Model {
  const head = new DataView(file);
  if (file.byteLength < 20 || head.getUint32(0, true) !== 0x46546c67) throw new ModelError("tip.glb is not a glTF file");
  const jsonLength = head.getUint32(12, true);
  const gltf = JSON.parse(new TextDecoder().decode(new Uint8Array(file, 20, jsonLength))) as Gltf;
  const start = 28 + jsonLength;

  const slice = (view: number): ArrayBuffer => {
    const { byteOffset, byteLength } = gltf.bufferViews[view]!;
    return file.slice(start + byteOffset, start + byteOffset + byteLength);
  };
  const numbers = (index: number): Numbers => {
    const accessor = gltf.accessors[index]!;
    const bytes = slice(accessor.bufferView!);
    switch (accessor.componentType) {
      case 5126: return new Float32Array(bytes);
      case 5121: return new Uint8Array(bytes);
      case 5123: return new Uint16Array(bytes);
      case 5122: return new Int16Array(bytes);
      default: throw new ModelError(`tip.glb holds an unknown number type ${accessor.componentType}`);
    }
  };

  const joints: Joint[] = [];
  const order = gltf.skins[0]!.joints;
  const walk = (index: number, parent: Affine | null): void => {
    const node = gltf.nodes[index]!;
    const own = matrix(node.translation, node.rotation, node.scale);
    const bind = parent ? under(parent, own) : own;
    joints[order.indexOf(index)] = { name: node.name, bind };
    for (const child of node.children ?? []) walk(child, bind);
  };
  walk(order[0]!, null);

  const mesh = (name: string): MeshData => {
    const found = gltf.meshes.find((m) => m.name === name);
    if (!found) throw new ModelError(`tip.glb has no mesh "${name}"`);
    const [primitive] = found.primitives as [Primitive];
    const attributes: Record<string, Attribute> = {};
    for (const [key, index] of Object.entries(primitive.attributes)) {
      const accessor = gltf.accessors[index]!;
      attributes[key] = { data: numbers(index), size: SIZE[accessor.type]!, normalized: accessor.normalized ?? false };
    }
    const triangles = (m: string): Uint16Array | null => {
      const index = gltf.meshes.find((other) => other.name === m)?.primitives[0]?.indices;
      return index === undefined ? null : numbers(index) as Uint16Array;
    };
    const full = triangles(name)!;

    // One row of changes per moving vertex, one column per key.
    const names = found.extras?.targetNames ?? [];
    const rows = new Map<number, number>();
    const moves = (primitive.targets ?? []).map(({ POSITION }, i) => {
      const column = KEYS.indexOf(names[i] as (typeof KEYS)[number]);
      if (column < 0) throw new ModelError(`tip.glb has a shape key "${names[i]}" that Tip does not know`);
      const sparse = gltf.accessors[POSITION]!.sparse!;
      const who = new Uint16Array(slice(sparse.indices.bufferView));
      for (const vertex of who) if (!rows.has(vertex)) rows.set(vertex, rows.size);
      return { column, who, by: new Float32Array(slice(sparse.values.bufferView)) };
    });
    const morphs = new Float32Array(rows.size * KEYS.length * 4);
    for (const { column, who, by } of moves) {
      who.forEach((vertex, i) => morphs.set(by.subarray(i * 3, i * 3 + 3), (rows.get(vertex)! * KEYS.length + column) * 4));
    }

    // Row in that table, which side of the face, and which round shape the vertex belongs to.
    const position = attributes.POSITION!.data, count = position.length / 3;
    const info = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) {
      let joint: Joint | undefined;
      if (attributes.JOINTS_0) {
        const weights = attributes.WEIGHTS_0!.data.subarray(i * 4, i * 4 + 4);
        joint = joints[attributes.JOINTS_0.data[i * 4 + weights.indexOf(Math.max(...weights))]!];
      }
      const inEye = joint !== undefined && /^(lid|eye)/.test(joint.name);
      const left = inEye ? joint!.name.endsWith("L") : position[i * 3]! > 0;
      info.set([rows.get(i) ?? -1, left ? 1 : 0, joint ? owner(joint.name) : -1], i * 3);
    }
    if (!attributes.JOINTS_0) {
      // Something to hold: all of it hangs on one matrix.
      attributes.JOINTS_0 = { data: new Uint8Array(count * 4), size: 4, normalized: false };
      attributes.WEIGHTS_0 = { data: new Uint8Array(count * 4).map((_, i) => (i % 4 ? 0 : 255)), size: 4, normalized: true };
      attributes._FUR = { data: new Float32Array(count * 2), size: 2, normalized: false };
    }
    attributes.info = { data: info, size: 3, normalized: false };
    return { attributes, full, light: triangles(`${name}.light`) ?? full, morphs };
  };

  const picture = (name: string): Blob => {
    const image = gltf.images.find((i) => i.name === name);
    if (!image) throw new ModelError(`tip.glb has no picture "${name}"`);
    return new Blob([slice(image.bufferView)], { type: image.mimeType });
  };
  return {
    joints, fur: mesh("fur"), solid: mesh("solid"),
    props: Object.fromEntries(PROPS.map((prop) => [prop, mesh(`prop.${prop}`)])) as Record<Prop, MeshData>,
    pictures: { strands: picture("strands"), knit: picture("knit"), iris: picture("iris") },
  };
}
