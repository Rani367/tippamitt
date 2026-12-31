import { pretendDesktop } from "../companion/desktop.ts";
import type { Way } from "../flight/flight.ts";
import type { DesktopNews } from "../shared/bridge-mock.ts";
import { keepForest, paint } from "./paint.ts";
import "../shared/base.css";
import "./finale.css";

/*
 * The end of the tour as the person sees it: a pretended desktop with a notch, the window of the tour on it, and the layer of
 * the flight above both, each a page of its own as in the app. This page plays the shell. Press "Finish" in the tour.
 *
 *   ?display=1512x982  ?window=216,131,1080,720  ?notch=none  ?late=1 (the layer is never ready)
 *   and everything for the tour, such as ?reduce=1, ?lang=he, ?text=150
 *
 * From the console, `await finale.film({ every: 40, from: 0, to: 4200 })` plays it on a clock of its own, picture by picture,
 * and gives back one sheet with the whole desktop and one that stays with Tip.
 */
const query = new URLSearchParams(location.search);
const [width, height] = (query.get("display") ?? "1512x982").split("x").map(Number) as [number, number];
const [x, y, w, h] = (query.get("window") ?? "216,131,1080,720").split(",").map(Number) as [number, number, number, number];
const notch = query.get("notch") === "none" ? null : { width: 185, height: 32 };

/** Time for all the pages together. It runs by itself, or in steps. */
class Time {
  now = performance.now();
  held = false;
  readonly #zero = Date.now() - this.now;
  readonly #real = window.setTimeout.bind(window);
  readonly #pages = new Map<Window, { frames: Map<number, FrameRequestCallback>; timers: Map<number, { at: number; run: () => void }> }>();
  #id = 0;

  constructor() {
    const run = (): void => { if (!this.held) this.step(Math.min(50, performance.now() - this.now)); this.#real(run, 4); };
    run();
  }
  wait(ms: number): Promise<void> { return new Promise((done) => this.#real(done, ms)); }

  /** Before the first script of the page has run. */
  adopt(page: Window & typeof globalThis): void {
    const frames = new Map<number, FrameRequestCallback>(), timers = new Map<number, { at: number; run: () => void }>();
    this.#pages.set(page, { frames, timers });
    page.performance.now = () => this.now;
    page.Date.now = () => Math.round(this.#zero + this.now);
    page.requestAnimationFrame = (callback) => { frames.set(++this.#id, callback); return this.#id; };
    page.cancelAnimationFrame = (id) => void frames.delete(id);
    page.setTimeout = ((callback: (...args: unknown[]) => void, ms = 0, ...args: unknown[]) => { timers.set(++this.#id, { at: this.now + ms, run: () => callback(...args) }); return this.#id; }) as typeof page.setTimeout;
    page.clearTimeout = (id) => void timers.delete(id as number);
  }
  leave(page: Window): void { this.#pages.delete(page); }

  step(ms: number): void {
    this.now += ms;
    for (const [page, { frames, timers }] of this.#pages) {
      for (const [id, timer] of [...timers].sort((a, b) => a[1].at - b[1].at)) if (timer.at <= this.now && timers.delete(id)) timer.run();
      const due = [...frames.values()];
      frames.clear();
      for (const callback of due) callback(this.now);
      if (this.held) for (const animation of page.document.getAnimations()) {
        animation.pause();
        const { endTime } = animation.effect!.getComputedTiming(), at = Number(animation.currentTime ?? 0) + ms;
        if (at >= Number(endTime)) animation.finish(); else animation.currentTime = at;
      }
    }
  }
}
const time = new Time();

const screen = document.createElement("div");
screen.className = "screen";
screen.style.cssText = `width:${width}px;height:${height}px`;
document.body.append(screen);
pretendDesktop(notch);
screen.append(...document.querySelectorAll(".desktop, .desktop-notch"));
const fit = (): void => { screen.style.transform = `scale(${Math.min(innerWidth / width, innerHeight / height)})`; };
addEventListener("resize", fit);
fit();

function open(kind: "tour" | "layer" | "companion", file: string, more: Record<string, string> = {}): HTMLIFrameElement {
  const frame = document.createElement("iframe"), search = new URLSearchParams(query);
  for (const [name, value] of Object.entries({ desktop: "1", ...(notch ? {} : { notch: "none" }), ...more })) search.set(name, value);
  frame.className = kind;
  frame.src = `/${file}?${search}`;
  screen.append(frame);
  const early = setInterval(() => {
    const page = frame.contentWindow as (Window & typeof globalThis) | null;
    if (!page || page.location.href === "about:blank") return;
    clearInterval(early);
    time.adopt(page);
  }, 0);
  return frame;
}

const companion = open("companion", "companion.html");
companion.style.cssText = `left:${width / 2 - 360}px;top:0;width:720px;height:${Math.min(1200, height)}px`;
const tour = open("tour", "index.html", { onboarded: "0", stop: query.get("stop") ?? "5" });
tour.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px`;

/** What the shell does, in the order in which it happens. For tests by hand. */
const log: [number, string][] = [];
const channel = new BroadcastChannel("tippamitt");
const tell = (news: DesktopNews): void => channel.postMessage(news);
let layer: HTMLIFrameElement | null = null, isReady = false;
const end = (): void => {
  if (layer) time.leave(layer.contentWindow!);
  layer?.remove();
  layer = null;
  isReady = false;
};
channel.onmessage = ({ data }: MessageEvent<DesktopNews>) => {
  if (data.to !== "shell") return;
  log.push([time.now, data.call === "is" ? data.state : data.call]);
  switch (data.call) {
    case "prepare": layer ??= open("layer", "flight.html"); break;
    case "end": end(); break;
    case "cut": tell({ to: "windows", news: { type: "cut" } }); break;
    case "welcome": tell({ to: "windows", welcome: "I’m home. Press Control Shift Space whenever you need me" }); break;
    case "is":
      if (data.state === "ready") isReady = !query.has("late");
      if (data.state !== "ready" || isReady) tell({ to: "windows", news: { type: data.state } });
      if (data.state === "over") end();
      break;
    case "fly": {
      const way: Way = { width, height, window: { x, y, width: w }, notch: { x: width / 2, width: notch?.width ?? 150, height: notch?.height ?? 0 } };
      if (isReady) tell({ to: "windows", news: { type: "off", leap: data.leap, way } });
      tell({ to: "windows", way: isReady ? way : null });
    }
  }
};

interface Film { from?: number; to?: number; every?: number; columns?: number; cell?: number; close?: number; press?: Record<number, () => void> }
/** Plays the end from the click on "Finish", with pictures so many milliseconds apart. */
async function film({ from = 0, to = 5200, every = 40, columns = 8, cell = 380, close = 300, press = {} }: Film = {}): Promise<{ desktop: HTMLCanvasElement; tip: HTMLCanvasElement }> {
  const pictures = Math.floor((to - from) / every) + 1, rows = Math.ceil(pictures / columns), k = cell / width, high = Math.round(height * k);
  const [desktop, tip, one] = [cell, close, width].map((side, i) => Object.assign(document.createElement("canvas"), i === 0 ? { width: cell * columns, height: high * rows } : i === 1 ? { width: side * columns, height: side * rows } : { width, height })) as [HTMLCanvasElement, HTMLCanvasElement, HTMLCanvasElement];
  const [a, b, into] = [desktop, tip, one].map((c) => c.getContext("2d")!) as [CanvasRenderingContext2D, CanvasRenderingContext2D, CanvasRenderingContext2D];
  time.held = true;
  const button = [...tour.contentDocument!.querySelectorAll("button")].find((el) => el.classList.contains("is-large"))!, later = Object.entries(press).map(([at, run]) => [Number(at), run] as const);
  let last = { x: x + w * 0.7, y: y + h * 0.5, unit: 92 };
  const named = (c: CanvasRenderingContext2D, left: number, top: number, ms: number): void => { c.fillStyle = "#fff"; c.font = "600 13px system-ui"; c.shadowColor = "#000"; c.shadowBlur = 4; c.fillText(`${(ms / 1000).toFixed(3)} s`, left + 6, top + 16); c.shadowBlur = 0; };
  const step = (ms: number): void => { time.step(ms); keepForest(tour); };
  // The forest is drawn every 30 ms, and the first picture needs one.
  for (let i = 0; i < 12; i++) step(1000 / 120);
  log.length = 0;
  button.click();
  await time.wait(30);
  const began = time.now;
  for (let i = 0, ms = 0; i < pictures; ms += 1000 / 120) {
    while (later.length && later[0]![0] <= ms) later.shift()![1]();
    step(1000 / 120);
    // Messages between the pages take real time.
    await time.wait(3);
    if (ms < from + i * every - 1) continue;
    // Once more without a step, so that what the graphics card has just drawn can still be read.
    step(0);
    const seen = paint(into, screen, [tour, companion, layer], notch);
    if (seen) last = seen;
    const [column, row] = [i % columns, Math.floor(i / columns)], side = Math.max(210, last.unit * 4.4);
    a.imageSmoothingQuality = b.imageSmoothingQuality = "high";
    a.drawImage(one, 0, 0, width, height, column * cell, row * high, cell - 2, high - 2);
    b.fillStyle = "#1c2233";
    b.fillRect(column * close, row * close, close, close);
    b.drawImage(one, last.x - side / 2, last.y - side / 2, side, side, column * close, row * close, close - 2, close - 2);
    named(a, column * cell, row * high, time.now - began);
    named(b, column * close, row * close, time.now - began);
    i++;
  }
  time.held = false;
  return { desktop, tip };
}

const finale = { film, time, log, tour, companion, get layer() { return layer; } };
declare global { interface Window { finale: typeof finale } }
window.finale = finale;
