import { type BufferGeometry, ClampToEdgeWrapping, CustomBlending, DataTexture, DoubleSide, FrontSide, GLSL3, HalfFloatType, DataUtils, InstancedBufferGeometry, LinearFilter, LinearMipmapLinearFilter, Matrix4, Mesh, NoColorSpace, OneFactor, PerspectiveCamera, RawShaderMaterial, RepeatWrapping, RGBAFormat, Scene, Texture, Vector2, Vector3, Vector4, BufferAttribute, BufferGeometry as Geometry, ZeroFactor } from "three";
import { type Kind, readForest } from "./read.ts";
import * as glsl from "./shaders.ts";

type Three = [number, number, number];
interface Lamp { at: Three; size: number; watts: number; colour: Three }
interface Hour {
  sky: Three[]; glow: { angles: [number, number]; colour: Three; amount: number; tight: number };
  air: { start: number; reach: number; most: number }; mist: { left: Three; right: Three; top: [number, number] };
  soft: { under: Three; over: Three; amount: number }; dew: number;
  sun: { angles: [number, number]; colour: Three; strength: number }; key: Lamp; fill: Lamp; tipKey: Lamp; tipRim: Lamp;
}
export interface Stop { name: string; pose: string; z: number; around: number; tree: number; tall: number; feet: number; pitch: number; lean: number; seat: Three; turn: number }
export interface Numbers {
  camera: { fov: number; near: number; far: number; narrow: { below: number; shift: number } };
  stops: Stop[]; trunk: { step: number; axis: [number, number][]; radius: number[] };
  light: { most: Three; watts: { key: number } }; bark: { tile: number; relief: number; slope: number }; moss: { length: number; shells: number };
  dusk: Hour[]; morning: Hour[];
}
export type Scheme = "dusk" | "morning";

const rad = Math.PI / 180, UP = new Vector3(0, 0, 1);
const mix = (a: number, b: number, t: number) => a + (b - a) * t;
/** Any two sets of numbers of the same shape. */
export function blend<T>(a: T, b: T, t: number): T {
  if (typeof a === "number") return mix(a, b as number, t) as T;
  if (Array.isArray(a)) return a.map((v, i) => blend(v, (b as unknown[])[i], t)) as T;
  if (a && typeof a === "object") return Object.fromEntries(Object.entries(a).map(([k, v]) => [k, blend(v, (b as Record<string, unknown>)[k], t)])) as T;
  return t < 0.5 ? a : b;
}

/** Where the camera is at a place of the climb, 0 to 6, in a window of any shape. */
export function view(n: Numbers, t: number, aspect: number) {
  const i = Math.min(Math.floor(t), n.stops.length - 2), s = blend(n.stops[i]!, n.stops[i + 1]!, t - i), narrow = aspect < n.camera.narrow.below;
  const right = new Vector3(Math.cos(s.around * rad), Math.sin(s.around * rad), 0), back = new Vector3(-right.y, right.x, 0);
  const k = Math.min(Math.max(s.z / n.trunk.step, 0), n.trunk.axis.length - 1.001), j = Math.floor(k), [x, y] = blend(n.trunk.axis[j]!, n.trunk.axis[j + 1]!, k - j);
  const tree = s.tree + (narrow ? n.camera.narrow.shift : 0), axis = new Vector3(x, y, s.z);
  const middle = new Vector3(x, y, s.z + (s.feet - 0.5) * s.tall).addScaledVector(right, -(tree - 0.5) * s.tall * aspect);
  const ahead = back.clone().multiplyScalar(Math.cos(s.pitch * rad)).addScaledVector(UP, Math.sin(s.pitch * rad));
  const eye = middle.clone().addScaledVector(ahead, -s.tall / 2 / Math.tan(n.camera.fov * rad / 2));
  return { stop: s, right, back, axis, ahead, eye, tree, narrow };
}

async function picture(url: string, repeat: boolean): Promise<Texture> {
  // The numbers in the file are the numbers in the shader: no colour change, no flip.
  const image = await createImageBitmap(await (await fetch(url)).blob(), { premultiplyAlpha: "none", colorSpaceConversion: "none" });
  const t = new Texture(image);
  Object.assign(t, { flipY: false, colorSpace: NoColorSpace, wrapS: repeat ? RepeatWrapping : ClampToEdgeWrapping, wrapT: repeat ? RepeatWrapping : ClampToEdgeWrapping, minFilter: LinearMipmapLinearFilter, magFilter: LinearFilter, anisotropy: 4, needsUpdate: true });
  return t;
}

/** The forest without Tip. Set the place with at(), then draw `scene` with `camera`. */
export async function loadForest(base: string) {
  const [numbers, bytes, bark, barkTint, rosette, moss, lightTree, lightGround] = await Promise.all([
    fetch(`${base}/scene.json`).then((r) => r.json() as Promise<Numbers>), fetch(`${base}/forest.glb`).then((r) => r.arrayBuffer()),
    picture(`${base}/bark.webp`, true), picture(`${base}/bark-tint.webp`, true), picture(`${base}/rosette.webp`, false), picture(`${base}/moss.webp`, true), picture(`${base}/light-tree.webp`, false), picture(`${base}/light-ground.webp`, false),
  ]);
  const hours = [...numbers.dusk, ...numbers.morning], colours = new Uint16Array(64 * hours.length * 4);
  hours.forEach((h, y) => h.sky.forEach((c, x) => colours.set([...c, 1].map(DataUtils.toHalfFloat), (y * 64 + x) * 4)));
  const skies = new DataTexture(colours, 64, hours.length, RGBAFormat, HalfFloatType);
  Object.assign(skies, { minFilter: LinearFilter, magFilter: LinearFilter, needsUpdate: true });
  const shared = {
    view: { value: new Matrix4() }, unview: { value: new Matrix4() }, eye: { value: new Vector3() }, skies: { value: skies }, rows: { value: new Vector2() }, between: { value: 0 }, glowAt: { value: new Vector4() }, glow: { value: new Vector4() }, air: { value: new Vector3() },
    side: { value: new Vector4() }, mistLeft: { value: new Vector3() }, mistRight: { value: new Vector3() }, mistTop: { value: new Vector2() },
    sun: { value: new Vector3() }, sunAt: { value: new Vector3() }, lamp: { value: new Vector3() }, lampAt: { value: new Vector3() }, under: { value: new Vector3() }, over: { value: new Vector3() }, dew: { value: 0 },
    lightMost: { value: new Vector3(...numbers.light.most) }, barkSize: { value: new Vector4(numbers.bark.tile, numbers.bark.tile * 2, numbers.bark.slope, numbers.bark.relief) }, mossLong: { value: numbers.moss.length }, layers: { value: numbers.moss.shells },
    bark: { value: bark }, barkTint: { value: barkTint }, rosette: { value: rosette }, moss: { value: moss },
  };
  const paint = (vertexShader: string, fragmentShader: string, more: Record<string, { value: unknown }> = {}, soft = false) => new RawShaderMaterial({
    glslVersion: GLSL3, vertexShader, fragmentShader, uniforms: { ...shared, ...more },
    side: soft ? DoubleSide : FrontSide,
    // The outline of a leaf goes into the coverage of the pixel, and the alpha of the picture stays 1.
    ...(soft ? { alphaToCoverage: true, blending: CustomBlending, blendSrc: OneFactor, blendDst: ZeroFactor, blendSrcAlpha: ZeroFactor, blendDstAlpha: OneFactor } : {}),
  });
  const tree = { lightMap: { value: lightTree } }, ground = { lightMap: { value: lightGround } };
  const card = paint(glsl.cardVertex, glsl.cardFragment, {}, true), inside = paint(glsl.insideVertex, glsl.insideFragment);
  const materials: Record<Kind, RawShaderMaterial> = {
    bark: paint(glsl.barkVertex, glsl.barkFragment, tree), moss: paint(glsl.mossVertex, glsl.mossFragment, { ...tree, ground: { value: 0 } }, true),
    ground: paint(glsl.groundVertex, glsl.groundFragment, ground), lawn: paint(glsl.mossVertex, glsl.mossFragment, { ...ground, ground: { value: 1 } }, true),
    neighbours: paint(glsl.farVertex, glsl.farFragment), foliage: card, crowns: card, canopy: card, "foliage inside": inside, "canopy inside": inside,
    small: paint(glsl.smallVertex, glsl.smallFragment), leaf: paint(glsl.leafVertex, glsl.leafFragment),
  };
  materials.leaf.side = DoubleSide;
  const scene = new Scene(), camera = new PerspectiveCamera(numbers.camera.fov, 1, numbers.camera.near, numbers.camera.far);
  camera.up.copy(UP);
  // Near things first, so that they hide what is behind them before it is painted.
  const order: Kind[] = ["bark", "small", "leaf", "foliage inside", "foliage", "moss", "ground", "lawn", "neighbours", "crowns", "canopy inside", "canopy"];
  const pieces = readForest(bytes).map((piece) => {
    let geometry: BufferGeometry = piece.geometry;
    if (piece.kind === "moss" || piece.kind === "lawn") { const g = new InstancedBufferGeometry(); g.index = geometry.index; g.attributes = geometry.attributes; g.instanceCount = numbers.moss.shells; geometry = g; }
    if (piece.kind === "leaf") (geometry as InstancedBufferGeometry).instanceCount = geometry.getAttribute("translation").count;
    const mesh = new Mesh(geometry, materials[piece.kind]);
    mesh.name = piece.name; mesh.renderOrder = order.indexOf(piece.kind); mesh.frustumCulled = false; mesh.matrixAutoUpdate = false;
    scene.add(mesh);
    return { ...piece, mesh };
  });
  const back = new Geometry(); back.setAttribute("position", new BufferAttribute(new Float32Array([-1, -1, 0, 3, -1, 0, -1, 3, 0]), 3));
  const sky = new Mesh(back, paint(glsl.skyVertex, glsl.skyFragment)); sky.frustumCulled = false; sky.renderOrder = 99; scene.add(sky);

  const at = (t: number, aspect: number, scheme: Scheme) => {
    const v = view(numbers, t, aspect), i = Math.min(Math.floor(t), 5), h = blend(numbers[scheme][i]!, numbers[scheme][i + 1]!, t - i), u = shared, { fov } = numbers.camera;
    camera.aspect = aspect; camera.position.copy(v.eye); camera.lookAt(v.eye.clone().add(v.ahead)); camera.updateProjectionMatrix(); camera.updateMatrixWorld();
    u.view.value.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse); u.unview.value.copy(u.view.value).invert(); u.eye.value.copy(v.eye);
    const first = scheme === "dusk" ? 0 : 7; u.rows.value.set((first + i + 0.5) / 14, (first + i + 1.5) / 14); u.between.value = t - i;
    const toward = (across: number, up: number) => v.right.clone().multiplyScalar(Math.sin(across * rad) * Math.cos(up * rad)).addScaledVector(v.back, Math.cos(across * rad) * Math.cos(up * rad)).addScaledVector(UP, Math.sin(up * rad));
    // The glow keeps to the tree in every window.
    const across = h.glow.angles[0] + (v.narrow ? 3 : 0) + Math.atan((v.tree - 0.5) * aspect * 2 * Math.tan(fov * rad / 2)) / rad - 12.3, g = toward(across, h.glow.angles[1]).multiply(new Vector3(1, 1, 2.1)).normalize();
    u.glowAt.value.set(g.x, g.y, g.z, h.glow.tight); u.glow.value.set(...h.glow.colour, h.glow.amount); u.air.value.set(h.air.start, h.air.reach, h.air.most);
    const side = v.right.clone().addScaledVector(UP, -v.stop.lean), seat = new Vector3(...v.stop.seat);
    u.side.value.set(side.x, side.y, side.z, side.dot(v.axis)); u.mistLeft.value.set(...h.mist.left); u.mistRight.value.set(...h.mist.right); u.mistTop.value.set(seat.z + h.mist.top[0], seat.z + h.mist.top[1]);
    u.sun.value.set(...h.sun.colour).multiplyScalar(h.sun.strength / Math.PI); u.sunAt.value.copy(toward(...h.sun.angles));
    u.lamp.value.set(...h.key.colour).multiplyScalar(h.key.watts / numbers.light.watts.key); u.lampAt.value.copy(seat).addScaledVector(v.right, h.key.at[0]).addScaledVector(v.back, h.key.at[1]).addScaledVector(UP, h.key.at[2]);
    u.under.value.set(...h.soft.under).multiplyScalar(h.soft.amount); u.over.value.set(...h.soft.over).multiplyScalar(h.soft.amount); u.dew.value = h.dew;
    // Only the stretch of the tree that is in sight
    for (const p of pieces) p.mesh.visible = p.kind === "ground" || p.kind === "lawn" ? t < 1.9 : p.kind === "neighbours" ? t < 4.9 : p.kind === "crowns" || p.kind.startsWith("canopy") ? t > 0.4 : p.low < v.stop.z + 6.6 && p.high > v.stop.z - 4.6;
    return v;
  };
  return { numbers, scene, camera, pieces, at };
}
