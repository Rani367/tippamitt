import { CustomBlending, GLSL3, Matrix4, Mesh, OneFactor, OneMinusSrcAlphaFactor, PerspectiveCamera, PlaneGeometry, RawShaderMaterial, Scene, Vector3, WebGLRenderer, WebGLRenderTarget } from "three";
import { Body, loadShapes, type Shapes, type Shot, type Uniforms } from "./body.ts";
import { MARGIN } from "./figure.ts";
import { type Model, readModel } from "./model.ts";
import { groundFragment, groundVertex, STUDIO } from "./shader.ts";
import modelUrl from "./tip.glb?url";

export type { Shot } from "./body.ts";

/** The box around Tip is this many model units high. His feet stand at 95.5 % of it. */
export const BOX = 2.2;
const MIDDLE = new Vector3(0.16, 0, 1.0);
export const TURNED = 14;
export const RAISED = 5;
const FAR = 13;

/** A scene that shows the shared canvas itself. It draws again whatever a Tip elsewhere has drawn over. */
export interface Tenant { redraw(): void }

/** Buffers with four samples for each pixel. Our own, because the browser's take twice the memory for a depth nobody needs. */
interface Board { target: WebGLRenderTarget; frame: WebGLFramebuffer; colour: WebGLRenderbuffer; depth: WebGLRenderbuffer; width: number; height: number }

/** The one WebGL context of a page. Every Tip is drawn here and copied into its own canvas. */
export class Stage {
  readonly #renderer: WebGLRenderer;
  readonly #scene = new Scene();
  readonly #camera = new PerspectiveCamera();
  readonly #body: Body;
  readonly #ground: Mesh<PlaneGeometry, RawShaderMaterial>;
  readonly #watchers = new Set<() => void>();
  readonly shapes: Shapes;
  readonly joints: Model["joints"];
  #ready = true;
  #side = 0;
  #board: Board | null = null;
  #tenant: Tenant | null = null;

  static async open(): Promise<Stage> {
    const file = await fetch(modelUrl);
    if (!file.ok) throw new Error(`tip.glb: ${file.status}`);
    return new Stage(await loadShapes(readModel(await file.arrayBuffer())));
  }

  private constructor(shapes: Shapes) {
    this.shapes = shapes;
    this.joints = shapes.joints;
    this.#renderer = new WebGLRenderer({ alpha: true, antialias: false, depth: false, premultipliedAlpha: true, stencil: false, powerPreference: "low-power" });
    this.#renderer.autoClear = false;
    this.#renderer.setClearColor(0, 0);
    this.#renderer.info.autoReset = false;
    this.#frame();
    const uniforms: Uniforms = { view: { value: new Matrix4().multiplyMatrices(this.#camera.projectionMatrix, this.#camera.matrixWorldInverse) }, eye: { value: this.#camera.position } };
    this.#body = new Body(shapes, STUDIO, uniforms);
    this.#ground = new Mesh(new PlaneGeometry(2, 2), new RawShaderMaterial({
      glslVersion: GLSL3, vertexShader: groundVertex, fragmentShader: groundFragment, transparent: true, depthWrite: false, blending: CustomBlending, blendSrc: OneFactor, blendDst: OneMinusSrcAlphaFactor,
      uniforms: { view: uniforms.view!, ground: { value: new Float32Array(4) } },
    }));
    this.#ground.frustumCulled = this.#ground.matrixAutoUpdate = false;
    this.#ground.renderOrder = -1;
    this.#ground.onBeforeRender = () => { this.#ground.material.uniformsNeedUpdate = true; };
    this.#scene.add(...this.#body.meshes, this.#ground);

    const canvas = this.#renderer.domElement;
    canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.#ready = false;
      this.#tell();
    });
    canvas.addEventListener("webglcontextrestored", () => {
      this.#ready = true;
      this.#side = 0;
      this.#board = null;
      this.#tell();
    });
  }

  /** False while the graphics card has taken the context away. */
  get ready(): boolean {
    return this.#ready;
  }

  /** The renderer, for the scene that shows its canvas, for measuring and for tests of context loss. */
  get renderer(): WebGLRenderer {
    return this.#renderer;
  }

  /** Hands the canvas to a scene that puts it on the page. The function that comes back ends that. */
  let(tenant: Tenant): () => void {
    this.#tenant = tenant;
    return () => {
      if (this.#tenant !== tenant) return;
      this.#tenant = null;
      this.#side = 0;
      this.#renderer.domElement.remove();
      this.#renderer.setSize(1, 1, false);
      this.#clear();
    };
  }

  /** Makes the programs of a scene ready, off to the side where the browser can do that. */
  async compile(scene: Scene, camera: PerspectiveCamera): Promise<void> {
    this.#renderer.setRenderTarget(this.#prepare().target);
    const done = this.#renderer.compileAsync(scene, camera);
    this.#renderer.setRenderTarget(null);
    await done;
  }

  /**
   * Paints the lower left corner of the canvas, `width` by `height` pixels. `view` is where the whole picture lies,
   * when the corner shows only a part of it. `alpha` is what the picture starts with: 0 is empty.
   */
  paint(width: number, height: number, alpha: number, draw: (renderer: WebGLRenderer) => void, view: readonly [number, number, number, number] = [0, 0, width, height]): void {
    const renderer = this.#renderer, gl = renderer.getContext() as WebGL2RenderingContext, { target, frame } = this.#prepare();
    target.viewport.set(...view);
    target.scissor.set(0, 0, width, height);
    target.scissorTest = true;
    renderer.setRenderTarget(target);
    renderer.setClearColor(0, alpha);
    renderer.clear();
    draw(renderer);
    renderer.setRenderTarget(null);
    renderer.setScissorTest(false);
    renderer.state.bindFramebuffer(gl.READ_FRAMEBUFFER, frame);
    renderer.state.bindFramebuffer(gl.DRAW_FRAMEBUFFER, null);
    gl.blitFramebuffer(0, 0, width, height, 0, 0, width, height, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.invalidateFramebuffer(gl.READ_FRAMEBUFFER, [gl.COLOR_ATTACHMENT0, gl.DEPTH_ATTACHMENT]);
    renderer.state.bindFramebuffer(gl.READ_FRAMEBUFFER, null);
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
    into.drawImage(this.#renderer.domElement, 0, this.#renderer.domElement.height - drawn, drawn, drawn, 0, 0, side, side);
    this.#tenant?.redraw();
  }

  /** Draws into the lower left corner of the shared canvas and returns the side of that square. */
  render(shot: Shot, side: number): number {
    const renderer = this.#renderer, { width, height } = renderer.domElement;
    if (this.#tenant ? side > Math.min(width, height) : side > this.#side) {
      this.#side = side;
      renderer.setSize(Math.max(side, this.#tenant ? width : 0), Math.max(side, this.#tenant ? height : 0), false);
    }
    this.#body.pose(shot);
    this.#ground.visible = shot.skeleton.ground[3]! > 0.01;
    this.#ground.material.uniforms.ground!.value = shot.skeleton.ground;

    this.paint(side, side, 0, () => renderer.render(this.#scene, this.#camera));
    return side;
  }

  /** The buffers, as large as the canvas is now. */
  #prepare(): Board {
    const { width, height } = this.#renderer.domElement, now = this.#board;
    if (now?.width === width && now.height === height) return now;
    const gl = this.#renderer.getContext() as WebGL2RenderingContext;
    const [frame, colour, depth] = now ? [now.frame, now.colour, now.depth] : [gl.createFramebuffer(), gl.createRenderbuffer(), gl.createRenderbuffer()];
    const { state } = this.#renderer;
    state.bindFramebuffer(gl.FRAMEBUFFER, frame);
    for (const [buffer, format, place] of [[colour, gl.RGBA8, gl.COLOR_ATTACHMENT0], [depth, gl.DEPTH_COMPONENT16, gl.DEPTH_ATTACHMENT]] as const) {
      gl.bindRenderbuffer(gl.RENDERBUFFER, buffer);
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, 4, format, width, height);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, place, gl.RENDERBUFFER, buffer);
    }
    gl.bindRenderbuffer(gl.RENDERBUFFER, null);
    state.bindFramebuffer(gl.FRAMEBUFFER, null);
    // Its texture is never made: three.js only needs something that stands for the buffers.
    const target = new WebGLRenderTarget(width, height);
    (this.#renderer as unknown as { setRenderTargetFramebuffer(target: WebGLRenderTarget, frame: WebGLFramebuffer): void }).setRenderTargetFramebuffer(target, frame);
    this.#board = { target, frame, colour, depth, width, height };
    return this.#board;
  }

  #clear(): void {
    if (!this.#board) return;
    const gl = this.#renderer.getContext() as WebGL2RenderingContext, { frame, colour, depth } = this.#board;
    gl.deleteFramebuffer(frame);
    gl.deleteRenderbuffer(colour);
    gl.deleteRenderbuffer(depth);
    this.#board = null;
  }

  #tell(): void {
    for (const changed of [...this.#watchers]) changed();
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
