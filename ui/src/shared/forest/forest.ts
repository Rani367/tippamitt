import {
  BufferAttribute, BufferGeometry, ClampToEdgeWrapping, CustomBlending, DataTexture, DataUtils, DoubleSide, FrontSide, GLSL3, HalfFloatType, InstancedBufferGeometry, LinearFilter, LinearMipmapLinearFilter,
  Matrix4, Mesh, NoColorSpace, OneFactor, PerspectiveCamera, RawShaderMaterial, RepeatWrapping, RGBAFormat, Scene, Texture, Vector2, Vector3, Vector4, ZeroFactor,
} from "three";
import { type Bark, barkOf } from "./bark.ts";
import { Body, type Shot, type Uniforms } from "../tip/body.ts";
import type { Stage } from "../tip/stage.ts";
import { add, dot, RAD, sub, type V3 } from "../space.ts";
import type { Beam, Light } from "../tip/light.ts";
import { between, blend, type Hour, type Lamp, lampAt, NUMBERS, type Scheme, toward, view, type View } from "./numbers.ts";
import { type Kind, type Piece, readForest } from "./read.ts";
import * as glsl from "./shaders.ts";
import barkUrl from "../../../../assets/forest/export/bark.webp?url";
import tintUrl from "../../../../assets/forest/export/bark-tint.webp?url";
import shapesUrl from "../../../../assets/forest/export/forest.glb?url";
import groundUrl from "../../../../assets/forest/export/light-ground.webp?url";
import treeUrl from "../../../../assets/forest/export/light-tree.webp?url";
import mossUrl from "../../../../assets/forest/export/moss.webp?url";
import rosetteUrl from "../../../../assets/forest/export/rosette.webp?url";

/** What one picture shows. */
export interface Look {
  /** Place of the climb, 0 to 6. */
  t: number;
  /** The eye, moved to the right and up, in units. */
  sway: readonly [number, number];
  /** How far the trunk moves to the right, as a share of the width. */
  aside: number;
  scheme: Scheme;
  /** Size of the picture in CSS pixels, and pixels of the forest for each of them. It is soft, and needs fewer than the screen has. */
  width: number; height: number; density: number;
  /** Seconds, for the leaves, and how much they stir, 0 to 1. */
  time: number; stir: number;
  /** Acorns in the store. */
  acorns: number;
}
/** Tip in the world: his shape, and three rows of four numbers from his space to the world's. */
export interface Placed { shot: Shot; place: readonly number[] }
/** The part of the window with Tip in it, in whole pixels of the screen, and how many of them make a CSS pixel. */
export interface Cut { left: number; top: number; side: number; density: number }

/** Round shapes that stand for Tip where he takes light away: joint, how far along it, radius. Head, body and mitts come from the skeleton. */
const SHADOWS = [["foot.L", 0.15], ["foot.R", 0.15], ["tail.2", 0.16], ["tail.4", 0.21], ["tail.6", 0.22]] as const;
const SPHERES = 4 + SHADOWS.length;
const ACORNS = 10, STORE = "small 2";
/** Nothing comes closer to the camera, and starting here makes the most of a small depth buffer. */
const NEAR = 3;
/** Layers of Tip's fur. In a whole forest he is a small part of the picture, and nobody counts them. */
const FUR = 7;
/** Layers of the lawn. It is seen at a flat angle, where three look like five. */
const LAWN = 3;
/** Near things first, so that they hide what is behind them before it is painted. */
const ORDER: readonly Kind[] = ["bark", "small", "leaf", "foliage inside", "foliage", "moss", "ground", "lawn", "neighbours", "crowns", "canopy inside", "canopy"];

/** Never between the camera and Tip. */
const BEHIND: ReadonlySet<Kind> = new Set(["neighbours", "crowns", "canopy", "canopy inside"]);

async function picture(url: string, repeat: boolean): Promise<Texture> {
  const file = await fetch(url);
  if (!file.ok) throw new Error(`${url}: ${file.status}`);
  // The numbers in the file are the numbers in the shader: no colour change, no flip.
  const texture = new Texture(await createImageBitmap(await file.blob(), { premultiplyAlpha: "none", colorSpaceConversion: "none" }));
  texture.flipY = false;
  texture.colorSpace = NoColorSpace;
  texture.wrapS = texture.wrapT = repeat ? RepeatWrapping : ClampToEdgeWrapping;
  texture.minFilter = LinearMipmapLinearFilter;
  texture.magFilter = LinearFilter;
  texture.anisotropy = 4;
  texture.needsUpdate = true;
  return texture;
}

/** Puts the triangles of the store in order, one acorn after the other, so that it can be drawn half full. */
function oneByOne(geometry: BufferGeometry): void {
  const index = geometry.index!, each = geometry.getAttribute("position").count / ACORNS, corners = [...index.array];
  const triangles = Array.from({ length: corners.length / 3 }, (_, i) => corners.slice(i * 3, i * 3 + 3));
  triangles.sort((a, b) => Math.floor(a[0]! / each) - Math.floor(b[0]! / each));
  index.array.set(triangles.flat());
}

/** The hours without their skies. Those are mixed on the graphics card, and here they would be thousands of numbers for every picture. */
type Air = Omit<Hour, "sky">;
const plain = ({ sky: _, ...air }: Hour): Air => air;
const AIRS = { dusk: NUMBERS.dusk.map(plain), morning: NUMBERS.morning.map(plain) };

/** The middle of Tip, in his own space. */
const MIDDLE = new Vector3(0, 0, 1);

/** The forest on the graphics card, and Tip in it. It draws what it is told to and keeps no time of its own. */
export class Forest {
  readonly stage: Stage;
  /** Where somebody can hold on to the trunk. */
  readonly bark: Bark;
  readonly #scene = new Scene();
  readonly #tips = new Scene();
  readonly #camera = new PerspectiveCamera(NUMBERS.camera.fov, 1, NEAR, NUMBERS.camera.far);
  readonly #pieces: (Piece & { mesh: Mesh<BufferGeometry, RawShaderMaterial> })[];
  readonly #textures: Texture[];
  readonly #body: Body;
  readonly #set;
  readonly #joints: { slot: number; at: V3; radius: number }[];
  #close: (() => void) | null = null;
  readonly #inverse = new Matrix4();
  readonly #place = new Matrix4();
  readonly #point = new Vector3();
  readonly #sky: Mesh;
  #view: View | null = null;

  static async open(stage: Stage): Promise<Forest> {
    const [bytes, bark, tint, rosette, moss, tree, ground] = await Promise.all([
      fetch(shapesUrl).then((r) => { if (!r.ok) throw new Error(`forest.glb: ${r.status}`); return r.arrayBuffer(); }),
      picture(barkUrl, true), picture(tintUrl, true), picture(rosetteUrl, false), picture(mossUrl, true), picture(treeUrl, false), picture(groundUrl, false),
    ]);
    const made = new Forest(stage, readForest(bytes), { bark, tint, rosette, moss, tree, ground });
    await Promise.all([stage.compile(made.#scene, made.#camera), stage.compile(made.#tips, made.#camera)]);
    // The graphics card has its own copy now. After a lost context the forest is loaded again.
    for (const texture of [bark, tint, rosette, moss, tree, ground]) {
      stage.renderer.initTexture(texture);
      (texture.image as ImageBitmap).close();
    }
    return made;
  }

  private constructor(stage: Stage, pieces: Piece[], t: Record<"bark" | "tint" | "rosette" | "moss" | "tree" | "ground", Texture>) {
    this.stage = stage;
    this.bark = barkOf(pieces);
    const { light, bark, moss } = NUMBERS;
    const hours = [...NUMBERS.dusk, ...NUMBERS.morning], colours = new Uint16Array(64 * hours.length * 4);
    hours.forEach((h, y) => h.sky.forEach((c, x) => colours.set([...c, 1].map((n) => DataUtils.toHalfFloat(n)), (y * 64 + x) * 4)));
    const skies = new DataTexture(colours, 64, hours.length, RGBAFormat, HalfFloatType);
    skies.minFilter = skies.magFilter = LinearFilter;
    skies.needsUpdate = true;
    this.#textures = [...Object.values(t), skies];
    const v3 = (): { value: Vector3 } => ({ value: new Vector3() });
    this.#set = {
      view: { value: new Matrix4() }, unview: { value: new Matrix4() }, eye: v3(), skies: { value: skies }, rows: { value: new Vector2() }, between: { value: 0 }, glowAt: { value: new Vector4() }, glow: { value: new Vector4() }, air: v3(),
      side: { value: new Vector4() }, mistLeft: v3(), mistRight: v3(), mistTop: { value: new Vector2() },
      sun: v3(), sunAt: v3(), lamp: v3(), lampAt: v3(), under: v3(), over: v3(), dew: { value: 0 },
      lightMost: { value: new Vector3(...light.most) }, barkSize: { value: new Vector4(bark.tile, bark.tile * 2, bark.slope, bark.relief) }, mossLong: { value: moss.length }, layers: { value: moss.shells },
      bark: { value: t.bark }, barkTint: { value: t.tint }, rosette: { value: t.rosette }, moss: { value: t.moss },
      tip: { value: Array.from({ length: SPHERES }, () => new Vector4()) }, tipNear: { value: new Vector4() }, stir: { value: new Vector2() }, reach: { value: new Vector2() },
    };
    const paint = (vertexShader: string, fragmentShader: string, more: Uniforms = {}, soft = false): RawShaderMaterial => new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader, fragmentShader, defines: { SPHERES }, uniforms: { ...this.#set, ...more }, side: soft ? DoubleSide : FrontSide,
      // The outline of a leaf goes into the coverage of the pixel, and the alpha of the picture stays 1.
      ...(soft ? { alphaToCoverage: true, blending: CustomBlending, blendSrc: OneFactor, blendDst: ZeroFactor, blendSrcAlpha: ZeroFactor, blendDstAlpha: OneFactor } : {}),
    });
    const tree = { lightMap: { value: t.tree } }, ground = { lightMap: { value: t.ground } };
    const card = paint(glsl.cardVertex, glsl.cardFragment, {}, true), inside = paint(glsl.insideVertex, glsl.insideFragment);
    const materials: Record<Kind, RawShaderMaterial> = {
      bark: paint(glsl.barkVertex, glsl.barkFragment, tree), moss: paint(glsl.mossVertex, glsl.mossFragment, { ...tree, ground: { value: 0 } }, true),
      ground: paint(glsl.groundVertex, glsl.groundFragment, ground), lawn: paint(glsl.mossVertex, glsl.mossFragment, { ...ground, ground: { value: 1 }, layers: { value: LAWN } }, true),
      neighbours: paint(glsl.farVertex, glsl.farFragment), foliage: card, crowns: card, canopy: card, "foliage inside": inside, "canopy inside": inside,
      small: paint(glsl.smallVertex, glsl.smallFragment), leaf: paint(glsl.leafVertex, glsl.leafFragment),
    };
    materials.leaf.side = DoubleSide;
    this.#pieces = pieces.map((piece) => {
      let { geometry } = piece;
      if (piece.kind === "moss" || piece.kind === "lawn") {
        const layered = new InstancedBufferGeometry();
        layered.index = geometry.index;
        layered.attributes = geometry.attributes;
        layered.instanceCount = piece.kind === "lawn" ? LAWN : moss.shells;
        geometry = layered;
      }
      if (piece.name === STORE) oneByOne(geometry);
      if (piece.kind === "leaf") (geometry as InstancedBufferGeometry).instanceCount = geometry.getAttribute("translation").count;
      const mesh = new Mesh(geometry, materials[piece.kind]);
      mesh.name = piece.name;
      mesh.renderOrder = ORDER.indexOf(piece.kind);
      mesh.frustumCulled = mesh.matrixAutoUpdate = false;
      this.#scene.add(mesh);
      return { ...piece, geometry, mesh };
    });
    const whole = new BufferGeometry();
    whole.setAttribute("position", new BufferAttribute(new Float32Array([-1, -1, 0, 3, -1, 0, -1, 3, 0]), 3));
    const sky = this.#sky = new Mesh(whole, paint(glsl.skyVertex, glsl.skyFragment));
    sky.frustumCulled = sky.matrixAutoUpdate = false;
    sky.renderOrder = 99;
    this.#scene.add(sky);

    this.#body = new Body(stage.shapes, glsl.TIP, {
      ...this.#set, view: { value: new Matrix4() }, eye: v3(), 
      KEY_AT: v3(), keyLight: v3(), rimAt: v3(), rimLight: v3(), lampNear: v3(), lampLight: v3(), fillAt: v3(), fillLight: v3(), sunNear: v3(), upward: v3(),
    });
    this.#tips.add(...this.#body.meshes);
    this.#joints = SHADOWS.map(([name, radius]) => {
      const slot = stage.joints.findIndex((j) => j.name === name), bind = stage.joints[slot]!.bind;
      return { slot, at: [bind[3]!, bind[7]!, bind[11]!], radius };
    });
  }

  /** The canvas that shows the forest. It belongs to the page's one drawing context. */
  get canvas(): HTMLCanvasElement {
    return this.stage.renderer.domElement;
  }

  /** Puts the picture into the page, behind everything else there. `redraw` is asked for when another Tip has drawn over it. */
  show(into: HTMLElement, redraw: () => void): void {
    this.#close ??= this.stage.let({ redraw });
    into.prepend(this.canvas);
  }

  /** Paints the forest, with the shadow of Tip when he is there. He himself is painted by `drawTip`, before this. */
  draw(look: Look, tip: Placed | null): void {
    const { renderer } = this.stage, w = Math.round(look.width * look.density), h = Math.round(look.height * look.density);
    this.#fit(w, h);
    this.#aim(look);
    this.#shade(tip);
    // Leaves leave the alpha of the picture alone, so it starts at 1.
    this.stage.paint(w, h, 1, () => renderer.render(this.#scene, this.#camera));
  }

  /**
   * Paints Tip alone into a canvas that lies over the page, as sharp as the screen. Whatever stands in front of him in
   * the forest hides him, unless he is `free`, in front of the page.
   */
  drawTip(look: Look, tip: Placed, into: CanvasRenderingContext2D, { left, top, side, density }: Cut, free: boolean): void {
    const { renderer } = this.stage, w = look.width * density, h = look.height * density;
    this.#fit(Math.round(look.width * look.density), Math.round(look.height * look.density));
    this.#aim(look);
    this.#stand(tip);
    // The whole picture, moved so that his part of it lies in the corner of the canvas.
    this.stage.paint(side, side, 0, () => {
      if (!free) this.#hide();
      renderer.render(this.#tips, this.#camera);
    }, [-left, top + side - h, w, h]);
    into.clearRect(0, 0, side, side);
    into.drawImage(renderer.domElement, 0, renderer.domElement.height - side, side, side, 0, 0, side, side);
  }

  /** The largest side of a square that `drawTip` can paint. */
  most(look: Look): number {
    return Math.floor(Math.min(look.width, look.height) * look.density);
  }

  dispose(): void {
    this.#close?.();
    this.#body.dispose();
    for (const { geometry, mesh } of this.#pieces) { geometry.dispose(); mesh.material.dispose(); }
    for (const texture of this.#textures) texture.dispose();
  }

  #fit(w: number, h: number): void {
    const { renderer } = this.stage;
    if (renderer.domElement.width !== w || renderer.domElement.height !== h) renderer.setSize(w, h, false);
  }

  /** Only how near everything is, and nothing to see. */
  #hide(): void {
    const show = (on: boolean): void => {
      this.#sky.visible = on;
      for (const { kind, mesh } of this.#pieces) {
        mesh.material.colorWrite = on;
        if (!on && BEHIND.has(kind)) mesh.visible = false;
      }
    };
    show(false);
    this.stage.renderer.render(this.#scene, this.#camera);
    show(true);
  }

  /** Camera, air and light for a place and an hour. */
  #aim(look: Look): void {
    const aspect = look.width / look.height, v = view(look.t, aspect, look.sway, look.aside), { camera, light } = NUMBERS, u = this.#set, cam = this.#camera;
    this.#view = v;
    const [i, f] = between(look.t), hours = AIRS[look.scheme], h = blend(hours[i]!, hours[i + 1]!, f);
    cam.aspect = aspect;
    cam.up.set(0, 0, 1);
    cam.position.set(...v.eye);
    cam.lookAt(v.eye[0] + v.ahead[0], v.eye[1] + v.ahead[1], v.eye[2] + v.ahead[2]);
    cam.updateProjectionMatrix();
    cam.updateMatrixWorld();
    u.view.value.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse);
    u.unview.value.copy(u.view.value).invert();
    u.eye.value.set(...v.eye);
    const first = look.scheme === "dusk" ? 0 : NUMBERS.dusk.length, rows = NUMBERS.dusk.length * 2;
    u.rows.value.set((first + i + 0.5) / rows, (first + i + 1.5) / rows);
    u.between.value = f;
    // The glow keeps to the tree in every window.
    const across = h.glow.angles[0] + (v.narrow ? 3 : 0) + Math.atan((v.tree - 0.5) * aspect * 2 * Math.tan(camera.fov * RAD / 2)) / RAD - 12.3;
    const glow = this.#point.set(...toward(v, across, h.glow.angles[1]));
    glow.z *= 2.1;
    glow.normalize();
    u.glowAt.value.set(glow.x, glow.y, glow.z, h.glow.tight);
    u.glow.value.set(...h.glow.colour, h.glow.amount);
    u.air.value.set(h.air.start, h.air.reach, h.air.most);
    const side: V3 = [v.right[0], v.right[1], -v.stop.lean];
    u.side.value.set(...side, side[0] * v.axis[0] + side[1] * v.axis[1] + side[2] * v.axis[2]);
    u.mistLeft.value.set(...h.mist.left);
    u.mistRight.value.set(...h.mist.right);
    u.mistTop.value.set(v.stop.seat[2] + h.mist.top[0], v.stop.seat[2] + h.mist.top[1]);
    u.sun.value.set(...h.sun.colour).multiplyScalar(h.sun.strength / Math.PI);
    u.sunAt.value.set(...toward(v, ...h.sun.angles));
    u.lamp.value.set(...h.key.colour).multiplyScalar(h.key.watts / light.watts.key);
    u.lampAt.value.set(...lampAt(v, h.key));
    u.reach.value.set(v.stop.z + 3.33, light.watts.key / Math.PI ** 2);
    u.under.value.set(...h.soft.under).multiplyScalar(h.soft.amount);
    u.over.value.set(...h.soft.over).multiplyScalar(h.soft.amount);
    u.dew.value = h.dew;
    u.stir.value.set(look.time, look.stir);
    // Only the stretch of the tree that is in sight. The limits are wide enough that nothing appears or goes while it can be seen.
    const { z } = v.stop, { t } = look;
    for (const p of this.#pieces) {
      p.mesh.visible = p.kind === "lawn" ? t < 1.9 : p.kind === "ground" ? t < 2.9 : p.kind === "neighbours" ? t < 4.9 : p.kind === "crowns" || p.kind.startsWith("canopy") || p.low < z + 7.6 && p.high > z - 4.6;
      if (p.name === STORE) {
        p.geometry.setDrawRange(0, p.geometry.index!.count / ACORNS * look.acorns);
        p.mesh.visible &&= look.acorns > 0;
      }
    }
    this.#hour = h;
  }
  #hour: Air | null = null;

  /** Puts Tip in his place, and the lamps into his space. */
  #stand({ shot, place }: Placed): void {
    this.#body.pose(shot, FUR);
    const u = (this.#body.meshes[0]!.material as RawShaderMaterial).uniforms, light = this.#light;
    const to = this.#place.fromArray([...place, 0, 0, 0, 1]).transpose();
    const back = this.#inverse.copy(to).invert(), feet: V3 = [place[3]!, place[7]!, place[11]!];
    (u.view!.value as Matrix4).multiplyMatrices(this.#set.view.value, to);
    (u.eye!.value as Vector3).set(...this.#view!.eye).applyMatrix4(back);
    // Lamps come along with him.
    const lamp = ({ at: from, colour: shines }: Beam, at: Vector3, colour: Vector3, main = false): void => {
      at.set(...add(feet, from)).applyMatrix4(back);
      if (!main) at.sub(MIDDLE).normalize();
      colour.set(...shines);
    };
    lamp(light.key, u.KEY_AT!.value as Vector3, u.keyLight!.value as Vector3, true);
    lamp(light.rim, u.rimAt!.value as Vector3, u.rimLight!.value as Vector3);
    lamp(light.lamp, u.lampNear!.value as Vector3, u.lampLight!.value as Vector3);
    lamp(light.fill, u.fillAt!.value as Vector3, u.fillLight!.value as Vector3);
    (u.sunNear!.value as Vector3).copy(this.#set.sunAt.value).transformDirection(back);
    (u.upward!.value as Vector3).set(0, 0, 1).transformDirection(back);
  }

  /** What shines on Tip now. Each strength is power / (pi^2 * distance^2), as in Blender. */
  get #light(): Light {
    const v = this.#view!, h = this.#hour!, { sun, sunAt, under, over } = this.#set;
    const beam = (l: Lamp): Beam => {
      const far = l.at[0] ** 2 + l.at[1] ** 2 + (l.at[2] - 1) ** 2, k = l.watts / (Math.PI ** 2 * far);
      return { at: sub(lampAt(v, l), v.stop.seat), colour: [l.colour[0] * k, l.colour[1] * k, l.colour[2] * k] };
    };
    return { key: beam(h.tipKey), rim: beam(h.tipRim), lamp: beam(h.key), fill: beam(h.fill), sun: { at: sunAt.value.toArray(), colour: sun.value.toArray() }, under: under.value.toArray(), over: over.value.toArray() };
  }

  /** The same as it lies in the picture: to the right, into it, and up. For a Tip who takes his light along when he leaves it. */
  lightOn(look: Look): Light {
    this.#aim(look);
    const { across, ahead, above } = this.#view!, light = this.#light, seen = ({ at, colour }: Beam): Beam => ({ at: [dot(at, across), dot(at, ahead), dot(at, above)], colour });
    return { ...light, key: seen(light.key), rim: seen(light.rim), lamp: seen(light.lamp), fill: seen(light.fill), sun: seen(light.sun) };
  }

  /** The round shapes that keep light from what is near Tip. */
  #shade(tip: Placed | null): void {
    const { tip: { value: balls }, tipNear: { value: near } } = this.#set;
    near.set(0, 0, 0, 0);
    if (!tip) return;
    const { shot: { skeleton }, place: m } = tip, size = Math.hypot(m[0]!, m[4]!, m[8]!);
    const put = (i: number, x: number, y: number, z: number, r: number): void => {
      balls[i]!.set(m[0]! * x + m[1]! * y + m[2]! * z + m[3]!, m[4]! * x + m[5]! * y + m[6]! * z + m[7]!, m[8]! * x + m[9]! * y + m[10]! * z + m[11]!, r * size);
    };
    for (let i = 0; i < 4; i++) put(i, ...(skeleton.shaders.subarray(i * 4, i * 4 + 4) as unknown as [number, number, number, number]));
    this.#joints.forEach(({ slot, at: [x, y, z], radius }, i) => {
      const b = skeleton.bones.subarray(slot * 12, slot * 12 + 12);
      put(4 + i, b[0]! * x + b[1]! * y + b[2]! * z + b[3]!, b[4]! * x + b[5]! * y + b[6]! * z + b[7]!, b[8]! * x + b[9]! * y + b[10]! * z + b[11]!, radius * skeleton.size);
    });
    // The body is the middle of it all.
    near.set(balls[1]!.x, balls[1]!.y, balls[1]!.z, (6 * size) ** 2);
  }
}
