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
_R = [1.85, 1.68, 1.42, 1.32, 1.40, 1.54, 1.42, 1.28, 1.24, 1.14, 1.06, 1.11, 1.36, 1.64, 1.62, 1.40, 1.12, .75, .3]
def axis(z):
    z = np.asarray(z, float); k = sstep(1.5, 13, z); return np.stack([k * (1.45 * np.sin(z / 7.4 + .5) + .13 * np.sin(z / 2.6)), k * (.40 * np.sin(z / 8.1 + 2)), z], -1)
_C = spline(np.stack([np.array(_Z, float), np.array(_R), np.zeros(len(_Z))], -1), 800)
def girth(z): return np.interp(z, _C[:, 0], _C[:, 1])
def out(az): return A(math.cos(rad(az)), math.sin(rad(az)), 0)

def smin(a, b, k):
    h = np.maximum(k - np.abs(a - b), 0) / k; return np.minimum(a, b) - h * h * k * .25

class Limb:
    """A bough or a root: a bent line with a thickness."""
    def __init__(s, pts, n=20, blend=.45, kind='limb'):
        C = spline(pts, n); s.C, s.r, s.blend, s.kind = C[:, :3], C[:, 3], blend, kind; m = s.r.max() + blend + .4; s.lo, s.hi = s.C.min(0) - m, s.C.max(0) + m
    def f(s, p):
        out_ = np.full(len(p), 9.); k = ((p > s.lo) & (p < s.hi)).all(1)
        if not k.any(): return out_
        q = p[k]; a, b = s.C[:-1], s.C[1:]; ab = b - a; w = q[:, None] - a; t = np.clip((w * ab).sum(-1) / (ab * ab).sum(-1), 0, 1)
        out_[k] = (np.linalg.norm(w - t[..., None] * ab, axis=-1) - (s.r[:-1] + (s.r[1:] - s.r[:-1]) * t)).min(1); return out_
    def at(s, t):
        """Point and direction at a share of the length."""
        i = t * (len(s.C) - 1); j = min(int(i), len(s.C) - 2); return s.C[j] + (s.C[j + 1] - s.C[j]) * (i - j), unit(s.C[j + 1] - s.C[j]), float(s.r[j])

class Hole:
    """A hollow: the arch of the notch, with a lip of bark grown around it."""
    def __init__(s, z, az, w, h, core=.30, lip=.20): s.z, s.az, s.w, s.h, s.core, s.lip = z, az, w, h, core, lip; s.d = out(az); s.t = A(-s.d[1], s.d[0], 0)
    def parts(s, p):
        """Distance to the edge of the arch, measured on the bark, and how far a point lies under the bark."""
        q = p - axis(p[:, 2]); R = girth(p[:, 2]); a, b, c = np.arctan2(q @ s.t, q @ s.d) * R, p[:, 2] - s.z, np.linalg.norm(q[:, :2], axis=1); w = s.w / 2; y = (b - s.h / 2) / (s.h / 2); n = np.where(y > 0, 2.05, 3.6)
        e = (np.abs(a / w) ** n + np.abs(y) ** n) ** (1 / n); return (e - 1) * min(s.w, s.h) / 2, R - c, c
    def cut(s, d, p):
        near = np.abs(p[:, 2] - s.z - s.h / 2) < s.h / 2 + .8
        if not near.any(): return d
        q = p[near]; arch, under, c = s.parts(q); arch = arch + .13; ring = np.sqrt((arch - .13 - s.lip * .55) ** 2 + (under * .9 + .03) ** 2) - s.lip * (1 + .20 * wob(q, 1.9, 8)); x = np.where(under < .8, smin(d[near], ring, .30), d[near])
        hole = np.maximum(arch, s.core - c); h = np.maximum(.10 - np.abs(x + hole), 0) / .10; d[near] = np.maximum(x, -hole) + h * h * .025; return d
    def dark(s, p):
        """How deep inside a point is, 0 to 1."""
        arch, under, _ = s.parts(p); return sstep(-.04, -.15, arch) * sstep(.06, .34, under)
    def lips(s, p): arch, under, _ = s.parts(p); return sstep(s.lip * 2.6, s.lip * 1.2, arch) * (under < .7)

    def rim(s, n=40, sides=8):
        """The rolled edge that old bark grows around a hole."""
        g = np.linspace(0, 2 * math.pi, n, endpoint=False); sn, cs = np.sin(g), np.cos(g); q = np.where(sn > 0, 2.05, 3.6); k = 1 / (np.abs(cs) ** q + np.abs(sn) ** q) ** (1 / q); a, b = cs * k * (s.w / 2 - .02), sn * k * (s.h / 2 - .02) + s.h / 2
        z = s.z + b; R = girth(z); h = a / R; o = s.d[None] * np.cos(h)[:, None] + s.t[None] * np.sin(h)[:, None]; C = axis(z) + o * (R + .02)[:, None]; r = s.lip * (.92 + .14 * wob(C, 1.7, 61) + .45 * sstep(-.55, -.95, sn * k)); f = np.linspace(0, 2 * math.pi, sides + 1); T = unit(np.roll(C, -1, 0) - np.roll(C, 1, 0)); S = unit(np.cross(T, o))
        i = np.arange(n + 1) % n; D = np.cos(f)[None, :, None] * o[i][:, None] + np.sin(f)[None, :, None] * S[i][:, None]; V = C[i][:, None] + D * r[i][:, None, None]; D = D.reshape(-1, 3); V = V.reshape(-1, 3); L = np.r_[0, np.cumsum(np.linalg.norm(C - np.roll(C, -1, 0), axis=1))]; turns = max(1, round(L[-1] / (2 * TILE)))
        uv = np.stack([np.tile(f / (2 * math.pi), n + 1) * .6, np.repeat(L / L[-1] * turns, sides + 1)], -1); m = outward(M(V + D * (sample(BARK_COARSE, uv[:, 0], uv[:, 1]) - .7)[:, None] * .06, grid_faces(n + 1, sides + 1)), D); z0 = np.zeros(len(V)); m.at.update(uv=uv, dark=z0, calm=z0 + .25, moss=z0, nsdf=D); m.name = 'root'; return m

FOOT = {.75: .50, .4: .50, .55: .20}                                              # the skin of the trunk reaches this far out over roots and boughs, by their blend
class Tree:
    def __init__(s, limbs, holes): s.limbs, s.holes = limbs, holes
    def f(s, p):
        q = p - axis(p[:, 2]); a = np.arctan2(q[:, 1], q[:, 0]); z = p[:, 2]; low = np.exp(-np.maximum(z, 0) / 2.6)
        d = np.linalg.norm(q[:, :2], axis=1) - girth(z) * (1 + .030 * np.sin(3 * a + z * .22) + .022 * np.sin(5 * a - z * .13 + 1) + .05 * low * np.sin(8 * a + .6)); d = np.maximum(d, z - 49) * .92
        for l in s.limbs: d = smin(d, l.f(p), l.blend)
        for h in s.holes: d = h.cut(d, p)
        return d
    def march(s, o, d, cap, n=46):
        """From inside, along d, to the first way out."""
        lo = np.zeros(len(o)); hi = np.array(np.broadcast_to(cap, len(o)), float); todo = np.ones(len(o), bool)
        for i in range(1, n + 1):
            t = cap * i / n; k = np.flatnonzero(todo); t = np.broadcast_to(t, len(o))[k]; outside = s.f(o[k] + d[k] * t[:, None]) > 0; hi[k[outside]] = t[outside]; todo[k[outside]] = False; lo[k[~outside]] = t[~outside]
            if not todo.any(): break
        for _ in range(12):
            m = (lo + hi) / 2; ins = s.f(o + d * m[:, None]) < 0; lo = np.where(ins, m, lo); hi = np.where(ins, hi, m)
        return np.where(todo, cap, (lo + hi) / 2), ~todo
    def normal(s, p, e=.03): return unit(np.stack([s.f(p + e * np.eye(3)[i]) - s.f(p - e * np.eye(3)[i]) for i in range(3)], -1))

    # ---- skins
    def bole(s, p):
        """The trunk alone."""
        q = p - axis(p[:, 2]); return np.linalg.norm(q[:, :2], axis=1) - girth(p[:, 2])
    def dress(s, V, Q, uv, amount, name, own, rest):
        """Pushes the bark out, and notes what the paint needs. Where two skins meet, the bark calms down and the one that does not own the place sinks."""
        n = s.normal(V); h = sample(BARK_COARSE, uv[:, 0], uv[:, 1]); dark = np.zeros(len(V)); lip = dark.copy()
        for o in s.holes: dark, lip = np.maximum(dark, o.dark(V)), np.maximum(lip, o.lips(V))
        gap = rest - own; joint = np.exp(-(gap / .22) ** 2); calm = np.clip(np.maximum(np.where(gap < 0, 1, joint), lip * .75), 0, 1); sink = (.18 if name == 'root' else .07) * sstep(-.02, -.30, gap)
        V2 = V + n * ((h - .62) * RELIEF * amount * (1 - dark) * (1 - .8 * calm) - sink)[:, None]; m = outward(M(V2, Q), n); m.at.update(uv=uv, dark=dark, calm=calm, moss=moss(V, n) * (1 - lip * .5), nsdf=n); m.name = name; return m
    def trunk(s, zs, cols):
        # More columns on the side the camera sees
        a = np.linspace(-math.pi, math.pi, cols, endpoint=False); a = a - .50 * np.sin(a) - math.pi / 2; Z, T = np.meshgrid(zs, a, indexing='ij'); Z, T = Z.ravel(), T.ravel(); o = axis(Z); d = np.stack([np.cos(T), np.sin(T), 0 * T], -1)
        t, ok = s.march(o, d, girth(Z) * 1.16 + .60 + .7 * np.exp(-np.maximum(Z, 0) / .9)); t = np.where(ok, t, girth(Z) * .80); V = o + d * t[:, None]; turns = 4
        # The seam of the bark lies at the back
        k = np.tile(np.arange(cols + 1), len(zs)); idx = np.repeat(np.arange(len(zs)), cols + 1) * cols + k % cols; u = (a[k % cols] + math.pi / 2 + math.pi + 2 * math.pi * (k // cols)) / (2 * math.pi) * turns
        V, Z = V[idx], Z[idx]; m = s.dress(V, grid_faces(len(zs), cols + 1), np.stack([u + .10 * np.sin(Z / 3.1) + Z * .02, Z / (2 * TILE)], -1), 1., 'trunk', s.bole(V), np.min([l.f(V) + FOOT.get(l.blend, 0) for l in s.limbs if l.kind != 'twig'], 0)); m.near = t[idx]; return m
    def limb(s, l, sides, step):
        L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(l.C, axis=0), axis=1))]; e = l.r[-1]; n = max(5, int(L[-1] / step)); u = np.r_[np.unique(np.r_[np.linspace(0, L[-1], n), np.arange(.75, 2.2, .15) if l.blend == .55 else []]), L[-1] + e * A(.55, .86, .985)]
        C = np.stack([np.interp(u, L, l.C[:, i]) for i in range(3)], -1); d0 = unit(l.C[-1] - l.C[-2]); x = u > L[-1]; C[x] += d0 * (u[x] - L[-1])[:, None]; r = np.interp(u, L, l.r)
        d = unit(np.gradient(C, axis=0)); side = unit(np.cross(d, UP) + 1e-6); up = np.cross(side, d); a = np.linspace(0, 2 * math.pi, sides + 1) - math.pi / 2
        D = (np.cos(a)[None, :, None] * side[:, None] + np.sin(a)[None, :, None] * up[:, None]).reshape(-1, 3); O = np.repeat(C, sides + 1, 0); far = {.75: (2.6, .30), .4: (2.6, .30)}.get(l.blend, (2.1, .12)); cap = np.repeat(r * far[0] + far[1], sides + 1); t, ok = s.march(O, D, cap, 44); t = np.where(ok | (l.blend != .55), t, cap * .30)
        V = O + D * t[:, None]; around = max(1, round(2 * math.pi * r[:n].mean() / TILE * 1.25)); uv = np.stack([np.tile(np.linspace(0, around, sides + 1), len(u)), np.repeat(u, sides + 1) / (2 * TILE) * 1.25], -1) + (hash(round(float(l.C[-1, 2]), 2)) % 7) * .143
        Q = grid_faces(len(u), sides + 1)[:, ::-1]; grow = np.repeat(sstep(.0, 1.0, r / .42), sides + 1) * .75
        Q = Q[ok[Q].all(1) if l.blend == .55 else ok[Q].any(1)]; m = s.dress(V, Q, uv, grow, l.kind, l.f(V), np.minimum(s.bole(V) - FOOT.get(l.blend, 0), np.min([o.f(V) for o in s.limbs if o is not l and o.kind != 'twig'], 0)) if l.kind != 'twig' else np.full(len(V), 9.)); return drop_loose(m)

def marrow(l, sides=7):
    """A thin core inside the root of a bough. Where two skins meet it closes the last cracks with bark instead of darkness."""
    L = np.r_[0, np.cumsum(np.linalg.norm(np.diff(l.C, axis=0), axis=1))]; u = np.linspace(.05 if l.blend == .4 else .9, min(2.9, L[-1] * .6), 6); C = np.stack([np.interp(u, L, l.C[:, i]) for i in range(3)], -1); r = np.interp(u, L, l.r) - .035
    d = unit(np.gradient(C, axis=0)); side = unit(np.cross(d, UP)); up = np.cross(side, d); a = np.linspace(0, 2 * math.pi, sides + 1); D = (np.cos(a)[None, :, None] * side[:, None] + np.sin(a)[None, :, None] * up[:, None]).reshape(-1, 3)
    m = outward(M(np.repeat(C, sides + 1, 0) + D * np.repeat(r, sides + 1)[:, None], grid_faces(len(u), sides + 1)), D); z = np.zeros(len(D)); m.at.update(uv=np.stack([np.tile(a / 6.283, len(u)), np.repeat(u, sides + 1) / (2 * TILE)], -1), dark=z, calm=z + .8, moss=z, nsdf=D); m.name = 'marrow'; return m

def lining(top=4.4, sides=16):
    """The same behind the bark at the foot of the trunk, where the roots come out."""
    z = np.linspace(.1, top, 5); a = np.linspace(0, 2 * math.pi, sides + 1); Z, T = np.meshgrid(z, a, indexing='ij'); Z, T = Z.ravel(), T.ravel(); d = np.stack([np.cos(T), np.sin(T), 0 * T], -1); o = 0 * T
    m = outward(M(axis(Z) + d * (girth(Z) - .10)[:, None], grid_faces(len(z), sides + 1)), d); m.at.update(uv=np.stack([T / 1.57, Z / (2 * TILE)], -1), dark=o, calm=o + .5, moss=o, nsdf=d); m.name = 'marrow'; return m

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
        h = i / n; c = m.copy(m.V + nr * (length * thick * sstep(.02, .85, full) * h)[:, None] - UP * (.30 * length * h * h) * full[:, None]); c.at['h'] = np.full(len(m.V), h); c.at['full'] = full; q = (full[m.Q] > .04).any(1); c.Q = c.Q[q]; out_.append(c)
    return drop_loose(join(out_))
