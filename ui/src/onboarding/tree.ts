import { SHAPES } from "../shared/tip/geometry.ts";

/**
 * The scene: one tall tree at dusk, drawn from the shapes Tip is made of. Leaves and far crowns are
 * paddle tails, the hole in the trunk is the hollow. Every number comes from a fixed seed, so the
 * tree is the same tree each time.
 *
 * World units are CSS pixels. y = 0 is the middle of the window at the foot of the tree, and each
 * stop is GAP higher than the one before. x = 0 is the middle of the trunk.
 */
export const GAP = 1000;
export const STOPS = 9;
export const GROUND = 226;
const TOP = -(STOPS - 1) * GAP;

const n = (value: number): string => (Math.round(value * 10) / 10).toString();

function random(seed: number): () => number {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Where the middle of the trunk is at a height, and how wide it is to each side. */
export const middle = (y: number): number => 11 * Math.sin(y / 430) + 5 * Math.sin(y / 171 + 1);
export function half(y: number): number {
  const up = Math.min(1, Math.max(0, (GROUND - y) / (GROUND - TOP)));
  const root = 150 * Math.exp(-Math.max(0, GROUND - y) / 62);
  // Above the last branch the trunk runs out into the crown.
  const end = Math.min(1, Math.max(0.1, (y - TOP + 170) / 250));
  return (112 - 78 * up ** 0.85 + 4 * Math.sin(y / 96)) * end + root;
}

export interface Seat {
  /** Tip's middle, from the middle of the trunk. */
  x: number;
  /** Tip's feet, from the middle of the window. */
  y: number;
  size: number;
}

const perch = (stop: number, y: number, out: number, size = 164): Seat => {
  const at = -stop * GAP + y;
  return { x: middle(at) - half(at) - out, y, size };
};

/** Where Tip is at each stop: on the ground, in the hollow, on seven branches. */
export const SEATS: readonly Seat[] = [
  { x: -218, y: GROUND + 26, size: 230 },
  { x: middle(-GAP + 40), y: 62, size: 168 },
  perch(2, 150, 52),
  perch(3, 132, 50),
  perch(4, 166, 38),
  perch(5, 176, 52, 150),
  perch(6, 140, 52),
  perch(7, 186, 52, 146),
  { x: -58, y: 93, size: 164 },
];

/** The hollow, as on the notch: a wide arch, standing on its lip here. */
export const hollowPath = (x: number, y: number, w: number, h: number): string =>
  `M${n(x - w / 2)} ${n(y - h * 0.12)}C${n(x - w / 2)} ${n(y - h * 0.72)} ${n(x - w * 0.3)} ${n(y - h)} ${n(x)} ${n(y - h)}` +
  `C${n(x + w * 0.3)} ${n(y - h)} ${n(x + w / 2)} ${n(y - h * 0.72)} ${n(x + w / 2)} ${n(y - h * 0.12)}` +
  `C${n(x + w / 2)} ${n(y + 5)} ${n(x + w * 0.3)} ${n(y + 7)} ${n(x)} ${n(y + 7)}C${n(x - w * 0.3)} ${n(y + 7)} ${n(x - w / 2)} ${n(y + 5)} ${n(x - w / 2)} ${n(y - h * 0.12)}Z`;

const path = (cls: string, d: string, more = ""): string => `<path class="${cls}" d="${d}"${more}/>`;

/** A paddle tail, from its root at the origin, pointing up. */
const paddle = (w: number, h: number): string =>
  `M0 0C${n(-w * 0.22)} ${n(-h * 0.16)} ${n(-w * 0.5)} ${n(-h * 0.34)} ${n(-w * 0.5)} ${n(-h * 0.64)}` +
  `C${n(-w * 0.5)} ${n(-h * 0.9)} ${n(-w * 0.26)} ${n(-h)} 0 ${n(-h)}` +
  `C${n(w * 0.26)} ${n(-h)} ${n(w * 0.5)} ${n(-h * 0.9)} ${n(w * 0.5)} ${n(-h * 0.64)}` +
  `C${n(w * 0.5)} ${n(-h * 0.34)} ${n(w * 0.22)} ${n(-h * 0.16)} 0 0Z`;

const leaf = (cls: string, x: number, y: number, angle: number, size: number): string =>
  path(cls, paddle(size * 0.56, size), ` transform="translate(${n(x)} ${n(y)}) rotate(${n(angle)})"`);

/** Leaves that fan out around a direction, back row first. */
function spray(x: number, y: number, angle: number, count: number, size: number, rnd: () => number): string {
  let out = "";
  for (const [cls, turn, grow] of [["leaf-low", 9, 1.12], ["leaf", -4, 0.94], ["leaf-top", 6, 0.68]] as const) {
    const here = cls === "leaf-top" ? Math.max(1, count - 3) : count;
    for (let i = 0; i < here; i++) {
      const spread = here === 1 ? 0 : (i / (here - 1) - 0.5) * 2;
      out += leaf(cls, x + spread * size * 0.16, y, angle + spread * 74 + turn + (rnd() - 0.5) * 12, size * grow * (1 - Math.abs(spread) * 0.2) * (0.92 + rnd() * 0.16));
    }
  }
  return out;
}

type Dot = [number, number];
const along = ([ax, ay]: Dot, [bx, by]: Dot, [cx, cy]: Dot, t: number): Dot => {
  const s = 1 - t;
  return [ax * s * s + 2 * bx * s * t + cx * t * t, ay * s * s + 2 * by * s * t + cy * t * t];
};

/** A smooth line through points. */
const smooth = (dots: Dot[]): string => {
  let d = "";
  for (let i = 1; i < dots.length - 1; i++) {
    const [x, y] = dots[i]!;
    const [u, v] = dots[i + 1]!;
    d += `Q${n(x)} ${n(y)} ${n((x + u) / 2)} ${n((y + v) / 2)}`;
  }
  const [x, y] = dots.at(-1)!;
  return `${d}L${n(x)} ${n(y)}`;
};

/** A branch that gets thinner towards its end, along a bend. */
function branch(from: Dot, bend: Dot, to: Dot, thick: number, thin: number, cls = "trunk"): string {
  const over: Dot[] = [];
  const under: Dot[] = [];
  for (let i = 0; i <= 12; i++) {
    const t = i / 12;
    const [x, y] = along(from, bend, to, t);
    const [u, v] = along(from, bend, to, Math.min(1, t + 0.01));
    const [p, q] = along(from, bend, to, Math.max(0, t - 0.01));
    const len = Math.hypot(u - p, v - q) || 1;
    const w = thin + (thick - thin) * (1 - t) ** 1.5;
    const nx = -(v - q) / len;
    const ny = (u - p) / len;
    over.push([x + nx * w, y + ny * w]);
    under.unshift([x - nx * w, y - ny * w]);
  }
  const [sx, sy] = over[0]!;
  return path(cls, `M${n(sx)} ${n(sy)}${smooth(over)}A${n(thin)} ${n(thin)} 0 0 1 ${n(under[0]![0])} ${n(under[0]![1])}${smooth(under)}Z`);
}

/** The outline of the trunk between two heights, from a to b of its half width (-1 is the left edge). */
function trunk(top: number, bottom: number, a: number, b: number, cls: string, wave = 0): string {
  const left: Dot[] = [];
  const right: Dot[] = [];
  for (let i = 0; i <= Math.ceil((bottom - top) / 20); i++) {
    const y = Math.min(bottom, top + i * 20);
    const m = middle(y);
    const h = half(y);
    left.push([m + a * h, y]);
    right.unshift([m + b * h + wave * Math.sin(y / 41) + wave * 0.6 * Math.sin(y / 17), y]);
  }
  const line = (dots: Dot[]): string => dots.map(([x, y]) => `L${n(x)} ${n(y)}`).join("");
  return path(cls, `M${line(left).slice(1)}${line(right)}Z`);
}

/** Marks in the bark: long lens shapes that follow the grain. */
function bark(top: number, bottom: number, rnd: () => number, clear: (x: number, y: number) => boolean): string {
  let d = "";
  for (let y = top + 20; y < bottom - 60; y += 34 + rnd() * 40) {
    const across = -0.62 + rnd() * 1.42;
    const len = 34 + rnd() * 78;
    const w = 1.6 + rnd() * 2.4;
    const x0 = middle(y) + across * half(y);
    const x1 = middle(y + len) + across * half(y + len);
    if (!clear((x0 + x1) / 2, y + len / 2)) continue;
    const mx = (x0 + x1) / 2;
    const my = y + len / 2;
    d += `M${n(x0)} ${n(y)}Q${n(mx - w)} ${n(my)} ${n(x1)} ${n(y + len)}Q${n(mx + w)} ${n(my)} ${n(x0)} ${n(y)}Z`;
  }
  return path("bark", d);
}

/**
 * Treetops along a line: the edge of a wood. Closed downwards to `floor`. Each top runs up to a soft
 * point, as firs do. Round ones look like clouds, and there are none in this story.
 */
function treetops(y: number, floor: number, size: number, rnd: () => number): string {
  let x = -1900;
  let d = `M${x} ${floor}L${x} ${n(y)}`;
  while (x < 1500) {
    const w = size * (0.5 + rnd() * 0.6);
    const high = w * (0.85 + rnd() * 0.7);
    const top = y - high;
    const valley = y + (rnd() - 0.5) * size * 0.3;
    const mid = x + w / 2;
    d += `C${n(x + w * 0.03)} ${n(y - high * 0.5)} ${n(mid - w * 0.16)} ${n(top)} ${n(mid)} ${n(top)}` +
      `C${n(mid + w * 0.16)} ${n(top)} ${n(x + w * 0.97)} ${n(y - high * 0.5)} ${n(x + w)} ${n(valley)}`;
    x += w;
  }
  return `${d}L${n(x)} ${floor}Z`;
}

/** The crown of a far tree: a paddle tail held upside down, full at the foot and slim at the top. */
const crown = (w: number, h: number): string =>
  `M0 0C${n(-w * 0.34)} 0 ${n(-w * 0.5)} ${n(-h * 0.1)} ${n(-w * 0.5)} ${n(-h * 0.27)}` +
  `C${n(-w * 0.5)} ${n(-h * 0.56)} ${n(-w * 0.17)} ${n(-h)} 0 ${n(-h)}` +
  `C${n(w * 0.17)} ${n(-h)} ${n(w * 0.5)} ${n(-h * 0.56)} ${n(w * 0.5)} ${n(-h * 0.27)}` +
  `C${n(w * 0.5)} ${n(-h * 0.1)} ${n(w * 0.34)} 0 0 0Z`;

/** A tree in the distance: a bare stem and a crown. */
function farTree(cls: string, x: number, foot: number, top: number, w: number, high: number): string {
  const s = w * 0.075;
  return path(cls, `M${n(x - s)} ${n(foot)}L${n(x - s * 0.6)} ${n(top + high * 0.8)}L${n(x + s * 0.6)} ${n(top + high * 0.8)}L${n(x + s)} ${n(foot)}Z`) +
    path(cls, crown(w, high), ` transform="translate(${n(x)} ${n(top + high)})"`);
}

const svg = (body: string, stop?: number): string => `<svg aria-hidden="true" focusable="false" width="1" height="1"${stop === undefined ? "" : ` data-stop="${stop}"`}>${body}</svg>`;

/** How much each layer moves for every pixel the camera climbs. */
export const PACE = { sky: 0.3, wood: 0.55, tree: 1, near: 1.4 } as const;

function sky(): string {
  const rnd = random(11);
  const end = PACE.sky * TOP;
  let out = path("moon", "M-226 0A226 226 0 1 1 226 0A226 226 0 1 1 -226 0Z", ` transform="translate(-86 ${n(end - 66)})"`);
  // Five steps of flat colour. Each is the roof of the wood below it.
  const bands = [-2020, -1440, -880, -340, 120];
  bands.forEach((y, i) => {
    out += path(`sky-${4 - i}`, treetops(y, 1400, 210 - i * 12, rnd));
  });
  for (const [x, top, w, tone] of [[-1180, -1130, 150, 2], [-880, -620, 170, 1], [-560, -960, 140, 2], [-330, -420, 160, 1], [-700, -180, 190, 0], [-1040, -60, 180, 0], [250, -760, 150, 1], [420, -260, 180, 0], [640, -900, 160, 2], [-150, -1240, 120, 2]] as const) {
    out += farTree(`far-${tone}`, x, 1400, top, w, w * 2.3);
  }
  return svg(out);
}

function wood(): string {
  let out = "";
  for (const [x, top, w] of [[-860, -1500, 250], [-520, -560, 270], [300, -1180, 230], [-1250, -780, 260], [560, -420, 260]] as const) {
    out += farTree("mid", x, 1400, top, w, w * 2.1);
  }
  return svg(out);
}

function ground(rnd: () => number): string {
  let out = path("hill", `M-2400 1500L-2400 ${GROUND + 24}C-1800 ${GROUND - 26} -1300 ${GROUND + 40} -760 ${GROUND + 14}C-420 ${GROUND - 4} -200 ${GROUND + 12} 0 ${GROUND + 8}C240 ${GROUND + 4} 480 ${GROUND + 34} 900 ${GROUND + 4}C1300 ${GROUND - 24} 1700 ${GROUND + 20} 2400 ${GROUND}L2400 1500Z`);
  // Tufts of small paddles at the edge of the ground.
  for (const [x, y, s] of [[-470, GROUND + 14, 46], [-430, GROUND + 12, 34], [300, GROUND + 20, 58], [352, GROUND + 22, 40], [-900, GROUND + 22, 52], [-1240, GROUND + 28, 44], [620, GROUND + 26, 50]] as const) {
    // An odd number, with one in the middle: two leaves on their own make a heart.
    for (const turn of [-58, 54, -30, 28, -3]) out += leaf(Math.abs(turn) > 40 ? "leaf-low" : Math.abs(turn) > 10 ? "leaf" : "leaf-top", x, y, turn + rnd() * 8, s * (0.9 + rnd() * 0.3));
  }
  return out;
}

/** The foot of the trunk runs out into five roots, as one shape. */
function roots(): string {
  const y = GROUND;
  const l = middle(y - 32) - half(y - 32);
  const r = middle(y - 32) + half(y - 32);
  return path("trunk", `M${n(l)} ${y - 32}C${n(l - 36)} ${y - 6} ${n(l - 56)} ${y + 12} ${n(l - 78)} ${y + 20}C${n(l - 94)} ${y + 24} ${n(l - 92)} ${y + 37} ${n(l - 74)} ${y + 37}` +
    `C${n(l - 10)} ${y + 38} ${n(l + 50)} ${y + 22} ${n(l + 104)} ${y + 20}C${n(l + 96)} ${y + 40} ${n(l + 74)} ${y + 54} ${n(l + 52)} ${y + 64}C${n(l + 40)} ${y + 71} ${n(l + 48)} ${y + 82} ${n(l + 64)} ${y + 79}` +
    `C${n(l + 122)} ${y + 70} ${n(l + 160)} ${y + 46} ${n(l + 196)} ${y + 28}C${n(l + 236)} ${y + 30} ${n(l + 256)} ${y + 52} ${n(r - 176)} ${y + 72}C${n(r - 160)} ${y + 82} ${n(r - 142)} ${y + 72} ${n(r - 152)} ${y + 58}` +
    `C${n(r - 160)} ${y + 44} ${n(r - 146)} ${y + 24} ${n(r - 118)} ${y + 22}C${n(r - 60)} ${y + 20} ${n(r - 10)} ${y + 40} ${n(r + 58)} ${y + 42}C${n(r + 78)} ${y + 42} ${n(r + 80)} ${y + 28} ${n(r + 62)} ${y + 24}C${n(r + 48)} ${y + 18} ${n(r + 34)} ${y - 6} ${n(r)} ${y - 32}Z`);
}

/** The branch Tip sits on at a stop, reaching out to the left. */
function seatBranch(stop: number, rnd: () => number): string {
  const seat = SEATS[stop]!;
  const y = -stop * GAP + seat.y + 3;
  const from: Dot = [middle(y) - half(y) * 0.2, y + 34];
  const to: Dot = [seat.x - 74, y - 6];
  const lift = 14 + rnd() * 10;
  const twig = along(from, [seat.x + 40, y + lift], to, 0.42);
  return branch(twig, [twig[0] - 20, twig[1] + 36], [twig[0] - 62, twig[1] + 58], 8, 3) +
    spray(twig[0] - 60, twig[1] + 54, -150, 4, 44, rnd) +
    spray(to[0] + 12, to[1] + 2, -92, 5, 46, rnd) +
    branch(from, [seat.x + 40, y + lift], to, 24 - stop, 6);
}

/** A branch with leaves for the way up. */
function limb(y: number, side: 1 | -1, reach: number, rnd: () => number): string {
  const h = half(y);
  const m = middle(y);
  const from: Dot = [m + side * h * 0.3, y + 30];
  const to: Dot = [m + side * (h + reach), y - 40 - rnd() * 40];
  const bend: Dot = [m + side * (h + reach * 0.45), y + 18];
  const [tx, ty] = along(from, bend, to, 0.62);
  const out: Dot = [tx + side * 26, ty - 66];
  return spray(out[0], out[1] + 6, side * 14, 5, 62, rnd) + branch([tx, ty], [tx + side * 4, ty - 36], out, 7, 3) +
    spray(to[0], to[1] + 6, side * 62, 6, 76, rnd) + branch(from, bend, to, 13 + h * 0.1, 5);
}

const ring = (x: number, y: number, r: number): string => path("bark", `M${n(x - r)} ${n(y)}A${n(r)} ${n(r * 1.35)} 0 1 1 ${n(x + r)} ${n(y)}A${n(r)} ${n(r * 1.35)} 0 1 1 ${n(x - r)} ${n(y)}Z`) +
  path("trunk", `M${n(x - r * 0.62)} ${n(y)}A${n(r * 0.62)} ${n(r * 0.9)} 0 1 1 ${n(x + r * 0.62)} ${n(y)}A${n(r * 0.62)} ${n(r * 0.9)} 0 1 1 ${n(x - r * 0.62)} ${n(y)}Z`);

/** The acorn store in the trunk at the model stop: ten acorns, one for every tenth of the download. */
export const STORE = { x: middle(-2 * GAP - 60), y: -2 * GAP - 6, w: 132, h: 128 } as const;
const HOLLOW = { x: SEATS[1]!.x, y: -GAP + 60, w: 172, h: 196 } as const;

function tree(): string[] {
  const chunks: string[] = [];
  for (let stop = 0; stop < STOPS; stop++) {
    const rnd = random(101 + stop * 7);
    const at = -stop * GAP;
    const last = stop === STOPS - 1;
    const top = last ? TOP - 160 : at - GAP / 2 - 6;
    const bottom = stop === 0 ? GROUND - 30 : at + GAP / 2 + 6;
    const clear = (x: number, y: number): boolean =>
      ![HOLLOW, STORE].some((h) => Math.abs(x - h.x) < h.w / 2 + 14 && y > h.y - h.h - 30 && y < h.y + 40);
    let out = "";
    if (stop === 0) out += ground(rnd);
    if (last) {
      out += spray(middle(top) - 4, top + 26, -4, 9, 118, rnd) + spray(26, TOP - 20, 58, 7, 96, rnd) + spray(-20, TOP - 60, -52, 6, 90, rnd);
    } else {
      // Two limbs between this stop and the next, out of the way of the words.
      out += limb(at - 330, stop % 2 ? 1 : -1, 120 + rnd() * 50, rnd) + limb(at - 610, stop % 2 ? -1 : 1, 110 + rnd() * 60, rnd);
    }
    if (stop > 1 && !last) out += seatBranch(stop, rnd);
    out += trunk(top, bottom, -1, 1, "trunk") + trunk(top, bottom, -1, -0.62, "lit", 3.4);
    if (stop === 0) out += roots();
    out += bark(top, bottom, rnd, clear);
    if (last) out += branch([6, TOP + 128], [-40, TOP + 100], [-196, TOP + 74], 17, 5) + spray(-190, TOP + 76, -78, 5, 56, rnd) + branch([-10, TOP + 190], [50, TOP + 160], [92, TOP + 112], 12, 4) + spray(90, TOP + 116, 40, 5, 48, rnd);
    if (stop % 3 === 0 && !last) out += ring(middle(at - 210) + 18, at - 210, 13);
    if (stop === 1) out += path("lip", hollowPath(HOLLOW.x, HOLLOW.y + 5, HOLLOW.w + 24, HOLLOW.h + 20)) + path("hole", hollowPath(HOLLOW.x, HOLLOW.y, HOLLOW.w, HOLLOW.h));
    if (stop === 2) {
      out += path("lip", hollowPath(STORE.x, STORE.y + 5, STORE.w + 20, STORE.h + 18)) + path("hole", hollowPath(STORE.x, STORE.y, STORE.w, STORE.h));
      const rows = [4, 3, 2, 1];
      rows.forEach((count, row) => {
        for (let i = 0; i < count; i++) {
          const x = STORE.x + (i - (count - 1) / 2) * 27;
          out += `<g class="acorn-store" transform="translate(${n(x)} ${n(STORE.y - 15 - row * 24)}) scale(0.72)">${ACORN}</g>`;
        }
      });
    }
    chunks.push(svg(out, stop));
  }
  return chunks;
}

const ACORN = `<path fill="#D9A066" d="M-13 -3C-13 9 -7 15 0 20C7 15 13 9 13 -3Z"/><path fill="#8A5A3C" d="M-16 -3C-17 -13 -8 -17 0 -17C8 -17 17 -13 16 -3C11 0 -11 0 -16 -3Z"/>`;

/** Leaves that pass close to the camera between two stops, at the edges of the window. */
function near(): string {
  let out = "";
  for (let stop = 0; stop < STOPS - 1; stop++) {
    const rnd = random(301 + stop);
    const y = PACE.near * (-stop * GAP - GAP / 2);
    const right = stop % 2 === 0;
    out += spray(right ? 330 : -900, y, right ? -64 : 58, 6, 250, rnd);
  }
  return svg(out);
}

/** Tip's mitt with its cuff, for whatever is being pointed at or worked on. The cuff keeps it from reading as a heart. */
export const MITT_SVG = `<path class="mitt-hand" d="${SHAPES.mitt}"/><path class="mitt-cuff" d="${SHAPES.cuff}"/>`;
export const MITT_BOX = "-24 -47 56 58";

export function scenery(): { sky: string; wood: string; tree: string; near: string } {
  return { sky: sky(), wood: wood(), tree: tree().join(""), near: near() };
}
