import type { V3 } from "../space.ts";
import { KEYS, SHADERS } from "./skeleton.ts";

/** What a scene does to Tip: the lamps he stands under, and the air between him and the camera. */
export interface Lamps {
  /** For both kinds of shader: KEY_AT, where the main lamp is, in Tip's own space. */
  key: string;
  /** daylight(normal, point, open, sun, wrap), finish(colour, point) and VELVET, how bright the scene is on the edge of plush. */
  light: string;
}

const vec = (v: V3): string => `vec3(${v.map((n) => n.toFixed(4)).join(", ")})`;
export const ENCODE = /* glsl */ `
vec3 encode(vec3 c) {
  c = clamp(c, 0.0, 1.0);
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
}`;
/**
 * The lamps of assets/tip/source/look.py, in Tip's own space. Each strength is power / (pi^2 * distance^2), so a colour
 * comes out as it does there.
 */
export const STUDIO_AT = { key: [-3.6, -5.2, 5.4], fill: [5.2, -4.5, 1.8], rimR: [3.6, 4.6, 4.2], rimL: [-4.2, 4.2, 3.2] } as const satisfies Record<string, V3>;
/** Their light on a surface, as a function of this name. `at`: where each lamp is, and which way is up. */
export const studioLight = (name: string, at: Record<keyof typeof STUDIO_AT | "up", string>): string => /* glsl */ `
const vec3 KEY = vec3(1.0, 0.965, 0.91) * 1.02, FILL = vec3(0.95, 0.97, 1.0) * 0.24, RIM_R = vec3(0.96, 0.98, 1.0) * 1.05, RIM_L = vec3(1.0, 0.93, 0.86) * 0.80;

float facing(vec3 n, vec3 at, vec3 p, float wrap) {
  return max(0.0, (dot(n, normalize(at - p)) + wrap) / (1.0 + wrap));
}
/** Light that arrives at a surface. "open" is how much sky it sees, "sun" how much of the key light. */
vec3 ${name}(vec3 n, vec3 p, float open, float sun, float wrap) {
  vec3 sky = mix(vec3(0.383, 0.376, 0.374), vec3(0.557, 0.566, 0.576), dot(n, ${at.up}) * 0.5 + 0.5) * open * mix(vec3(0.94, 0.97, 1.06), vec3(1.0), open);
  float soft = 0.35 + 0.65 * open;
  return sky + KEY * facing(n, ${at.key}, p, wrap) * sun + (FILL * facing(n, ${at.fill}, p, wrap) + RIM_R * facing(n, ${at.rimR}, p, wrap) + RIM_L * facing(n, ${at.rimL}, p, wrap)) * soft;
}`;

/** The look of the Blender renders in two small programs. */
export const STUDIO: Lamps = { key: `const vec3 KEY_AT = ${vec(STUDIO_AT.key)};\n`, light: /* glsl */ `
const float VELVET = 1.0;${studioLight("daylight", { key: "KEY_AT", fill: vec(STUDIO_AT.fill), rimR: vec(STUDIO_AT.rimR), rimL: vec(STUDIO_AT.rimL), up: "vec3(0.0, 0.0, 1.0)" })}${ENCODE}
vec3 finish(vec3 lit, vec3 p) { return encode(lit); }` };

const SKIN = /* glsl */ `
uniform mat4 view;
uniform vec4 bones[JOINTS * 3];
uniform vec2 keys[${KEYS.length}];
uniform highp sampler2D morphs;
uniform vec4 shaders[${SHADERS}];
in vec3 position, normal;
in vec2 uv;
in vec4 color, mask, joint, weight;
in vec3 info;
in vec2 fur;
out vec3 at, turned, tint;
out vec2 place, light;
out vec4 marks;

vec3 morphed() {
  vec3 p = position;
  if (info.x >= 0.0) {
    int first = int(info.x) * ${KEYS.length}, wide = textureSize(morphs, 0).x;
    for (int k = 0; k < ${KEYS.length}; k++) {
      float amount = info.y > 0.5 ? keys[k].x : keys[k].y;
      if (amount != 0.0) p += amount * texelFetch(morphs, ivec2((first + k) % wide, (first + k) / wide), 0).xyz;
    }
  }
  // A lid slides over the eye instead of cutting through it.
  return fur.y > 0.0 ? normalize(p) * fur.y : p;
}
mat4x3 pose() {
  vec4 a = vec4(0.0), b = vec4(0.0), c = vec4(0.0);
  for (int i = 0; i < 4; i++) {
    int j = int(joint[i]) * 3;
    a += weight[i] * bones[j];
    b += weight[i] * bones[j + 1];
    c += weight[i] * bones[j + 2];
  }
  return mat4x3(a.x, b.x, c.x, a.y, b.y, c.y, a.z, b.z, c.z, a.w, b.w, c.w);
}
/** Normals under a matrix that also stretches. */
vec3 upright(mat4x3 m, vec3 n) {
  return normalize(cross(m[1], m[2]) * n.x + cross(m[2], m[0]) * n.y + cross(m[0], m[1]) * n.z);
}
/** Sky and key light left over beside the head, the body and the mitts, without real shadows. */
vec2 shade(vec3 p, vec3 n, float baked) {
  float open = 1.0, sun = 1.0;
  vec3 toKey = normalize(KEY_AT - p);
  for (int i = 0; i < ${SHADERS}; i++) {
    if (float(i) == info.z) continue;
    vec3 to = shaders[i].xyz - p;
    float r = shaders[i].w, far = max(length(to), r * 0.8);
    float cover = r * r / (far * far);
    open *= 1.0 - 0.88 * cover * clamp(dot(n, to / far) * 0.75 + 0.25, 0.0, 1.0);
    float ahead = dot(to, toKey);
    if (ahead > 0.0) sun *= mix(1.0, smoothstep(0.72, 1.42, length(to - toKey * ahead) / r), 0.90 * smoothstep(0.0, r, ahead));
  }
  return vec2(open * mix(0.38, 1.0, baked), sun * smoothstep(-0.25, 0.45, baked));
}`;

const HEADER = "precision highp float;\nprecision highp int;\n";

export const furVertex = (joints: number, lamps: Lamps): string => `${HEADER}#define JOINTS ${joints}\n${lamps.key}${SKIN}` + /* glsl */ `
in vec4 comb;
uniform float layers, grow, lengthen;
out float height;

void main() {
  vec3 p = morphed();
  mat4x3 m = pose();
  // A lid is lit almost like the flat of the face around it, or a shut eye would stand out like an egg.
  vec3 n = upright(m, fur.y > 0.0 ? normalize(p * vec3(0.4, 1.0, 0.4)) : normal);
  vec3 lean = mat3(m[0], m[1], m[2]) * (comb.xyz * 8.0);
  lean -= n * dot(lean, n);
  height = layers > 0.0 ? float(gl_InstanceID) / layers : 0.0;
  at = m * vec4(p, 1.0);
  light = shade(at, n, color.a);
  at += fur.x * grow * lengthen * (n * height * (1.0 - 0.25 * height) + lean * (height > 0.0 ? pow(height, 1.6) : 0.0));
  turned = n;
  tint = color.rgb;
  marks = mask;
  place = uv;
  gl_Position = view * vec4(at, 1.0);
}`;

export const furFragment = (lamps: Lamps): string => `${HEADER}${lamps.key}${lamps.light}` + /* glsl */ `
uniform sampler2D strands;
uniform vec3 eye;
uniform float coarse;
in vec3 at, turned, tint;
in vec2 place, light;
in vec4 marks;
in float height;
out vec4 result;

const vec3 DARK = vec3(0.0685, 0.0976, 0.2159), CREAM = vec3(1.0, 0.8796, 0.7157) * 0.87, CHEEK = vec3(1.0, 0.4621, 0.3419), FOG = vec3(0.7157, 0.7835, 0.8632);

void main() {
  vec4 strand = texture(strands, place * coarse, -0.7);
  float alpha = 1.0;
  if (height > 0.0) {
    float reach = pow(max(1.0 - height / (0.5 + 0.5 * strand.b), 0.0), 0.55) * 0.66;
    float edge = clamp(fwidth(strand.r), 0.02, 0.5);
    alpha = reach > 0.0 ? 1.0 - smoothstep(reach - edge, reach + edge, strand.r) : 0.0;
    if (alpha < 0.04) discard;
  }
  // Markings are distances. Each strand decides for itself on which side of the line it stands.
  float jag = (strand.g - 0.5) * 0.030;
  float cream = smoothstep(-0.010, 0.010, marks.x + jag);
  vec3 c = mix(tint, DARK, smoothstep(-0.010, 0.010, marks.y + jag));
  c = mix(c, CREAM, cream);
  c = mix(c, CHEEK, clamp(marks.z, 0.0, 1.0));
  c *= (height * mix(0.30, 0.12, cream) + mix(0.85, 0.93, cream)) * (0.92 + 0.16 * strand.b) * (0.88 + 0.24 * strand.a);
  c = mix(vec3(max(c.r, max(c.g, c.b))), c, 0.92);
  vec3 n = normalize(turned), v = normalize(eye - at);
  float edge = 1.0 - abs(dot(n, v));
  c = mix(c, mix(c, FOG, 0.55), pow(edge, 4.0) * 0.34);
  vec3 lit = c * daylight(n, at, light.x, light.y, 0.08) + c * marks.w;
  // Plush catches light along its edge.
  lit += vec3(0.80, 0.88, 1.0) * 0.085 * VELVET * pow(edge, 3.0) * light.x;
  result = vec4(finish(lit, at) * alpha, alpha);
}`;

export const solidVertex = (joints: number, lamps: Lamps): string => `${HEADER}#define JOINTS ${joints}\n${lamps.key}${SKIN}` + /* glsl */ `
out vec3 inEye;

void main() {
  vec3 p = morphed();
  mat4x3 m = pose();
  at = m * vec4(p, 1.0);
  turned = upright(m, normal);
  light = shade(at, turned, color.a);
  tint = color.rgb;
  marks = mask;
  place = uv;
  inEye = position;
  gl_Position = view * vec4(at, 1.0);
}`;

/** Marks of a solid: palm or grain, rib, gloss, and what it is: 0 plain, 1 knitted, 2 iris, 3 highlight. */
export const solidFragment = (lamps: Lamps): string => `${HEADER}${lamps.key}${lamps.light}` + /* glsl */ `
uniform sampler2D knit, iris;
uniform vec3 eye;
uniform float relief;
in vec3 at, turned, tint, inEye;
in vec2 place, light;
in vec4 marks;
out vec4 result;

vec3 stitched(vec3 n, vec2 bump) {
  vec3 dx = dFdx(at), dy = dFdy(at);
  vec2 sx = dFdx(place), sy = dFdy(place);
  vec3 a = cross(dy, n), b = cross(n, dx);
  vec3 t = a * sx.x + b * sy.x, u = -(a * sx.y + b * sy.y);
  float s = inversesqrt(max(max(dot(t, t), dot(u, u)), 1e-12));
  return normalize(n + (t * bump.x + u * bump.y) * s);
}
void main() {
  vec3 n = normalize(turned), v = normalize(eye - at), c = tint;
  if (marks.w > 2.5) { result = vec4(1.0); return; }
  if (marks.w > 1.5) {
    c = texture(iris, place).rgb;
    float shut = smoothstep(1.0, 0.35, inEye.z);
    vec3 lit = c * (daylight(n, at, light.x, light.y, 0.0) * mix(0.72, 1.0, shut) + 0.56);
    float clear = pow(1.0 - pow(abs(dot(n, v)), 0.6), 1.6) * (smoothstep(-0.2, 0.9, n.z) * 0.60 + 0.10);
    result = vec4(finish(mix(lit, vec3(0.62, 0.74, 0.95), clear), at), 1.0);
    return;
  }
  // The mouth is seen from its inside.
  if (dot(n, v) < 0.0) n = -n;
  float sheen = 0.03;
  if (marks.w > 0.5) {
    vec3 wool = texture(knit, place).rgb;
    float palm = smoothstep(-0.004, 0.004, marks.x), seam = 1.0 - smoothstep(0.002, 0.009, abs(marks.x));
    vec3 knitted = mix(c * vec3(0.80, 0.66, 0.62), min(c * 1.12, 1.0), wool.b);
    if (marks.y < 1.0 || c.b > 0.5) {
      knitted = mix(c * vec3(0.80, 0.70, 0.60), mix(c, knitted, 0.35), marks.y);
      n = stitched(n, (wool.rg * 2.0 - 1.0) * 0.30 * relief);
    } else {
      knitted = mix(mix(knitted, vec3(1.0, 0.503, 0.347), palm), vec3(0.745, 0.156, 0.060), seam);
      n = stitched(n, (wool.rg * 2.0 - 1.0) * mix(0.85, 0.12, palm) * relief);
    }
    c = knitted;
    sheen = 0.22;
  }
  float edge = 1.0 - max(0.0, dot(n, v));
  vec3 lit = c * daylight(n, at, light.x, light.y, 0.0) + min(c * 1.15 + 0.1, 1.0) * sheen * pow(edge, 2.5) * light.x;
  vec3 h = normalize(normalize(KEY_AT - at) + v);
  lit += marks.z * (0.9 * pow(max(0.0, dot(n, h)), 90.0) * light.y + 0.10 * pow(edge, 3.0) * smoothstep(-0.2, 0.9, n.z));
  result = vec4(finish(lit, at), 1.0);
}`;

export const groundVertex = `${HEADER}` + /* glsl */ `
uniform mat4 view;
uniform vec4 ground;
in vec3 position;
out vec2 place;
void main() {
  place = position.xy;
  gl_Position = view * vec4(ground.xy + position.xy * ground.z * vec2(1.35, 0.95), 0.0, 1.0);
}`;

export const groundFragment = `${HEADER}` + /* glsl */ `
uniform vec4 ground;
in vec2 place;
out vec4 result;
void main() {
  float r = length(place);
  float alpha = (0.34 * exp(-r * r * 9.0) + 0.16 * exp(-r * r * 3.2)) * ground.w * smoothstep(1.0, 0.7, r);
  result = vec4(vec3(0.133, 0.169, 0.259) * alpha, alpha);
}`;
