"""The tree: one smooth field of trunk, roots, boughs and hollows, skinned by tidy grids that carry the bark.

Units are Tip's: he is about 2 tall. z is up, the camera stands towards -y, the trunk grows around x = y = 0.
"""
import math
import numpy as np
from shapes import A, M, grid_faces, join, spline, sstep, unit

UP = A(0, 0, 1)
GAP = 40 / 6                                            # height between two stops
rad = math.radians

# ------------------------------------------------------------------ noise and maps
def wob(p, freq, seed, n=12):
    """Slow, smooth noise, about -1 to 1."""
    r = np.random.default_rng(seed); d = unit(r.normal(size=(n, 3))) * r.uniform(.5, 1.6, (n, 1)) * freq; return np.cos(p @ d.T + r.uniform(0, 6.28, n)).mean(-1) * 2.1

def periodic(N, seed, kx, ky, n):
    r = np.random.default_rng(seed); y, x = (np.mgrid[0:N, 0:N] + .5) / N; h = np.zeros((N, N))
    for _ in range(n): h += np.cos(2 * math.pi * (r.integers(*kx) * r.choice([-1, 1]) * x + r.integers(*ky) * y) + r.uniform(0, 6.28)) * r.uniform(.5, 1)
    return h / np.abs(h).max()

def bark_map(N=1024, cols=6, rows=3):
    """Tiling bark: long, soft plates that taper into each other. R: height, G: a tint of its own for every plate, B: fibres."""
    r = np.random.default_rng(12); y, x = (np.mgrid[0:N, 0:N] + .5) / N
    x = x + .034 * periodic(N, 1, (0, 2), (1, 4), 6) + .014 * periodic(N, 2, (1, 5), (2, 6), 8); y = y + .03 * periodic(N, 3, (1, 5), (0, 3), 6)
    P = np.array([((i + .5 + r.uniform(-.27, .27)) / cols, (j + .5 + (i % 2) * .5 + r.uniform(-.30, .30)) / rows) for i in range(cols) for j in range(rows)]); tint = r.uniform(size=len(P))
    f1 = np.full((N, N), 9.); f2 = f1.copy(); who = np.zeros((N, N), int); dyy = np.zeros((N, N))
    for i, (cx, cy) in enumerate(P):
        dx = (x - cx + .5) % 1 - .5; dy = (y - cy + .5) % 1 - .5; d = np.hypot(dx * cols, dy * rows * .62); near = d < f1
        f2 = np.where(near, f1, np.minimum(f2, d)); who[near] = i; dyy[near] = dy[near]; f1 = np.minimum(f1, d)
    e = np.clip((f2 - f1) / .80, 0, 1); pillow = np.sqrt(np.clip(1 - (1 - e) ** 2, 0, 1)); fold = periodic(N, 7, (5, 13), (0, 3), 16); fibre = periodic(N, 5, (18, 60), (0, 4), 50) * .5 + periodic(N, 6, (4, 13), (0, 3), 14) * .5
    h = pillow * (.80 + .12 * tint[who] - .10 * dyy * rows) + (.085 * fold + .06 * fibre) * pillow
    return np.stack([np.clip(h, 0, 1), tint[who], fibre * .5 + .5], -1)

def sample(img, u, v, k=0):
    N = img.shape[0]; x = (np.asarray(u) % 1) * N - .5; y = (np.asarray(v) % 1) * N - .5; i, j = np.floor(x).astype(int), np.floor(y).astype(int); a, b = x - i, y - j; g = lambda i, j: img[j % N, i % N, k]
    return (g(i, j) * (1 - a) + g(i + 1, j) * a) * (1 - b) + (g(i, j + 1) * (1 - a) + g(i + 1, j + 1) * a) * b

BARK = bark_map(); BARK_COARSE = BARK.reshape(64, 16, 64, 16, 3).mean((1, 3))
TILE = 2.3                                              # one tile is this wide, and twice as tall
RELIEF = .13

# ------------------------------------------------------------------ the trunk
_Z = [-1, 0, 1.5, 3.5, 5.2, 7, 9, 11, 16, 23, 30, 35, 38, 40.6, 42.6, 44.4, 46, 48, 50]
_R = [2.10, 1.95, 1.62, 1.46, 1.50, 1.60, 1.47, 1.33, 1.24, 1.12, 1.02, 1.08, 1.34, 1.64, 1.62, 1.40, 1.12, .75, .3]
def axis(z):
    z = np.asarray(z, float); k = sstep(1.5, 13, z); return np.stack([k * (1.70 * np.sin(z / 7.4 + .5) + .16 * np.sin(z / 2.6)), k * (.40 * np.sin(z / 8.1 + 2)), z], -1)
_C = spline(np.stack([np.array(_Z, float), np.array(_R), np.zeros(len(_Z))], -1), 800)
def girth(z): return np.interp(z, _C[:, 0], _C[:, 1])
def flutes(a, z):
    """An old trunk is never round: slow ribs that wind up it, and the first swell of the roots."""
    return 1 + .040 * np.sin(3 * a + z * .22) + .030 * np.sin(5 * a - z * .19 + 1) + .05 * np.exp(-np.maximum(z, 0) / 2.6) * np.sin(8 * a + .6)
def out(az): return A(math.cos(rad(az)), math.sin(rad(az)), 0)

def smin(a, b, k):
    h = np.maximum(k - np.abs(a - b), 0) / k; return np.minimum(a, b) - h * h * k * .25

class Limb:
    """A bough or a root: a bent line with a thickness."""
    def __init__(s, pts, n=20, blend=.45, kind='limb'):
        C = spline(pts, n); s.C, s.r, s.blend, s.kind = C[:, :3], C[:, 3], blend, kind; m = s.r.max() + blend + .4; s.lo, s.hi = s.C.min(0) - m, s.C.max(0) + m
        s.L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(s.C, axis=0), axis=1))]; d = unit(np.gradient(s.C, axis=0)); s.side = unit(np.cross(d, UP) + 1e-6); s.up = np.cross(s.side, d); s.turns = max(1, round(2 * math.pi * s.r.mean() / TILE * 1.25)); s.shift = (round(float(s.C[-1, 2]) * 100) % 7) * .143
        thick = np.flatnonzero(s.r > .20); s.stop = thick[-1] if len(thick) else 0                                  # up to here the bough is part of the one skin
    def uv(s, p):
        a, b = s.C[:-1], s.C[1:]; ab = b - a; w = p[:, None] - a; t = np.clip((w * ab).sum(-1) / (ab * ab).sum(-1), 0, 1); q = w - t[..., None] * ab; j = (q * q).sum(-1).argmin(1); i = np.arange(len(p)); t, q = t[i, j], q[i, j]; mid = lambda F: F[j] + (F[j + 1] - F[j]) * t.reshape(-1, *[1] * (F.ndim - 1))
        return np.stack([np.arctan2((q * mid(s.up)).sum(-1), (q * mid(s.side)).sum(-1)) % (2 * math.pi) / (2 * math.pi) * s.turns + s.shift, mid(s.L) / (2 * TILE) * 1.25 + s.shift], -1)
    def f(s, p):
        out_ = np.full(len(p), 9.); k = ((p > s.lo) & (p < s.hi)).all(1)
        if not k.any(): return out_
        q = p[k]; j = s.stop + 1 if s.stop else len(s.C); a, b = s.C[:j - 1], s.C[1:j]; ab = b - a; w = q[:, None] - a; t = np.clip((w * ab).sum(-1) / (ab * ab).sum(-1), 0, 1)
        out_[k] = (np.linalg.norm(w - t[..., None] * ab, axis=-1) - (s.r[:j - 1] + (s.r[1:j] - s.r[:j - 1]) * t)).min(1); return out_
    def at(s, t):
        """Point and direction at a share of the length."""
        i = t * (len(s.C) - 1); j = min(int(i), len(s.C) - 2); return s.C[j] + (s.C[j + 1] - s.C[j]) * (i - j), unit(s.C[j + 1] - s.C[j]), float(s.r[j])

class Hole:
    """A hollow: the arch of the notch, with a lip of bark grown around it."""
    def __init__(s, z, az, w, h, core=.30, lip=.20): s.z, s.az, s.w, s.h, s.core, s.lip = z, az, w, h, core, lip; s.d = out(az); s.t = A(-s.d[1], s.d[0], 0)
    def parts(s, p):
        """Distance to the edge of the arch, measured on the bark, and how far a point lies under the bark."""
        q = p - axis(p[:, 2]); R = girth(p[:, 2]); a, b, c = np.arctan2(q @ s.t, q @ s.d) * R, p[:, 2] - s.z, np.linalg.norm(q[:, :2], axis=1); R = R * flutes(np.arctan2(q[:, 1], q[:, 0]), p[:, 2]); w = s.w / 2; y = (b - s.h / 2) / (s.h / 2); n = np.where(y > 0, 2.05, 3.6)
        e = (np.abs(a / w) ** n + np.abs(y) ** n) ** (1 / n); return (e - 1) * min(s.w, s.h) / 2, R - c, c
    def cut(s, d, p):
        near = np.abs(p[:, 2] - s.z - s.h / 2) < s.h / 2 + .8
        if not near.any(): return d
        q = p[near]; arch, under, c = s.parts(q); arch = arch + .13; ring = np.sqrt((arch - .13 - s.lip * .55) ** 2 + (under * .9 + .12) ** 2) - s.lip * (1 + .20 * wob(q, 1.9, 8)); x = np.where(under < .8, smin(d[near], ring, .22), d[near])
        hole = np.maximum(arch, s.core - c); h = np.maximum(.10 - np.abs(x + hole), 0) / .10; d[near] = np.maximum(x, -hole) + h * h * .025; return d
    def dark(s, p):
        """How deep inside a point is, 0 to 1."""
        arch, under, _ = s.parts(p); return sstep(.02, .24, under) * np.maximum(sstep(.03, -.08, arch), sstep(.28, .45, under))
    def lips(s, p): arch, under, _ = s.parts(p); return sstep(s.lip * 2.6, s.lip * 1.2, arch) * (under < .7)

class Tree:
    def __init__(s, limbs, holes): s.limbs, s.holes = limbs, holes
    def f(s, p):
        q = p - axis(p[:, 2]); a = np.arctan2(q[:, 1], q[:, 0]); z = p[:, 2]
        d = np.linalg.norm(q[:, :2], axis=1) - girth(z) * flutes(a, z); d = np.maximum(d, z - 49) * .92
        for l in s.limbs:
            if l.kind != 'twig': d = smin(d, l.f(p), l.blend)
        for h in s.holes: d = h.cut(d, p)
        return d
    def normal(s, p, e=.03): return unit(np.stack([s.f(p + e * np.eye(3)[i]) - s.f(p - e * np.eye(3)[i]) for i in range(3)], -1))

    # ---- one skin over everything
    def bole(s, p):
        """The trunk alone."""
        q = p - axis(p[:, 2]); return np.linalg.norm(q[:, :2], axis=1) - girth(p[:, 2]) * flutes(np.arctan2(q[:, 1], q[:, 0]), p[:, 2])
    def pull(s, V, n=3):
        """Moves points onto the true surface."""
        for _ in range(n): V = V - s.normal(V) * np.clip(s.f(V), -.08, .08)[:, None]
        return V
    def skin(s, h, goal, fine):
        """Trunk, roots and boughs as one closed mesh. The bark of the trunk runs up, the bark of a bough runs along it, and where they meet one fades into the other.
        fine: where the mesh should stay dense, 0 to 1, for points."""
        big = [l for l in s.limbs if l.kind != 'twig']; V, Q = nets(s.f, A(-9, -7.5, -1.2), A(10.5, 8.5, 58), h); V = s.pull(V); n = s.normal(V); own, uv0, uv1, w = s.grain(V, None, big); dark, lip = s.hollow(V)
        k = sample(BARK_COARSE, uv0[:, 0], uv0[:, 1]) * (1 - w) + sample(BARK_COARSE, uv1[:, 0], uv1[:, 1]) * w; thick = np.where(w > .5, np.array([np.interp(.5, [0, 1], [l.r.max(), l.r.max()]) for l in big])[own], 1.); amount = (1 - dark) * (1 - .55 * lip) * (1 - .35 * w * sstep(.6, .3, thick)); V = V + n * ((k - .62) * RELIEF * amount)[:, None]
        V, T = unfold(*thin(V, Q, goal, fine(V)), s.normal); n = s.normal(V); own, _, _, w = s.grain(V, None, big); dark, lip = s.hollow(V); joint = 4 * w * (1 - w)
        # Corners know their place in the bark. A point on a seam is kept once for each side.
        c = T.ravel(); face = np.repeat(own[T][np.arange(len(T)), w[T].argmax(1)], 3); _, uv0, uv1, _ = s.grain(V[c], face, big); first = np.repeat(np.arange(len(T)) * 3, 3); turns = np.array([l.turns for l in big])[face]
        uv0[:, 0] -= np.round((uv0[:, 0] - uv0[first, 0]) / 4) * 4; uv1[:, 0] -= np.round((uv1[:, 0] - uv1[first, 0]) / turns) * turns; uv1[np.repeat(w[T].max(1) < 1e-3, 3)] = 0; uv0[np.repeat(w[T].min(1) > 1 - 1e-3, 3)] = 0
        _, at, back = np.unique(np.round(np.c_[c, uv0, uv1], 3), axis=0, return_index=True, return_inverse=True); i = c[at]
        m = outward(M(V[i], (), back.reshape(-1, 3)), n[i]); m.at.update(uv=uv0[at], along=np.c_[uv1[at], w[i]], dark=dark[i], calm=(lip * .6)[i], moss=np.clip(moss(V[i], n[i]) + .6 * joint[i] * sstep(.05, .75, n[i][:, 2]), 0, 1) * (1 - lip[i] * .5), nsdf=n[i]); m.name = 'tree'; return m
    def hollow(s, V):
        dark = np.zeros(len(V)); lip = dark.copy()
        for o in s.holes: dark, lip = np.maximum(dark, o.dark(V)), np.maximum(lip, o.lips(V))
        return dark, lip
    def grain(s, p, own, big):
        """Which bough a point belongs to, its place in the bark of the trunk and of that bough, and how much of the bough's bark shows."""
        if own is None: D = np.stack([l.f(p) for l in big]); own = D.argmin(0); w = sstep(-.16, .20, s.bole(p) - D.min(0))
        else: w = None
        q = p - axis(p[:, 2]); z = p[:, 2]; uv0 = np.stack([4 * np.arctan2(q[:, 1], q[:, 0]) / (2 * math.pi) + 3 + .10 * np.sin(z / 3.1) + z * .02, z / (2 * TILE)], -1); uv1 = np.zeros((len(p), 2))
        for i in np.unique(own): k = own == i; uv1[k] = big[i].uv(p[k])
        return own, uv0, uv1, w
    def tip(s, l, sides, step):
        """What is too thin for the skin: twigs, and the last part of a bough, which begins inside it."""
        from_ = 0 if l.kind == 'twig' else max(0, l.L[l.stop] - .30); e = l.r[-1]; u = np.r_[np.linspace(from_, l.L[-1], max(4, int((l.L[-1] - from_) / step))), l.L[-1] + e * A(.55, .86, .985)]; k = np.minimum(u, l.L[-1]); C = np.stack([np.interp(k, l.L, l.C[:, i]) for i in range(3)], -1) + unit(l.C[-1] - l.C[-2]) * (u - k)[:, None]
        r = np.interp(k, l.L, l.r) * np.where(u > l.L[-1], np.sqrt(np.maximum(1 - ((u - k) / e) ** 2, .02)), 1); side, up = (np.stack([np.interp(k, l.L, F[:, i]) for i in range(3)], -1) for F in (l.side, l.up)); a = np.linspace(0, 2 * math.pi, sides + 1); n = len(u)
        D = (np.cos(a)[None, :, None] * side[:, None] + np.sin(a)[None, :, None] * up[:, None]).reshape(-1, 3); O = np.repeat(C, sides + 1, 0); V = O + D * np.repeat(r, sides + 1)[:, None]; uv = np.stack([np.tile(a / (2 * math.pi) * l.turns, n) + l.shift, np.repeat(u, sides + 1) / (2 * TILE) * 1.25 + l.shift], -1); z = np.zeros(len(V))
        rel = (sample(BARK_COARSE, uv[:, 0], uv[:, 1]) - .62) * RELIEF * np.repeat(sstep(.05, .5, r), sides + 1) * (1. if l.kind != 'twig' else .5); m = outward(M(V + D * rel[:, None], grid_faces(n, sides + 1)), D); m.at.update(uv=uv, dark=z, calm=z, moss=moss(V, D), nsdf=D); m.name = 'twig'; return m

def nets(f, lo, hi, h, B=4):
    """Surface nets on a thin band of cells around the zero of a field, in quads."""
    n = (np.ceil((hi - lo) / h / B).astype(int)) * B; G = np.stack(np.meshgrid(*[np.arange(k // B) for k in n], indexing='ij'), -1).reshape(-1, 3); far = np.concatenate([f(p) for p in np.array_split(lo + (G * B + (B - 1) / 2) * h, 40)]); D = np.repeat(np.repeat(np.repeat(far.reshape(n // B), B, 0), B, 1), B, 2)
    near = G[np.abs(far) < B * h * .9 + .25]; o = np.stack(np.meshgrid(*[np.arange(B)] * 3, indexing='ij'), -1).reshape(-1, 3); I = (near[:, None] * B + o).reshape(-1, 3); D[tuple(I.T)] = np.concatenate([f(p) for p in np.array_split(lo + I * h, 60)])
    I_, W, F = [], [], []; stride = A(n[1] * n[2], n[2], 1).astype(int); cell = lambda i: i @ stride
    for ax in range(3):
        a = np.moveaxis(D, ax, 0); i = np.stack(np.nonzero((a[:-1] < 0) != (a[1:] < 0)), -1); i = np.insert(i[:, 1:], ax, i[:, 0], 1); e = np.eye(3, dtype=int); d0, d1 = D[tuple(i.T)], D[tuple((i + e[ax]).T)]; x = i + e[ax] * (d0 / (d0 - d1))[:, None]; b, c = e[(ax + 1) % 3], e[(ax + 2) % 3]
        k = np.stack([cell(i), cell(i - b), cell(i - b - c), cell(i - c)], -1); F.append(np.where((d0 < 0)[:, None], k, k[:, ::-1])); I_.append(k.ravel()); W.append(np.repeat(x, 4, 0))
    ids, inv = np.unique(np.concatenate(I_), return_inverse=True); W = np.concatenate(W); c = np.bincount(inv); V = np.stack([np.bincount(inv, W[:, i]) / c for i in range(3)], -1); return lo + V * h, np.searchsorted(ids, np.concatenate(F))

def unfold(V, T, normal, rounds=8):
    """Thinning can fold a few triangles over in the deepest cracks. Their corners move to the middle of their neighbours."""
    E = np.unique(np.sort(np.vstack([T[:, [0, 1]], T[:, [1, 2]], T[:, [2, 0]]]), 1), axis=0); E = np.vstack([E, E[:, ::-1]]); many = np.maximum(np.bincount(E[:, 0], minlength=len(V)), 1)[:, None]
    for i in range(rounds + 1):
        n = normal(V); f = unit(np.cross(V[T[:, 1]] - V[T[:, 0]], V[T[:, 2]] - V[T[:, 0]])); a = (f * unit(n[T].sum(1))).sum(1); bad = a * np.sign(np.median(a)) < .25; print('folded', bad.sum(), end=' ')
        if i == rounds or not bad.any(): break
        k = np.unique(T[bad]); mid = np.stack([np.bincount(E[:, 0], V[E[:, 1], j], len(V)) for j in range(3)], -1) / many; V[k] = V[k] * .35 + mid[k] * .65
    print(); return V, T

def thin(V, Q, goal, keep):
    """Fewer triangles where nobody looks closely."""
    import bpy
    me = bpy.data.meshes.new('thin'); me.from_pydata(V.tolist(), [], Q.tolist()); o = bpy.data.objects.new('thin', me); bpy.context.scene.collection.objects.link(o); g = o.vertex_groups.new(name='go')
    for w in range(11): i = np.flatnonzero(np.round((1 - keep) * 10) == w); g.add(i.tolist(), w / 10, 'REPLACE')
    d = o.modifiers.new('thin', 'DECIMATE'); d.ratio = goal / (2 * len(Q)); d.vertex_group = 'go'; d.vertex_group_factor = 1.; e = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); e.calc_loop_triangles()
    W = np.empty(3 * len(e.vertices)); e.vertices.foreach_get('co', W); T = np.empty(3 * len(e.loop_triangles), int); e.loop_triangles.foreach_get('vertices', T); o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh_clear(); bpy.data.objects.remove(o); print('skin', len(V), 'to', len(T) // 3); return W.reshape(-1, 3), T.reshape(-1, 3)

def outward(m, ref):
    """Turns the faces so that they look along ref."""
    return m.flip() if (m.normals() * ref).sum(1).mean() < 0 else m

def drop_loose(m):
    used = np.zeros(len(m.V), bool); used[m.Q.ravel()] = True; used[m.T.ravel()] = True; new = np.cumsum(used) - 1; r = M(m.V[used], new[m.Q], new[m.T], **{k: v[used] for k, v in m.at.items()}); r.name = getattr(m, 'name', ''); return r

def moss(p, n):
    """Moss likes the tops of things, the foot of the tree and its left, damper side. 0 to 1."""
    low = np.exp(-np.maximum(p[:, 2], 0) / 1.2); d = n[:, 2] * 1.25 - .36 + .48 * wob(p, 1.5, 21) + .26 * wob(p, 3.8, 22) + .10 * low - .12 * n[:, 0] * low; return sstep(.52, .92, d)

def shells(m, length, n, full):
    """The same shells as Tip's fur, for moss that is close enough to touch. Strands get shorter towards its edge, so it ends without a line."""
    nr = m.at['nsdf']; out_ = []; full = np.clip(full * (1 - m.at.get('dark', 0 * full)), 0, 1); thick = 1 + .45 * wob(m.V, 4.6, 31)
    for i in range(1, n + 1):
        h = i / n; c = m.copy(m.V + nr * (length * thick * sstep(.02, .85, full) * h)[:, None] - UP * (.30 * length * h * h) * full[:, None]); c.at['h'] = np.full(len(m.V), h); c.at['full'] = full; q = (full[m.Q] > .10).any(1); c.Q = c.Q[q]; c.T = c.T[(full[m.T] > .10).any(1)]; out_.append(c)
    return drop_loose(join(out_))
