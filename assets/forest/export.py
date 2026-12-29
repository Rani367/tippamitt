"""Bakes the light and writes what the app draws: ../forest/export. Started by build.py:

    blender --background --factory-startup --threads 4 --python build.py -- export          (all of it, about 20 minutes)
    ... -- export quick          (small bakes, to try things)
    ... -- export keep           (the light of the last bake, for the same scene)

README.md describes every file. The light of each place is three numbers, without colour: sun, lamp and sky.
"""
import json, math, os, struct, subprocess, sys, tempfile, time
import bpy
import numpy as np
from mathutils import Matrix
from mathutils.kdtree import KDTree
import build, look, paint, yonder
from glb import Glb
from hours import HOURS
from shapes import A, M, grid_faces, join, lin, sstep, to_object, unit
from wood import BARK, RELIEF, TILE, UP, axis, girth
from leaves import leaf, spray_map

HERE = os.path.dirname(os.path.abspath(__file__)); OUT = os.path.join(HERE, 'export'); STOPS = build.STOPS
NAMES = ('start', 'stays', 'model', 'permissions', 'hello', 'try', 'home')
EDGES = [(a.z + b.z) / 2 for a, b in zip(STOPS, STOPS[1:])]                          # the scene is cut half way between two stops
KEY, FILL = 260., 40.                                    # watts of the two lamps in the bake

def tris(m): return np.vstack([m.Q[:, [0, 1, 2]], m.Q[:, [0, 2, 3]], m.T])
def share(z):
    """How much each stop has a say in the light at a height: they hand over within one unit."""
    k = np.array([sstep(e - .9, e + .9, z) for e in EDGES]); k = np.concatenate([np.ones((1, *z.shape)), k, np.zeros((1, *z.shape))]); return k[:-1] - k[1:]

# ------------------------------------------------------------------ what the camera can see
def cameras():
    out = []
    for i in np.arange(0, 6.01, .5):
        a, b, t = STOPS[int(i)], STOPS[min(int(i) + 1, 6)], i % 1; mid = lambda k: getattr(a, k) * (1 - t) + getattr(b, k) * t
        s = build.Stop(0, '', mid('az'), 0, 0, mid('tall'), mid('feet'), mid('z'), mid('tree'))
        for w, h in ((1200, 1000), (1500, 1000), (2000, 1000), (2600, 1000)): out.append((s.z, build.camera(s, w, h, pitch=2.)))
    return out

def seen(V, T):
    """Triangles that never turn their face to the camera are left out. A margin stays, for a camera that moves a little."""
    c = V[T].mean(1); n = unit(np.cross(V[T[:, 1]] - V[T[:, 0]], V[T[:, 2]] - V[T[:, 0]])); ok = np.zeros(len(T), bool)
    for z, at in cameras(): ok |= ((unit(at - c) * n).sum(1) > -.12) & (np.abs(c[:, 2] - z) < 11)
    return ok

# ------------------------------------------------------------------ a place for every piece of bark in the light map
def unwrap(V, T, chart, size, margin):
    """Light coordinates for every corner. Pieces are cut where the charts meet, and packed by Blender."""
    _, first, weld = np.unique(np.round(V, 4), axis=0, return_index=True, return_inverse=True); W = V[first]; F = weld.ravel()[T]; me = bpy.data.meshes.new('light'); me.from_pydata(W.tolist(), [], F.tolist()); o = bpy.data.objects.new('light', me); bpy.context.scene.collection.objects.link(o)
    assert len(me.polygons) == len(T); E = np.empty(2 * len(me.edges), int); me.edges.foreach_get('vertices', E); key = lambda e: np.sort(e, 1) @ A(len(W), 1).astype(int); order = np.argsort(key(E.reshape(-1, 2))); sort = key(E.reshape(-1, 2))[order]
    three = np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]]); who = order[np.minimum(np.searchsorted(sort, key(three)), len(sort) - 1)]; c = np.tile(chart, 3); lo = np.full(len(sort), 1 << 30); hi = np.full(len(sort), -1); np.minimum.at(lo, who, c); np.maximum.at(hi, who, c); me.edges.foreach_set('use_seam', lo != hi)
    me.uv_layers.new(name='light'); bpy.context.view_layer.objects.active = o; [x.select_set(False) for x in bpy.context.selected_objects]; o.select_set(True); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.unwrap(method='ANGLE_BASED', fill_holes=False, correct_aspect=False, margin=.001); bpy.ops.uv.select_all(action='SELECT'); bpy.ops.uv.average_islands_scale(); bpy.ops.uv.pack_islands(rotate=True, margin_method='FRACTION', margin=margin / size, shape_method='CONCAVE'); bpy.ops.object.mode_set(mode='OBJECT')
    uv = np.empty(6 * len(T), np.float32); o.data.uv_layers['light'].data.foreach_get('uv', uv); uv = uv.reshape(-1, 3, 2).astype(float); bpy.data.objects.remove(o); d1, d2 = uv[:, 1] - uv[:, 0], uv[:, 2] - uv[:, 0]; a = np.abs(d1[:, 0] * d2[:, 1] - d1[:, 1] * d2[:, 0]).sum() / 2; print(f'light map: {a:.0%} used, {size * math.sqrt(a / (np.linalg.norm(np.cross(V[T[:, 1]] - V[T[:, 0]], V[T[:, 2]] - V[T[:, 0]]), axis=1).sum() / 2)):.0f} pixels a unit', flush=True); return uv

def sound(V, T):
    """No triangle that is only a line, and none twice."""
    _, weld = np.unique(np.round(V, 4), axis=0, return_inverse=True); F = np.sort(weld.ravel()[T], 1); ok = (F[:, 0] != F[:, 1]) & (F[:, 1] != F[:, 2]); first = np.zeros(len(T), bool); first[np.unique(F, axis=0, return_index=True)[1]] = True; print('no place in the light map:', (~(ok & first)).sum()); return ok & first

def smooth_charts(V, T, chart, rounds=6):
    """A triangle takes the chart most of its neighbours have, so that no crumbs are cut out."""
    _, weld = np.unique(np.round(V, 4), axis=0, return_inverse=True); F = weld.ravel()[T]; n = F.max() + 1
    for _ in range(rounds):
        ids, c = np.unique(chart, return_inverse=True); vote = np.zeros((n, len(ids)), np.float32); np.add.at(vote, (F.ravel(), np.repeat(c, 3)), 1); chart = ids[(vote[F] / np.maximum(vote[F].sum(2, keepdims=True), 1)).sum(1).argmax(1)]
    return chart

# ------------------------------------------------------------------ baking
class Light:
    """Turns single lights on and bakes what arrives, before any colour."""
    def __init__(s, size, rays): s.size, s.rays = size, rays; s.sc = bpy.context.scene; r = s.sc.render; r.engine = 'CYCLES'; c = s.sc.cycles; c.device = 'CPU'; c.max_bounces = c.diffuse_bounces = 3; c.glossy_bounces = c.transmission_bounces = 0; c.transparent_max_bounces = 24; c.use_adaptive_sampling = False; c.use_denoising = False; b = r.bake; b.use_pass_direct = b.use_pass_indirect = True; b.use_pass_color = False; b.margin = 6; b.use_clear = True; b.margin_type = 'EXTEND'
    def only(s, what, i=0):
        m, st = HOURS[NAMES[i]], STOPS[i]; sun = paint.hour(m, st.seat, st.right, st.back, st.trunk); build.leaves_above(st.seat, sun, m.get('shade') if what == 'sun' else None, st.right, st.back)
        paint.SKY['under'].default_value = paint.SKY['over'].default_value = (1, 1, 1, 1); paint.SKY['soft'].default_value = float(what == 'sky')
        for n, o in paint.LAMPS.items(): o.data.color = (1, 1, 1); o.data.energy = {'sun': math.pi if what == 'sun' else 0., 'key': KEY if what == 'lamp' else 0., 'fill': FILL * .84 if what == 'lamp' else 0.}.get(n, 0.); o.hide_render = o.data.energy == 0
        s.sc.cycles.samples = s.rays[what]
    def bake(s, o, how='DIFFUSE', image=None):
        [x.select_set(False) for x in bpy.context.selected_objects]; o.select_set(True); bpy.context.view_layer.objects.active = o; t = time.time()
        if image:
            for mat in {x.material for x in o.material_slots}: nd = mat.node_tree.nodes.get('into') or mat.node_tree.nodes.new('ShaderNodeTexImage'); nd.name = 'into'; nd.image = image; mat.node_tree.nodes.active = nd
        bpy.ops.object.bake(type=how, target='IMAGE_TEXTURES' if image else 'VERTEX_COLORS', **({} if how != 'DIFFUSE' else dict(pass_filter={'DIRECT', 'INDIRECT'}))); print(f'  {o.name} {how.lower()} {time.time() - t:.0f} s', flush=True)
        if image: b = np.empty(image.size[0] * image.size[1] * 4, np.float32); image.pixels.foreach_get(b); return b.reshape(image.size[1], image.size[0], 4)[..., :3].copy()
        a = o.data.color_attributes['light']; b = np.empty(4 * len(a.data), np.float32); a.data.foreach_get('color', b); li = np.empty(len(o.data.loops), int); o.data.loops.foreach_get('vertex_index', li); r = np.zeros((len(o.data.vertices), 3)); r[li] = b.reshape(-1, 4)[:, :3]; return r

def plain(name, spray=None, colour=None):
    """What is baked: matte, with a soft normal of its own for foliage and the leaf cut out for everything but the place itself."""
    t = paint.Paint(name); c = colour or t.attr('base', True); n = t.attr('soft', True) if spray else None; sh = t.n('ShaderNodeBsdfDiffuse', {'Color': c if isinstance(c, bpy.types.NodeSocket) else (*c, 1), **({'Normal': n} if n else {})})
    if spray:
        line = t.split(t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=spray))[2]; a = t.m('MAXIMUM', t.m('GREATER_THAN', line, .5), t.m('MAXIMUM', t.m('SUBTRACT', 1., t.attr('card')), t.n('ShaderNodeLightPath', out='Is Camera Ray'))); sh = t.n('ShaderNodeMixShader', {0: a, 1: t.n('ShaderNodeBsdfTransparent'), 2: sh})
    return t.done(sh)

def o_z(o):
    """The height of every triangle."""
    V = np.empty(3 * len(o.data.vertices)); o.data.vertices.foreach_get('co', V); T = np.empty(len(o.data.loops), int); o.data.loops.foreach_get('vertex_index', T); return V.reshape(-1, 3)[T.reshape(-1, 3), 2].mean(1)

def light_map(light, o, size, stops, uv=None):
    """Sun, lamp and sky of one object in one picture. Each stop lights its own stretch of the tree."""
    im = bpy.data.images.new('bake ' + o.name, size, size, float_buffer=True, is_data=True); light.sc.cycles.samples = 1; at = light.bake(o, 'POSITION', im); w = share(at[..., 2]); out = np.zeros((size, size, 3)); on = None
    for i in stops:
        if uv is not None: far_off = share(o_z(o))[i][:, None, None] <= 0; o.data.uv_layers['light'].data.foreach_set('uv', np.where(far_off, -1., uv).ravel())          # only the stretch that this stop lights
        for k, what in enumerate(('sun', 'lamp')): light.only(what, i); out[..., k] += light.bake(o, 'DIFFUSE', im).mean(-1) * w[i]
    if uv is not None: o.data.uv_layers['light'].data.foreach_set('uv', uv.ravel())
    light.only('sky'); out[..., 2] = light.bake(o, 'DIFFUSE', im).mean(-1); bpy.data.images.remove(im); return out

def light_points(light, objects, V):
    """The same for every vertex of several objects."""
    out = [np.zeros((len(v), 3)) for v in V]; W = [share(v[:, 2]) for v in V]
    for i in range(7):
        for k, what in enumerate(('sun', 'lamp')):
            light.only(what, i)
            for o, r, w in zip(objects, out, W):
                if w[i].max() > 0: r[:, k] += light.bake(o).mean(-1) * w[i]
    light.only('sky')
    for o, r in zip(objects, out): r[:, 2] = light.bake(o).mean(-1)
    return out

def spread(a, low=.05, steps=6):
    """Bark that lies in the ground is black in the bake, but its moss looks out. It takes the light of the nearest place that has some."""
    on = (a.sum(-1) > low).astype(np.float32); P = [(a * on[..., None], on)]
    for _ in range(steps): v, w = P[-1]; h = v.shape[0] // 2; P.append((v.reshape(h, 2, h, 2, 3).sum((1, 3)), w.reshape(h, 2, h, 2).sum((1, 3))))
    v, w = P[-1]; up = v / np.maximum(w, 1e-6)[..., None]
    for v, w in P[-2::-1]: up = np.repeat(np.repeat(up, 2, 0), 2, 1); k = np.minimum(w, 1)[..., None]; up = np.where(w[..., None] > 0, v / np.maximum(w, 1e-6)[..., None], up) * k + up * (1 - k)
    return np.where(on[..., None] > 0, a, up)

def quiet(a, on, rounds=2):
    """Takes the grain out of a bake without letting the empty parts in."""
    on = on.astype(float)
    for _ in range(rounds):
        s, n = 0, 0
        for dy, dx, k in [(0, 0, 4), (0, 1, 2), (0, -1, 2), (1, 0, 2), (-1, 0, 2), (1, 1, 1), (1, -1, 1), (-1, 1, 1), (-1, -1, 1)]: m = np.roll(on, (dy, dx), (0, 1)) * k; s = s + np.roll(a, (dy, dx), (0, 1)) * m[..., None]; n = n + m
        a = np.where(n[..., None] > 0, s / np.maximum(n, 1e-6)[..., None], a)
    return a

# ------------------------------------------------------------------ files
def webp(name, px, *how):
    """px as it is stored, 0 to 1, first row at v = 0."""
    h, w = px.shape[:2]; raw = np.round(np.clip(px, 0, 1) * 255).astype(np.uint8); ppm = os.path.join(tempfile.gettempdir(), f'forest-{os.getpid()}.ppm'); open(ppm, 'wb').write(b'P6\n%d %d\n255\n' % (w, h) + raw.tobytes()); path = os.path.join(OUT, name)
    subprocess.run(['cwebp', '-quiet', '-metadata', 'none', '-m', '6', *how, ppm, '-o', path], check=True); os.remove(ppm); print(f'{name:20}{os.path.getsize(path) / 1024:8.0f} KB', flush=True)

def periodic_noise(N, cells, octaves, seed):
    """Tiling Perlin noise with the range of Blender's: about .3 to .7 around .5."""
    r = np.random.default_rng(seed); y, x = (np.mgrid[0:N, 0:N] + .5) / N; s, amp, top = np.zeros((N, N)), 1., 0.
    for o in range(octaves):
        n = cells << o; g = r.uniform(0, 6.283, (n, n)); g = np.stack([np.cos(g), np.sin(g)], -1); X, Y = x * n, y * n; i, j = np.floor(X).astype(int), np.floor(Y).astype(int); a, b = X - i, Y - j; f = lambda t: t * t * t * (t * (t * 6 - 15) + 10); d = lambda di, dj: (g[(j + dj) % n, (i + di) % n] * np.stack([a - di, b - dj], -1)).sum(-1)
        s += amp * ((d(0, 0) * (1 - f(a)) + d(1, 0) * f(a)) * (1 - f(b)) + (d(0, 1) * (1 - f(a)) + d(1, 1) * f(a)) * f(b)); top += amp; amp *= .5
    return s / top * .982 * .5 * 1.25 + .5

def strand_map(N=512, cells=40):
    """Moss. R: distance to the nearest strand, in cells. G: a number of its own for every strand. B: soft noise."""
    r = np.random.default_rng(23); y, x = (np.mgrid[0:N, 0:N] + .5) / N * cells; i, j = np.floor(x).astype(int), np.floor(y).astype(int); P = r.uniform(.08, .92, (cells, cells, 2)); R = r.uniform(size=(cells, cells)); d, who = np.full((N, N), 9.), np.zeros((N, N))
    for dj in (-1, 0, 1):
        for di in (-1, 0, 1): a, b = (i + di) % cells, (j + dj) % cells; e = np.hypot(i + di + P[b, a, 0] - x, j + dj + P[b, a, 1] - y); who = np.where(e < d, R[b, a], who); d = np.minimum(d, e)
    return np.stack([np.clip(d, 0, 1), who, periodic_noise(N, 8, 4, 5)], -1)

def bark_maps():
    """Slopes of the bark, its height, and what gives it colour."""
    h = BARK[..., 0]; N = len(h); du = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * N / 2 / TILE * RELIEF; dv = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * N / 2 / (2 * TILE) * RELIEF; print('bark slopes', np.percentile(np.abs(du), [50, 95, 99.5]), np.percentile(np.abs(dv), [50, 95, 99.5])); return np.stack([du / SLOPE * .5 + .5, dv / SLOPE * .5 + .5, h], -1), np.stack([BARK[..., 1], BARK[..., 2], periodic_noise(N, 40, 3, 9)], -1)
SLOPE = 2.5                                             # a slope of 2.5 is stored as 1

class Book(Glb):
    """A glTF file with short numbers."""
    def __init__(s): super().__init__(); s.doc.update(asset=dict(version='2.0', generator='Tippamitt, assets/forest'), extensionsUsed=['KHR_mesh_quantization', 'EXT_mesh_gpu_instancing'], extensionsRequired=['KHR_mesh_quantization', 'EXT_mesh_gpu_instancing'], meshes=[], nodes=[])
    def put(s, a, kind='f', target=34962):
        a = np.asarray(a, float); a = a[:, None] if a.ndim == 1 else a; n, d = a.shape
        if kind == 'f': return s.accessor(a.astype(np.float32), target, bounds=True)
        t, top, code = {'n': (np.int8, 127, 5120), 'b': (np.uint8, 255, 5121), 's': (np.uint16, 65535, 5123)}[kind]; q = np.round(np.clip(a, -1 if kind == 'n' else 0, 1) * top).astype(t); wide = -(-d * q.itemsize // 4) * 4 // q.itemsize; p = np.zeros((n, wide), t); p[:, :d] = q
        s.doc['accessors'].append(dict(bufferView=s.view(p.tobytes(), target=target, byteStride=wide * q.itemsize), componentType=code, normalized=True, count=n, type={2: 'VEC2', 3: 'VEC3', 4: 'VEC4'}[d])); return len(s.doc['accessors']) - 1
    def mesh(s, name, at, T):
        s.doc['meshes'].append(dict(name=name, primitives=[dict(attributes=at, indices=s.accessor(T.astype(np.uint16 if T.max() < 65535 else np.uint32).ravel(), 34963))])); return len(s.doc['meshes']) - 1
    def accessor(s, a, *k, **kw): s.KIND = {**Glb.KIND, np.dtype(np.uint32): 5125}; return super().accessor(a, *k, **kw)
    def cut(s, kind, data, T, V, by=None):
        """One mesh for every stretch of the tree. by: a height for each triangle."""
        z = V[T].mean(1)[:, 2] if by is None else by; part = np.searchsorted(EDGES, z)
        for i in np.unique(part):
            t = T[part == i]; use, t = np.unique(t, return_inverse=True); t = t.reshape(-1, 3); m = s.mesh(f'{kind} {i}', {k: s.put(v[use], how) for k, (v, how) in data.items()}, t); s.doc['nodes'].append(dict(name=f'{kind} {i}', mesh=m, extras=dict(kind=kind, part=int(i), low=round(float(V[use][:, 2].min()), 3), high=round(float(V[use][:, 2].max()), 3)))); COUNT.append((f'{kind} {i}', len(use), len(t)))
    def whole(s, kind, data, T, V): m = s.mesh(kind, {k: s.put(v, how) for k, (v, how) in data.items()}, T); s.doc['nodes'].append(dict(name=kind, mesh=m, extras=dict(kind=kind, low=round(float(V[:, 2].min()), 3), high=round(float(V[:, 2].max()), 3)))); COUNT.append((kind, len(V), len(T)))
COUNT = []

LIT = A(1.1, .5, 1.1)                                  # the most sun, lamp and sky a place can hold
def packed(light): return np.sqrt(np.clip(light / LIT, 0, 1))

def run(quick=False, keep=False):
    sys.stdout.reconfigure(line_buffering=True); t0 = time.time(); os.makedirs(OUT, exist_ok=True); made = build.MADE; T_, L, ground, full = build.WORLD; spray = bpy.data.images['spray']; size, small = (1024, 512) if quick else (2048, 1024); light = Light(size, dict(sun=8, lamp=8, sky=16) if quick else dict(sun=32, lamp=32, sky=96)); book = Book()
    sunlit, near = build.SUNLIT[0], bpy.data.collections['Tree']; far = bpy.data.collections['Forest']
    # ---- bark
    skins = build.SKINS; V, T, N, Z, cols, chart, o = [], [], [], [], [], [], 0
    for i, (m, much, long) in enumerate(skins):
        n = len(m.V); a = m.at; nr = m.normals(); true = a['nsdf']; true = np.where(((true * nr).sum(1) < .3)[:, None], nr, true); true = np.where((np.linalg.norm(true, axis=1) < .5)[:, None], UP, true); al = a.get('along', np.zeros((n, 3))); t = tris(m); V.append(m.V); N.append(true); T.append(t + o); o += n
        cols.append(np.c_[a['uv'], al, a['dark'], a['calm'], a['moss'], much, np.full(n, long / .2)])
        if m.name == 'tree': big = [l for l in T_.limbs if l.kind != 'twig']; c = m.V[t].mean(1); own, *_ = T_.grain(c, None, big); w = al[t, 2].mean(1); d = a['dark'][t].mean(1); chart.append(smooth_charts(m.V, t, np.where(d > .5, 900 + np.searchsorted([15, 30], c[:, 2]), np.where(w > .5, own, 800 + np.floor(c[:, 2] / 9.).astype(int)))))
        else: chart.append(np.full(len(t), 1000 + i))
    V, T, N, cols, chart = map(np.concatenate, (V, T, N, cols, chart)); see = seen(V, T); black = cols[T, 5].mean(1) > .5; print('bark: seen', see.sum(), 'of', len(T)); uv = np.full((len(T), 3, 2), -1.); lit = see & ~black & sound(V, T); store = os.path.join(tempfile.gettempdir(), 'forest-light.npz'); old = np.load(store) if keep else None; uv[lit] = old['uv'] if keep else unwrap(V, T[lit], chart[lit], size, 5)
    _, weld = np.unique(np.round(V, 4), axis=0, return_inverse=True); weld = weld.ravel(); known = np.full((weld.max() + 1, 2), -1.); known[weld[T[lit]].ravel()] = uv[lit].reshape(-1, 2); rest = see & ~lit; fill = known[weld[T[rest]]]; some = fill[..., 0].max(1) >= 0; best = fill[np.arange(len(fill)), fill[..., 0].argmax(1)][:, None]; tree_ = KDTree(int(lit.sum())); mids = V[T].mean(1); where = np.flatnonzero(lit); [tree_.insert(mids[j], q) for q, j in enumerate(where)]; tree_.balance(); close = np.array([uv[where[tree_.find(mids[j])[1]]].mean(0) for j in np.flatnonzero(rest)]).reshape(-1, 1, 2); near_uv = np.where(some[:, None, None], best, close)          # a piece without a place of its own takes the light beside it
    m = M(V, (), T, base=np.broadcast_to(lin('#5A5058'), V.shape).copy()); bark = to_object('bark', m, plain('bake bark'), near); bark.data.normals_split_custom_set_from_vertices(N.tolist()); sunlit.objects.link(bark); bark.data.uv_layers.new(name='light').data.foreach_set('uv', uv.ravel()); uv[rest] = near_uv
    g = ground.at; gn = g['nsdf']; r = np.hypot(ground.V[:, 0], ground.V[:, 1] + .9); a = np.arctan2(ground.V[:, 1] + .9, ground.V[:, 0]); rings = np.unique(np.round(r, 3)); k = np.interp(r, np.r_[0, 6, rings[rings > 6.1]], np.r_[0, .80, .80 + .19 * np.arange(1, (rings > 6.1).sum() + 1) / (rings > 6.1).sum()]); guv = .5 + .5 * np.stack([np.cos(a), np.sin(a)], -1) * k[:, None]
    floor = to_object('floor', M(ground.V, ground.Q, ground.T, base=np.broadcast_to(lin('#46605A'), ground.V.shape).copy(), uv=guv), plain('bake ground'), far); sunlit.objects.link(floor)
    # ---- everything that carries its light on its corners
    def spots(m):
        """Four scraps on every card, where its leaves are. Only the bake sees them."""
        q = m.V[m.Q]; mid = q.mean(1, keepdims=True); face = unit(np.cross(q[:, 1] - q[:, 0], q[:, 3] - q[:, 0]))[:, None]; big = np.linalg.norm(q[:, 1] - q[:, 0], axis=1)[:, None, None]; c = (mid + (q - mid) * .5 + face * big * .04).reshape(-1, 1, 3); ax = np.repeat(unit(q[:, 1] - q[:, 0]), 4, 0)[:, None] * .02; up = np.repeat(unit(q[:, 3] - q[:, 0]), 4, 0)[:, None] * .02; n = len(c); V_ = np.concatenate([c - ax - up, c + ax - up, c + up], 1).reshape(-1, 3)
        return M(V_, (), np.arange(3 * n).reshape(-1, 3), uv=np.zeros((3 * n, 2)), soft=np.repeat(m.at['soft'], 3, 0), card=np.ones(3 * n), base=np.repeat(m.at['base'], 3, 0))
    def settle(l):
        """One light for each corner. A scrap that sits inside its neighbours follows its card."""
        l = l.reshape(-1, 4, 3, 3).mean(2); return np.maximum(l, l.max(1, keepdims=True) * .55).reshape(-1, 3)
    def corners(m, kind):
        n = len(m.V); z = np.zeros(n); return M(m.V, m.Q, m.T, uv=m.at['uv'] if kind == 'card' else np.zeros((n, 2)), soft=m.at['soft'] if kind == 'card' else m.normals(), card=z + (kind == 'card'), base=m.at.get('base', np.broadcast_to(lin('#2A555A'), (n, 3)).copy()))
    volume = lambda m: float(np.einsum('ij,ij->i', m.V[tris(m)[:, 0]], np.cross(m.V[tris(m)[:, 1]], m.V[tris(m)[:, 2]])).sum())
    for name, m, _ in made:
        if name in ('small things', 'neighbours', 'canopy, inside', 'pillow') or (name == 'foliage' and 'soft' not in m.at): assert volume(m) > 0, name + ' is inside out'
    for f in (True, False): assert volume(leaf(f)) > 0, 'leaf is inside out'
    by = {}
    for name, m, mat in made: by.setdefault(name + (' inside' if name == 'foliage' and mat == 'inside' else ''), []).append(m)
    groups = {'dim': ['foliage', 'foliage inside'], 'sunny': ['small things'], 'far away': ['neighbours', 'crowns', 'canopy', 'canopy, inside']}; mat = plain('bake points', spray); objs, sets, X = [], {}, []
    # a leaf is too small for a map: two hidden scraps, one on each side of it, tell how much light it gets
    items = L.items; P, Q = [], []
    for M4, c, f, grp in items:
        x, y, z = M4[:3, 0], M4[:3, 1], unit(M4[:3, 2]); mid = M4[:3, 3] + y * .55 - M4[:3, 2] * .06
        for s in (1, -1): k = len(P); e = mid + z * s * .10 * np.linalg.norm(y); P += [e - x * .05 - y * .1, e + x * .05 - y * .1, e + y * .1]; Q.append((k, k + 1, k + 2) if s > 0 else (k, k + 2, k + 1))
    scraps = M(P, (), Q)
    for g_, names in groups.items():
        ms = [corners(m, 'card' if 'soft' in m.at else '') for n in names for m in by[n]] + [spots(m) for n in names for m in by[n] if 'soft' in m.at] + ([corners(scraps, '')] if g_ == 'sunny' else []); j = join(ms); o = to_object(g_, j, mat, far if g_ == 'far away' else near); o.data.color_attributes.new('light', 'FLOAT_COLOR', 'CORNER'); o.data.color_attributes.active_color = o.data.color_attributes['light']; objs.append(o); X.append(j.V); q = 0
        for n in names:
            for m in by[n]: sets.setdefault(n, []).append((g_, slice(q, q + len(m.V)))); q += len(m.V)
        for n in names:
            for m in by[n]:
                if 'soft' in m.at: sets.setdefault(n + ' light', []).append((g_, slice(q, q + 3 * len(m.V)))); q += 3 * len(m.V)
        if g_ == 'sunny': sunlit.objects.link(o); scrap = slice(q, None)
        if g_ == 'far away': o.visible_shadow = False
    for o in [*near.objects, *far.objects]:                                          # the pieces that are baked take the place of the painted ones
        if o not in (bark, floor, *objs): bpy.data.objects.remove(o)
    print('set up', round(time.time() - t0), 's', flush=True)
    if keep: points, ground_px, lm = {k: old[k] for k in groups}, old['ground'], old['tree']
    else: points = dict(zip(groups, light_points(light, objs, X))); ground_px = light_map(light, floor, small, (0,)); lm = light_map(light, bark, size, range(7), np.where(lit[:, None, None], uv, -1.)); np.savez(store, uv=uv[lit], tree=lm, ground=ground_px, **points)
    ground_px = quiet(spread(ground_px), np.ones(ground_px.shape[:2]), 1); tree_px = quiet(spread(lm), np.ones(lm.shape[:2]), 2); print('most light: tree', np.percentile(tree_px[lm.sum(-1) > 0], 99.9, axis=0).round(3), 'ground', np.percentile(ground_px.reshape(-1, 3), 99.9, axis=0).round(3), 'points', {k: np.percentile(v, 99.5, axis=0).round(3).tolist() for k, v in points.items()})
    how = ('-q', '92', '-sharp_yuv'); webp('light-tree.webp', packed(tree_px), *how); webp('light-ground.webp', packed(ground_px), *how)
    a, b = bark_maps(); webp('bark.webp', a, '-near_lossless', '40'); webp('bark-tint.webp', b, '-q', '88', '-sharp_yuv'); webp('moss.webp', strand_map(), '-lossless'); webp('rosette.webp', spray_map(512), '-near_lossless', '60')
    # ---- geometry
    c = T[see].ravel(); u = np.clip(uv[see].reshape(-1, 2), 0, 1); _, first, back = np.unique(np.c_[c, np.round(u * 65535)], axis=0, return_index=True, return_inverse=True); c, u, t = c[first], u[first], back.reshape(-1, 3); k = cols[c]
    book.cut('bark', dict(POSITION=(V[c], 'f'), NORMAL=(N[c], 'n'), TEXCOORD_0=(k[:, :2], 'f'), TEXCOORD_1=(u, 's'), _ALONG=(k[:, 2:4], 'f'), _MARKS=(k[:, 4:8], 'b')), t, V[c])
    moss = t[(k[t, 8] > .10).any(1)]; fur = lambda k_: np.stack(k_, -1); book.cut('moss', dict(POSITION=(V[c], 'f'), NORMAL=(N[c], 'n'), TEXCOORD_1=(u, 's'), _FUR=(fur([k[:, 8], thick(V[c]) * k[:, 9], 0 * k[:, 9], 0 * k[:, 9]]), 'b')), moss, V[c])
    gt = tris(ground); d = dict(POSITION=(ground.V, 'f'), NORMAL=(gn, 'n'), TEXCOORD_1=(guv, 's')); book.whole('ground', {**d, '_MARKS': (fur([0 * r, 0 * r, 0 * r, g['moss']]), 'b')}, gt, ground.V)
    lt = gt[(full[gt] > .10).any(1)]; use, lt = np.unique(lt, return_inverse=True); book.whole('lawn', {**{k_: (v[use], h) for k_, (v, h) in d.items()}, '_FUR': (fur([full, thick(ground.V) * .11 / .2, g['moss'], 0 * full])[use], 'b')}, lt.reshape(-1, 3), ground.V[use])
    def light_of(n): return packed(np.concatenate([points[g_][s] for g_, s in sets[n]]))
    def cards(kind, n):
        m = join(by[n]); f = dict(POSITION=(m.V, 'f'), NORMAL=(m.at['soft'], 'n'), TEXCOORD_0=(m.at['uv'], 'b'), COLOR_0=(np.c_[m.at['base'], m.at['low']], 's'), _LIGHT=(packed(settle(np.concatenate([points[g_][s] for g_, s in sets[n + ' light']]))), 'b')); q = m.V[m.Q].mean(1)[:, 2]; return f, tris(m), m.V, np.r_[q, q]
    book.cut('foliage', *cards('foliage', 'foliage')); book.whole('crowns', *cards('crowns', 'crowns')[:3]); book.whole('canopy', *cards('canopy', 'canopy')[:3])
    for kind, n in (('foliage inside', 'foliage inside'), ('canopy inside', 'canopy, inside')):
        m = join(by[n]); t = tris(m); c = m.V[t]; see = seen_simple(c); f = dict(POSITION=(m.V, 'f'), NORMAL=(m.normals(), 'n'), _LIGHT=(light_of(n), 'b'))
        if kind == 'foliage inside': book.cut(kind, f, t[see], m.V)
        else: use, t = np.unique(t[see], return_inverse=True); book.whole(kind, {k_: (v[use], h) for k_, (v, h) in f.items()}, t.reshape(-1, 3), m.V[use])
    m = join(by['neighbours']); t = tris(m); t = t[seen_simple(m.V[t])]; use, t = np.unique(t, return_inverse=True); z = 0 * m.at['moss']; book.whole('neighbours', {k_: (v[use], h) for k_, (v, h) in dict(POSITION=(m.V, 'f'), NORMAL=(m.normals(), 'n'), TEXCOORD_0=(m.at['uv'], 'f'), _MARKS=(fur([z, z, z, m.at['moss']]), 'b'), _LIGHT=(light_of('neighbours'), 'b')).items()}, t.reshape(-1, 3), m.V[use])
    m = join(by['small things']); book.cut('small', dict(POSITION=(m.V, 'f'), NORMAL=(m.normals(), 'n'), COLOR_0=(np.c_[m.at['base'], m.at['gloss']], 's'), _LIGHT=(light_of('small things'), 'b')), tris(m), m.V)
    # ---- leaves
    s = points['sunny'][scrap].reshape(-1, 2, 3, 3).mean(2); s = s[:, 0] * .58 + s[:, 1] * .42; leaf_light = packed(s); shown = s.sum(1) > .012; part = np.searchsorted(EDGES, [i[0][2, 3] for i in items])
    for f, name in enumerate(('leaf fine', 'leaf plain')):
        m = leaf(f == 0); mesh = book.mesh(name, dict(POSITION=book.put(m.V), NORMAL=book.put(m.normals(), 'n'), TEXCOORD_0=book.put(m.at['tint'][:, :2], 'b')), tris(m))
        for i in range(7):
            on = [j for j, it in enumerate(items) if it[2] == f and part[j] == i and shown[j]]          # a leaf without light is buried in the wood
            if not on: continue
            X_ = [Matrix(items[j][0].tolist()).decompose() for j in on]; q = np.array([(r_.x, r_.y, r_.z, r_.w) for _, r_, _ in X_]); COUNT.append((f'{name} {i} x{len(on)}', 0, len(on) * m.tris())); w = np.array([items[j][0][2, 3] for j in on])
            book.doc['nodes'].append(dict(name=f'{name} {i}', mesh=mesh, extras=dict(kind='leaf', part=i, low=round(float(w.min()) - .8, 3), high=round(float(w.max()) + .8, 3)), extensions=dict(EXT_mesh_gpu_instancing=dict(attributes=dict(TRANSLATION=book.put([x for x, _, _ in X_], 'f', None), ROTATION=book.put(q, 'f', None), SCALE=book.put([x for _, _, x in X_], 'f', None), _TINT=book.put(np.array([[*items[j][1], 1.] for j in on]), 's', None), _LIGHT=book.put(leaf_light[on], 'b', None))))))
    d = book.doc; d['nodes'].append(dict(name='Forest', rotation=[-math.sqrt(.5), 0, 0, math.sqrt(.5)], children=list(range(len(d['nodes']))))); d['scenes'] = [dict(name='Forest', nodes=[len(d['nodes']) - 1])]; d['scene'] = 0; book.write(os.path.join(OUT, 'forest.glb'))
    for c in COUNT: print(f'{c[0]:22}{c[1]:8}{c[2]:8}')
    print('triangles', sum(c[2] for c in COUNT)); scene(); total = 0
    for f in sorted(os.listdir(OUT)): b = os.path.getsize(os.path.join(OUT, f)); total += b; print(f'{f:20}{b / 1024:8.0f} KB')
    print(f'ALL {total / 1048576:.2f} MB in {time.time() - t0:.0f} s')

def thick(V):
    from wood import wob
    return np.clip(1 + .45 * wob(V, 4.6, 31), .4, 1.6) / 1.6
def seen_simple(c): n = np.cross(c[:, 1] - c[:, 0], c[:, 2] - c[:, 0]); return seen_far(c.mean(1), unit(n))
def seen_far(c, n):
    ok = np.zeros(len(c), bool)
    for z, at in cameras(): ok |= (unit(at - c) * n).sum(1) > -.12
    return ok

# ------------------------------------------------------------------ the numbers
def scene():
    """Camera, places, air and lamps of every stop, dusk and morning, in one file."""
    rnd = lambda x, n=4: [rnd(v, n) for v in x] if isinstance(x, (list, tuple, np.ndarray)) else round(float(x), n)
    def ease(m, n=64):
        """The sky from 30 degrees below the horizon to 90 above, in even steps, linear light."""
        e = np.linspace(paint.LOW, paint.HIGH, n); k = [a for a, _ in m['sky']]; C = np.array([lin(c) for _, c in m['sky']]); i = np.clip(np.searchsorted(k, e) - 1, 0, len(k) - 2); t = np.clip((e - np.array(k)[i]) / (np.array(k)[i + 1] - np.array(k)[i]), 0, 1); t = (t * t * (3 - 2 * t))[:, None]; return C[i] * (1 - t) + C[i + 1] * t
    def hour(name):
        m = HOURS[name]; s = STOPS[m['stop']]; (a, b, x), (c, d, y), (low, high) = m.get('mist', ((2., 4., 0.), (1., 2., 0.), (0., 1.)))
        lamp = lambda n: dict(at=rnd(m['lamps'][n][:3]), size=m['lamps'][n][3], watts=rnd(m['lamps'][n][4]), colour=rnd(lin(m['lamps'][n][5])))
        return dict(sky=rnd(ease(m), 5), glow=dict(angles=rnd(m['glow at']), colour=rnd(lin(m['warm'])), amount=rnd(m['glow']), tight=rnd(m['tight'])), air=dict(start=rnd(m['air'][0]), reach=rnd(m['air'][1]), most=rnd(m['air'][2])),
                    mist=dict(left=rnd((a, b, x)), right=rnd((c, d, y)), top=rnd((low, high))), soft=dict(under=rnd(lin(m['under'])), over=rnd(lin(m['over'])), amount=rnd(m['soft'])), dew=rnd(m.get('dew', 0.)),
                    sun=dict(angles=rnd(m['sun at']), colour=rnd(lin(m['sun colour'])), strength=rnd(m['sun'])), key=lamp('key'), fill=lamp('fill'), tipKey=lamp('tip key'), tipRim=lamp('tip rim'))
    z = np.arange(0, 50.01, .5); ax = axis(z)
    stops = [dict(name=s.name, pose=HOURS[n]['pose'], z=rnd(s.z), around=s.az, tree=s.tree, tall=s.tall, feet=s.feet, pitch=HOURS[n]['camera']['pitch'], lean=rnd(s.trunk[1], 5), seat=rnd(s.seat), turn=14) for n, s in zip(NAMES, STOPS)]
    doc = dict(version=1, camera=dict(fov=build.FOV, near=.5, far=600, narrow=dict(below=1.46, shift=.055)), stops=stops, trunk=dict(step=.5, axis=rnd(ax[:, :2]), radius=rnd(girth(z))), cut=rnd(EDGES), light=dict(most=rnd(LIT), watts=dict(key=KEY)), bark=dict(tile=TILE, relief=RELIEF, slope=SLOPE), moss=dict(tile=4 / 3, cells=40, length=.2 * 1.6, shells=5), sky=dict(low=paint.LOW, high=paint.HIGH), dusk=[hour(n) for n in NAMES], morning=[hour('light' if n == 'start' else 'light ' + n) for n in NAMES])
    json.dump(doc, open(os.path.join(OUT, 'scene.json'), 'w'), separators=(',', ':'))
