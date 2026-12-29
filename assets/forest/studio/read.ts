import { BufferAttribute, BufferGeometry, InstancedBufferAttribute, InstancedBufferGeometry } from "three";

/* Reads forest.glb. Only what export.py writes: one buffer, one accessor for each view, no skins, no pictures. */

export type Kind = "bark" | "moss" | "ground" | "lawn" | "foliage" | "foliage inside" | "neighbours" | "crowns" | "canopy" | "canopy inside" | "small" | "leaf";
/** One draw call. low and high: how far up the tree it reaches. */
export interface Piece { name: string; kind: Kind; low: number; high: number; geometry: BufferGeometry }

interface Accessor { bufferView: number; componentType: 5120 | 5121 | 5123 | 5125 | 5126; count: number; type: "SCALAR" | "VEC2" | "VEC3" | "VEC4"; normalized?: boolean }
interface Doc {
  accessors: Accessor[];
  bufferViews: { byteOffset: number; byteLength: number; byteStride?: number }[];
  meshes: { primitives: [{ attributes: Record<string, number>; indices: number }] }[];
  nodes: { name: string; mesh?: number; extras?: { kind: Kind; low: number; high: number }; extensions?: { EXT_mesh_gpu_instancing: { attributes: Record<string, number> } } }[];
}
const ARRAYS = { 5120: Int8Array, 5121: Uint8Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array };
const NAMES: Record<string, string> = { TEXCOORD_0: "uv", TEXCOORD_1: "uv1", COLOR_0: "color" };
/** As the shaders call them: POSITION is position, _LIGHT is light. */
const plain = (name: string) => NAMES[name] ?? name.replace(/^_/, "").toLowerCase();
const WIDTH = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 };

export function readForest(bytes: ArrayBuffer): Piece[] {
  const head = new DataView(bytes), long = head.getUint32(12, true);
  const doc = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 20, long))) as Doc;
  const start = 28 + long;
  /** Short numbers are padded to four bytes, so an attribute can be wider than its type says. The shader ignores the rest. */
  const numbers = (index: number) => {
    const accessor = doc.accessors[index]!, view = doc.bufferViews[accessor.bufferView]!, Kind = ARRAYS[accessor.componentType];
    const wide = view.byteStride ? view.byteStride / Kind.BYTES_PER_ELEMENT : WIDTH[accessor.type];
    return { array: new Kind(bytes, start + view.byteOffset, accessor.count * wide), wide, normalized: accessor.normalized ?? false };
  };
  return doc.nodes.flatMap((node) => {
    if (node.mesh === undefined || !node.extras) return [];
    const { attributes, indices } = doc.meshes[node.mesh]!.primitives[0], places = node.extensions?.EXT_mesh_gpu_instancing.attributes;
    const geometry = places ? new InstancedBufferGeometry() : new BufferGeometry();
    for (const [name, index] of Object.entries(attributes)) { const a = numbers(index); geometry.setAttribute(plain(name), new BufferAttribute(a.array, a.wide, a.normalized)); }
    for (const [name, index] of Object.entries(places ?? {})) { const a = numbers(index); geometry.setAttribute(plain(name), new InstancedBufferAttribute(a.array, a.wide, a.normalized)); }
    geometry.setIndex(new BufferAttribute(numbers(indices).array, 1));
    return [{ name: node.name, ...node.extras, geometry }];
  });
}
