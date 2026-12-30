/** Where Tip is on the pretended desktop, and how large, for a sheet that stays with him. */
export interface Found { x: number; y: number; unit: number }

const shown = (el: Element): boolean => el.checkVisibility({ opacityProperty: false, visibilityProperty: true });

/** Copies what the pages of the pretended desktop show onto one canvas, from the back to the front. Good enough to judge pictures, and not a browser. */
export function paint(into: CanvasRenderingContext2D, screen: HTMLElement, pages: (HTMLIFrameElement | null)[], notch: { width: number; height: number } | null): Found | null {
  const k = screen.getBoundingClientRect().width / screen.offsetWidth;
  let found: Found | null = null;
  into.setTransform(1, 0, 0, 1, 0, 0);
  walk(into, screen.querySelector(".desktop")!, 1 / k, 0, 0);
  for (const frame of pages) {
    const body = frame?.contentDocument?.body;
    if (!frame || !body) continue;
    const { offsetLeft: x, offsetTop: y, offsetWidth: w, offsetHeight: h } = frame, isTour = frame.className === "tour";
    into.save();
    into.beginPath();
    into.roundRect(x, y, w, h, isTour ? 12 : 0);
    if (isTour) { into.save(); into.shadowColor = "rgb(0 0 0 / 0.45)"; into.shadowBlur = 50; into.shadowOffsetY = 20; into.fill(); into.restore(); }
    into.clip();
    into.translate(x, y);
    walk(into, body, 1, 0, 0);
    into.restore();
    const seat = body.querySelector<HTMLCanvasElement>(frame.className === "companion" ? ".seat canvas" : isTour ? ".climb-live" : ".flight-tip");
    const box = seat?.getBoundingClientRect();
    if (box && box.width > 1 && shown(seat!) && opacityOf(seat!) > 0.5) {
      const [left, top, right, low] = filled(seat!), wide = Math.max(right - left, low - top) * box.width;
      found = { x: x + box.x + (left + right) / 2 * box.width, y: y + box.y + (top + low) / 2 * box.height, unit: wide / 2.9 };
    }
  }
  if (notch) {
    into.fillStyle = "#000";
    into.beginPath();
    into.roundRect(screen.offsetWidth / 2 - notch.width / 2, 0, notch.width, notch.height, [0, 0, 9, 9]);
    into.fill();
  }
  return found;
}

/** The last picture of the forest. The browser empties its canvas after each one, and draws it less often than Tip. */
const last = document.createElement("canvas");
/** To be called right after a step, as long as what the graphics card has just drawn can still be read. */
export function keepForest(tour: HTMLIFrameElement): void {
  const scene = tour.contentDocument?.querySelector<HTMLCanvasElement>(".climb-scene canvas");
  if (!scene || !filled(scene)[2]) return;
  last.width = scene.width;
  last.height = scene.height;
  last.getContext("2d")!.drawImage(scene, 0, 0);
}
const small = Object.assign(document.createElement("canvas"), { width: 64, height: 64 });
/** The part of a canvas that has something on it: left, upper, right and lower edge, as shares of it. */
function filled(canvas: HTMLCanvasElement): [number, number, number, number] {
  const into = small.getContext("2d", { willReadFrequently: true })!, edges: [number, number, number, number] = [1, 1, 0, 0];
  into.clearRect(0, 0, 64, 64);
  into.drawImage(canvas, 0, 0, 64, 64);
  into.getImageData(0, 0, 64, 64).data.forEach((n, i) => {
    if (i % 4 !== 3 || n < 24) return;
    const x = (i >> 2) % 64 / 64, y = Math.floor((i >> 2) / 64) / 64;
    [edges[0], edges[1], edges[2], edges[3]] = [Math.min(edges[0], x), Math.min(edges[1], y), Math.max(edges[2], x + 1 / 64), Math.max(edges[3], y + 1 / 64)];
  });
  return edges;
}

function opacityOf(el: Element): number {
  let all = 1;
  for (let at: Element | null = el; at; at = at.parentElement) all *= Number(getComputedStyle(at).opacity);
  return all;
}

function walk(into: CanvasRenderingContext2D, el: Element, k: number, ox: number, oy: number): void {
  const style = getComputedStyle(el), opacity = Number(style.opacity);
  if (style.display === "none" || style.visibility === "hidden" || opacity === 0 || el.classList.contains("sr-only")) return;
  const box = el.getBoundingClientRect(), x = box.x * k - ox, y = box.y * k - oy, w = box.width * k, h = box.height * k;
  into.save();
  into.globalAlpha *= opacity;
  const cut = /path\("(.+)"\)/.exec(style.clipPath)?.[1];
  if (cut) { into.translate(x, y); into.clip(new Path2D(cut)); into.translate(-x, -y); }
  if (style.backgroundColor !== "rgba(0, 0, 0, 0)" && w > 0) {
    into.fillStyle = style.backgroundColor;
    into.beginPath();
    into.roundRect(x, y, w, h, parseFloat(style.borderRadius) || 0);
    into.fill();
  }
  const soft = /blur\(([\d.]+)px\)/.exec(style.filter)?.[1], drawn = el as HTMLCanvasElement | HTMLImageElement;
  if (el.tagName === "CANVAS" && drawn.width > 1 && w > 0) {
    const picture = el.parentElement?.className === "climb-scene" ? last : drawn as HTMLCanvasElement;
    if (soft) into.filter = `blur(${(Number(soft) * w) / drawn.width}px)`;
    into.drawImage(picture, x, y, w, h);
    into.filter = "none";
  } else if (el.tagName === "IMG" && (drawn as HTMLImageElement).complete && w > 0) into.drawImage(drawn, x, y, w, h);
  else if (el instanceof (el.ownerDocument.defaultView as Window & typeof globalThis).SVGPathElement) {
    const m = el.getScreenCTM()!;
    into.translate(m.e, m.f);
    into.scale(m.a, m.d);
    if (style.fill !== "none") { into.fillStyle = style.fill; into.fill(new Path2D(el.getAttribute("d") ?? "")); }
  } else {
    const children = [...el.childNodes].map((node) => [node.nodeType === 1 ? Number(getComputedStyle(node as Element).zIndex) || 0 : 0, node] as const).sort((a, b) => a[0] - b[0]);
    for (const [, node] of children) {
      if (node.nodeType === 1) walk(into, node as Element, k, ox, oy);
      else if (node.nodeType === 3 && node.textContent!.trim()) write(into, node as Text, style, k);
    }
  }
  into.restore();
}

/** Line by line, where the browser has put the words. */
function write(into: CanvasRenderingContext2D, node: Text, style: CSSStyleDeclaration, k: number): void {
  const range = node.ownerDocument.createRange(), words = node.data, size = parseFloat(style.fontSize);
  into.fillStyle = style.color;
  into.font = `${style.fontWeight} ${size}px ${style.fontFamily}`;
  into.textBaseline = "alphabetic";
  let line = "", from: DOMRect | null = null;
  const flush = (): void => { if (from && line.trim()) into.fillText(line, from.x * k, from.y * k + from.height * k * 0.5 + size * 0.34); line = ""; from = null; };
  for (let i = 0; i < words.length; i++) {
    range.setStart(node, i);
    range.setEnd(node, i + 1);
    const box = range.getBoundingClientRect();
    if (from && box.width && Math.abs(box.y - (from as DOMRect).y) > 2) flush();
    if (box.width) { from ??= box; line += words[i]; }
  }
  flush();
}
