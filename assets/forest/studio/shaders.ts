/*
 * The materials of ../paint.py as small programs. World space is Blender's: z is up, the camera looks towards +y.
 * All colours are linear until encode().
 */
const HEAD = /* glsl */ `precision highp float;
precision highp int;
`;

const AIR = /* glsl */ `
uniform vec3 eye;
uniform sampler2D skies;                     // 64 colours from 30 degrees below the horizon to 90 above, one row for each hour
uniform vec2 rows; uniform float between;    // the two hours in play, as rows, and how far from one to the other
uniform vec4 glowAt, glow;                   // direction and tightness, colour and amount
uniform vec3 air;                            // start, reach, most
uniform vec4 side;                           // across the picture, from the middle of the trunk
uniform vec3 mistLeft, mistRight; uniform vec2 mistTop;

vec3 encode(vec3 c) {
  c = clamp(c, 0.0, 1.0);
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
}
vec3 skyAt(vec3 d) {
  float up = (degrees(asin(clamp(d.z, -1.0, 1.0))) + 30.0) / 120.0 * (63.0 / 64.0) + 0.5 / 64.0;
  vec3 c = mix(texture(skies, vec2(up, rows.x)).rgb, texture(skies, vec2(up, rows.y)).rgb, between);
  return mix(c, glow.rgb, pow(max(dot(normalize(d * vec3(1.0, 1.0, 2.1)), glowAt.xyz), 0.0), glowAt.w) * glow.a);
}
/** Everything fades into the sky behind it, and into the morning mist. */
vec3 aired(vec3 c, vec3 p) {
  vec3 d = p - eye;
  float far = length(d), f = (1.0 - exp(-max(far - air.x, 0.0) / air.y)) * air.z;
  float x = dot(p, side.xyz) - side.w + 0.22 * sin(1.3 * p.z);
  float bank = max(smoothstep(mistLeft.x, mistLeft.y, -x) * mistLeft.z, smoothstep(mistRight.x, mistRight.y, x) * mistRight.z);
  bank = max(bank, smoothstep(15.0, 21.0, far) * mistLeft.z);                 // and behind the tree it lies everywhere
  f = 1.0 - (1.0 - f) * (1.0 - bank * (1.0 - smoothstep(mistTop.x, mistTop.y, p.z)));
  return mix(c, skyAt(d / far), f);
}`;

const LIGHT = /* glsl */ `
uniform vec3 sun, sunAt, lamp, lampAt, under, over;
uniform vec3 lightMost;
uniform sampler2D moss;                      // r: distance to a strand, g: its number, b: soft noise

/** A bump turns part of a baked light away from its lamp or towards it. */
float turn(vec3 n, vec3 bent, vec3 l) { return clamp((max(dot(bent, l), 0.0) + 0.15) / (max(dot(n, l), 0.0) + 0.15), 0.0, 2.2); }
/** baked: sun, lamp and sky as stored. n: the normal they were baked with. bent: the normal with its bumps. */
vec3 daylight(vec3 baked, vec3 n, vec3 bent, vec3 p) {
  vec3 l = baked * baked * lightMost;
  return sun * l.x * turn(n, bent, sunAt) + lamp * l.y * turn(n, bent, normalize(lampAt - p)) + mix(under, over, 0.5 + bent.z / 3.0) * l.z;
}
/** Felt, moss and bark carry a thin velvet over their colour. On dark things it is a good part of what one sees. */
vec3 sheen(vec3 lit, vec3 n, vec3 p, vec3 tone, float weight) {
  return lit * tone * weight * (0.12 + 0.50 * pow(max(1.0 - abs(dot(n, normalize(eye - p))), 0.0), 3.0));
}
float noise(vec2 q, float scale) { return texture(moss, q * scale * 0.125).b; }   // scale: as Blender's noise, in steps per unit
/** The plane that a piece of ground or moss faces most. */
vec2 flat_(vec3 p, vec3 n) { vec3 a = abs(n); return a.z > 0.6 ? p.xy : a.y > a.x ? p.xz : p.yz; }
/** A bump from a height, h in units. */
vec3 raised(vec3 n, vec3 p, float h) {
  vec3 dx = dFdx(p), dy = dFdy(p), a = cross(dy, n), b = cross(n, dx);
  float det = dot(dx, a);
  vec3 s = sign(det) * (dFdx(h) * a + dFdy(h) * b) / max(abs(det), 1e-9);
  return normalize(n - s * min(1.0, 0.8 / max(length(s), 1e-6)));          // the step from one leaf to the next is no cliff
}`;

const PLAIN_VERTEX = /* glsl */ `
uniform mat4 view;
in vec3 position, normal;
out vec3 at, turned;
`;

export const skyVertex = `${HEAD}
in vec3 position;
uniform mat4 unview;
out vec3 to;
void main() {
  vec4 p = unview * vec4(position.xy, 1.0, 1.0);
  to = p.xyz / p.w;
  gl_Position = vec4(position.xy, 1.0, 1.0);
}`;
export const skyFragment = `${HEAD}${AIR}
in vec3 to;
out vec4 result;
void main() {
  // A grain of half a step, so that the evening has no bands
  float grain = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5;
  result = vec4(encode(skyAt(normalize(to - eye))) + grain / 255.0, 1.0);
}`;

// ------------------------------------------------------------------ bark, near and far
export const barkVertex = `${HEAD}${PLAIN_VERTEX}
in vec2 uv, uv1, along;
in vec4 marks;
out vec2 place, bough;
centroid out vec2 lightAt;                    // or the edge of the trunk borrows light from another piece of the map
out vec4 mark;
void main() {
  at = position; turned = normal; place = uv; lightAt = uv1; bough = along; mark = marks;
  gl_Position = view * vec4(position, 1.0);
}`;
const WOOD = /* glsl */ `
uniform sampler2D bark, barkTint;
const vec3 CRACK = vec3(0.0331, 0.0273, 0.0630), PLATE_A = vec3(0.1470, 0.1144, 0.1470), PLATE_B = vec3(0.2307, 0.1714, 0.1590), EDGE = vec3(0.4621, 0.3613, 0.3050);
const vec3 COOL = vec3(0.0865, 0.1022, 0.2016), FIBRE = vec3(0.0437, 0.0369, 0.0802);
const vec3 MOSS_LOW = vec3(0.0232, 0.0612, 0.0887), MOSS = vec3(0.0561, 0.1878, 0.1946);

/** h: height, tint: plate, fibre and fine noise, q: units along the bark. Returns the colour, and how mossy it is. */
vec4 wood(float h, vec3 tint, vec2 q, float mossy) {
  float big = noise(q, 0.55), mid = noise(q, 6.0);
  vec3 c = mix(CRACK, mix(PLATE_A, PLATE_B, tint.r), smoothstep(0.02, 0.72, h));
  c = mix(c, EDGE, smoothstep(0.62, 0.98, h) * 0.55);
  c = mix(c, COOL, smoothstep(0.46, 0.76, big) * 0.40);
  c = mix(c, FIBRE, tint.g * 0.22);
  float m = smoothstep(0.34, 0.62, mossy + (mid - 0.5) * 1.3);
  return vec4(mix(c, mix(mix(MOSS_LOW, MOSS, 0.65), MOSS, smoothstep(0.20, 0.80, mid)), m * 0.92), m);
}`;
export const barkFragment = `${HEAD}${AIR}${LIGHT}${WOOD}
uniform sampler2D lightMap;
uniform vec4 barkSize;                       // width of the tile, its height, the most slope, relief
in vec3 at, turned;
in vec2 place, bough;
centroid in vec2 lightAt;
in vec4 mark;                                // how much of the bough shows, dark, calm, moss
out vec4 result;

/** The slopes of a tile, turned the way its coordinates run on this surface. */
vec3 slope(vec3 n, vec2 uv, vec2 s, vec3 dx, vec3 dy) {
  vec2 sx = dFdx(uv), sy = dFdy(uv);
  vec3 a = cross(dy, n), b = cross(n, dx), t = a * sx.x + b * sy.x, u = a * sx.y + b * sy.y;
  float d = sign(dot(dx, a));
  return d * (normalize(t + 1e-9) * s.x + normalize(u + 1e-9) * s.y);
}
void main() {
  vec3 n = normalize(turned), dx = dFdx(at), dy = dFdy(at);
  float w = smoothstep(0.15, 0.85, mark.x);
  vec3 a = texture(bark, place).rgb, b = texture(bark, bough).rgb, tint = mix(texture(barkTint, place).rgb, texture(barkTint, bough).rgb, w);
  float calm = mark.z * 0.95, h = mix(mix(a.b, b.b, w), 0.66, calm);
  vec4 c = wood(h, tint, mix(place, bough, step(0.5, w)) * barkSize.xy, mark.w);
  vec3 s = slope(n, place, a.rg * 2.0 - 1.0, dx, dy) * (1.0 - w) + slope(n, bough, b.rg * 2.0 - 1.0, dx, dy) * w;
  s *= barkSize.z * 0.75 * (1.0 - calm) * mix(1.0, 0.35, c.a);
  vec3 bent = normalize(n - s * min(1.0, 1.3 / max(length(s), 1e-6)));
  float dark = smoothstep(0.02, 0.30, mark.y);
  vec3 lit = daylight(texture(lightMap, lightAt).rgb, n, bent, at);
  lit = mix(c.rgb, vec3(0.0012, 0.0014, 0.0026), dark) * lit + sheen(lit, n, at, vec3(0.86, 0.88, 1.0), 0.30 * (1.0 - dark));
  // The hollow is black, like the notch, whatever the air does.
  result = vec4(encode(mix(aired(lit, at), vec3(0.0010, 0.0012, 0.0022), smoothstep(0.35, 0.85, mark.y))), 1.0);
}`;

export const farVertex = `${HEAD}${PLAIN_VERTEX}
in vec2 uv;
in vec4 marks, light;
out vec2 place;
out vec3 baked;
out float mossy;
void main() {
  at = position; turned = normal; place = uv; baked = light.rgb; mossy = marks.w;
  gl_Position = view * vec4(position, 1.0);
}`;
export const farFragment = `${HEAD}${AIR}${LIGHT}${WOOD}
uniform vec4 barkSize;
in vec3 at, turned, baked;
in vec2 place;
in float mossy;
out vec4 result;
void main() {
  vec3 n = normalize(turned), lit = daylight(baked, n, n, at);
  lit = wood(texture(bark, place).b, texture(barkTint, place).rgb, place * barkSize.xy, mossy).rgb * lit + sheen(lit, n, at, vec3(0.86, 0.88, 1.0), 0.30);
  result = vec4(encode(aired(lit, at)), 1.0);
}`;

// ------------------------------------------------------------------ ground and moss
export const groundVertex = `${HEAD}${PLAIN_VERTEX}
in vec2 uv1;
in vec4 marks;
centroid out vec2 lightAt;
out float mossy;
void main() {
  at = position; turned = normal; lightAt = uv1; mossy = marks.w;
  gl_Position = view * vec4(position, 1.0);
}`;
const SOIL = /* glsl */ `
uniform float dew;
const vec3 LOW = vec3(0.0232, 0.0612, 0.0887), HIGH_ = vec3(0.0561, 0.1878, 0.1946), BLUE = vec3(0.0595, 0.1274, 0.2159), TIP = vec3(0.3663, 0.5520, 0.4233);
const vec3 EARTH = vec3(0.0685, 0.0685, 0.0802), DAMP = vec3(0.0284, 0.0685, 0.0844), DEW = vec3(0.5029, 0.6308, 0.6514);
vec3 green(float big, float mid) { return mix(mix(mix(LOW, HIGH_, 0.55), HIGH_, smoothstep(0.20, 0.80, mid)), BLUE, smoothstep(0.40, 0.75, big) * 0.7); }
/** The forest floor: moss, earth where it is bare, and dew in the morning. */
vec3 floor_(float big, float mid, float mossy) {
  vec3 c = mix(green(big, mid), mix(EARTH, DAMP, smoothstep(0.35, 0.65, big)), 1.0 - smoothstep(0.30, 0.62, mossy + (mid - 0.5) * 0.7));
  return mix(c * vec3(0.62, 0.86, 0.74), DEW, dew);
}`;
export const groundFragment = `${HEAD}${AIR}${LIGHT}${SOIL}
uniform sampler2D lightMap;
in vec3 at, turned;
centroid in vec2 lightAt;
in float mossy;
out vec4 result;
void main() {
  float mid = noise(at.xy, 6.0), fine = noise(at.xy, 30.0);
  vec3 n = normalize(turned), bent = raised(n, at, 0.035 * (mid + 0.5 * fine));
  vec3 lit = daylight(texture(lightMap, lightAt).rgb, n, bent, at);
  lit = floor_(noise(at.xy, 1.1), mid, mossy) * lit + sheen(lit, n, at, vec3(0.80, 0.95, 0.90), 0.3);
  result = vec4(encode(aired(lit, at)), 1.0);
}`;
/** Five layers over the skin, one instance each, as with Tip's fur. */
export const mossVertex = `${HEAD}${PLAIN_VERTEX}
in vec2 uv1;
in vec4 fur;
uniform float mossLong, layers;
centroid out vec2 lightAt;
out vec3 much;
void main() {
  float h = float(gl_InstanceID + 1) / layers, reach = fur.y * mossLong;
  at = position + normal * reach * smoothstep(0.02, 0.85, fur.x) * h - vec3(0.0, 0.0, 0.30 * reach * h * h * fur.x);
  turned = normal; lightAt = uv1; much = vec3(fur.x, h, fur.z);
  gl_Position = view * vec4(at, 1.0);
}`;
export const mossFragment = `${HEAD}${AIR}${LIGHT}${SOIL}
uniform sampler2D lightMap;
uniform float ground;
in vec3 at, turned, much;
centroid in vec2 lightAt;
out vec4 result;
void main() {
  vec3 n = normalize(turned);
  vec2 q = flat_(at, n);
  float mid = noise(q, 6.0), h = much.y;
  vec4 strand = texture(moss, q * 0.75, -0.5);
  float reach = pow(max(1.0 - h / (strand.g * 0.5 + 0.5), 0.0), 0.6) * 0.62 * smoothstep(0.0, 0.45, much.x + (mid - 0.5) * 0.5);
  float edge = max(fwidth(strand.r), 0.02), alpha = reach > 0.0 ? smoothstep(edge, -edge, strand.r - reach) : 0.0;
  if (alpha < 0.05) discard;
  float big = noise(q, 1.1);
  vec3 c = ground > 0.5 ? floor_(big, mid, much.z) : green(big, mid);
  c = mix(c * vec3(0.55, 0.60, 0.70), mix(c, TIP, 0.24), h);
  // The strands stand in each other's light.
  vec3 lit = daylight(texture(lightMap, lightAt).rgb, n, n, at) * (ground > 0.5 ? mix(0.70, 0.98, h) : mix(0.42, 0.62, h));
  lit = c * lit + sheen(lit, n, at, vec3(0.80, 0.95, 0.90), 0.22);
  result = vec4(encode(aired(lit, at)), alpha);
}`;

// ------------------------------------------------------------------ leaves
export const cardVertex = `${HEAD}${PLAIN_VERTEX}
in vec2 uv;
in vec4 color, light;
out vec2 place;
out vec4 tint;
out vec3 baked;
void main() {
  at = position; turned = normal; place = uv; tint = color; baked = light.rgb;
  gl_Position = view * vec4(position, 1.0);
}`;
/** A cushion of leaves: the light sees the cushion, not the card. */
export const cardFragment = `${HEAD}${AIR}${LIGHT}
uniform sampler2D rosette;                   // r: form, g: a number for every leaf, b: outline
in vec3 at, turned, baked;
in vec2 place;
in vec4 tint;
out vec4 result;
void main() {
  vec3 leaf = texture(rosette, place).rgb;
  float alpha = clamp((leaf.b - 0.5) / max(fwidth(leaf.b), 1e-4) + 0.5, 0.0, 1.0);
  if (alpha < 0.05) discard;
  float form = leaf.r, low = tint.a;
  vec3 c = mix(tint.rgb, mix(tint.rgb, vec3(0.1144, 0.2747, 0.3813), 0.45), leaf.g * 0.55);
  c = mix(c * vec3(0.26, 0.32, 0.48), c, smoothstep(0.25, 0.95, form));
  c = mix(c, vec3(0.3325, 0.5972, 0.4452), smoothstep(0.55, 1.0, form) * (1.0 - smoothstep(0.0, 0.60, low)) * 0.55);
  c = mix(c, c * vec3(0.24, 0.30, 0.50), smoothstep(0.30, 1.0, low) * 0.80);
  vec3 n = normalize(turned), bent = raised(n, at, form * 0.066), lit = daylight(baked, n, bent, at);
  lit = c * lit + sheen(lit, n, at, vec3(0.90, 0.95, 0.95), 0.32);
  result = vec4(encode(aired(lit, at)), alpha);
}`;
export const insideVertex = `${HEAD}${PLAIN_VERTEX}
in vec4 light;
out vec3 baked;
void main() {
  at = position; turned = normal; baked = light.rgb;
  gl_Position = view * vec4(position, 1.0);
}`;
/** The dark behind the cards. */
export const insideFragment = `${HEAD}${AIR}${LIGHT}
in vec3 at, turned, baked;
out vec4 result;
void main() {
  vec3 n = normalize(turned);
  result = vec4(encode(aired(vec3(0.0130, 0.0545, 0.0723) * daylight(baked, n, n, at) + vec3(0.0036, 0.0148, 0.0214), at)), 1.0);
}`;
export const leafVertex = `${HEAD}${PLAIN_VERTEX}
in vec2 uv;
in vec3 translation, scale;
in vec4 rotation, tint, light;
out vec2 place;
out vec3 colour, baked;
vec3 spin(vec3 v) { return v + 2.0 * cross(rotation.xyz, cross(rotation.xyz, v) + rotation.w * v); }
void main() {
  at = translation + spin(position * scale); turned = spin(normal / scale); place = uv; colour = tint.rgb; baked = light.rgb;
  gl_Position = view * vec4(at, 1.0);
}`;
export const leafFragment = `${HEAD}${AIR}${LIGHT}
in vec3 at, turned, colour, baked;
in vec2 place;                               // along the leaf, and out from its middle
out vec4 result;
void main() {
  vec3 n = normalize(turned), c = mix(colour * vec3(0.62, 0.66, 0.78), colour, smoothstep(-0.1, 1.1, place.x));
  float inner = (1.0 - smoothstep(0.16, 0.40, place.y)) * smoothstep(0.08, 0.22, place.x) * (1.0 - smoothstep(0.62, 0.80, place.x));
  c = mix(c, c * vec3(0.40, 0.44, 0.62), inner * 0.42);
  vec3 lit = daylight(baked, n, n, at);
  lit = c * lit + sheen(lit, n, at, vec3(0.86, 0.95, 0.95), 0.14);
  result = vec4(encode(aired(lit, at)), 1.0);
}`;
/** Acorns, mushrooms and stones. */
export const smallVertex = `${HEAD}${PLAIN_VERTEX}
in vec4 color, light;
out vec4 tint;
out vec3 baked;
void main() {
  at = position; turned = normal; tint = color; baked = light.rgb;
  gl_Position = view * vec4(position, 1.0);
}`;
export const smallFragment = `${HEAD}${AIR}${LIGHT}
in vec3 at, turned, baked;
in vec4 tint;
out vec4 result;
void main() {
  vec3 n = normalize(turned), lit = daylight(baked, n, n, at), l = normalize(normalize(lampAt - at) + normalize(eye - at));
  lit = tint.rgb * lit + lamp * baked.y * baked.y * lightMost.y * pow(max(dot(n, l), 0.0), 24.0) * 0.10 * tint.a;
  result = vec4(encode(aired(lit, at)), 1.0);
}`;
