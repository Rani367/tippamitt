"""Leaves: thick felt paddles in the shape of Tip's tail, placed as instances."""
import math
import numpy as np
from shapes import A, M, fix_winding, grid_faces, lin, sstep, unit
from wood import UP, Limb, rad, wob

def leaf(fine=True):
    """One leaf, 1 long, growing along +y with its face to +z. tint.x runs along it, tint.y across."""
    y = [0, .08, .22, .38, .55, .71, .84, .935, .985] if fine else [0, .14, .34, .56, .75, .90, .98]; w = np.interp(y, [0, .08, .22, .38, .55, .68, .78, .87, .935, .985], [.030, .036, .100, .188, .252, .275, .262, .210, .140, .058])
    a = [(-1, 0), (-.55, 1), (0, .52), (.55, 1), (1, 0), (0, -.75)] if fine else [(-1, 0), (0, .85), (1, 0), (0, -.6)]
    V, at = [], []
    for y_, w_ in zip(y, w):
        th = .034 + .020 * min(1, w_ / .2)
        for x, z in a: V.append((x * w_, y_, z * th + .55 * w_ * abs(x) ** 2 * .5 - .26 * y_ ** 2)); at.append((y_, abs(x), 0))
    n, k = len(y), len(a); V += [(0, 1.0, -.255)]; at += [(1, .6, 0)]; Q = grid_faces(n, k, False, True)[:, ::-1]; b = (n - 1) * k; i = np.arange(k); T = np.stack([b + (i + 1) % k, b + i, i * 0 + len(V) - 1], -1)[:, ::-1]
    m = fix_winding(M(V, Q, T)); m.at['tint'] = np.array(at, float); return m

SHADES = [lin(c) for c in ('#23565C', '#2B7369', '#2F8F7A', '#3E8E8C', '#4C7A94', '#73AE97')]

class Leaves:
    """A list of places: where, which way, how large, which shade."""
    def __init__(s, seed=5): s.r = np.random.default_rng(seed); s.items = []
    def add(s, at, along, face, size, shade=None, fine=True, group='tree'):
        y = unit(np.asarray(along, float)); z = np.asarray(face, float); z = z - y * (z @ y); z = unit(z) if np.linalg.norm(z) > 1e-4 else unit(np.cross(y, A(1, .3, .2))); x = np.cross(y, z)
        T = np.eye(4); T[:3, 0], T[:3, 1], T[:3, 2] = x * size * s.r.uniform(.92, 1.12), y * size, z * size; T[:3, 3] = at
        if shade is None: shade = s.r.choice(6, p=[.18, .24, .22, .16, .10, .10])
        c = SHADES[shade] if isinstance(shade, (int, np.integer)) else shade; s.items.append((T, c * s.r.uniform(.86, 1.14), {True: 0, False: 1}.get(fine, fine) if isinstance(fine, bool) else fine, group))
    def spray(s, at, d, n, size, spread=(28, 82), droop=.42, fine=True, light=None, group='tree'):
        """Leaves around the end of a twig: small ones ahead, large ones hanging around it."""
        d = unit(np.asarray(d, float)); a = unit(np.cross(d, UP) + A(1e-3, 0, 0)); b = np.cross(a, d); turn = s.r.uniform(0, 6.28)
        for i in range(n):
            t = (i + .5) / n; o = rad(spread[0] + (spread[1] - spread[0]) * t ** .7 + s.r.uniform(-7, 7)); g = turn + i * 2.4 + s.r.uniform(-.25, .25); side = a * math.cos(g) + b * math.sin(g)
            v = d * math.cos(o) + side * math.sin(o) - UP * droop * t; s.add(np.asarray(at) - d * size * .42 * t, v, d * .9 + UP * .75 - side * .2, size * (.62 + .46 * t) * s.r.uniform(.9, 1.1), light, fine, group)

# ------------------------------------------------------------------ foliage
def spray_map(N=512, over=2):
    """A rosette of paddles on a card. R: form, light on top and dark at the root. G: a shade of its own for every leaf. B: the outline."""
    n = N * over; r = np.random.default_rng(17); y, x = (np.mgrid[0:n, 0:n] + .5) / n - .5; H, G, B = np.full((n, n), .30), np.full((n, n), .5), np.zeros((n, n))
    rings = [(9, .150, .330, .0), (8, .085, .320, .35), (6, .010, .300, .5)]
    for lay, (many, start, long, turn) in enumerate(rings):
        for i in r.permutation(many):
            a = (i + turn) / many * 2 * math.pi + r.uniform(-.20, .20); q = long * r.uniform(.84, 1.03); w = q * r.uniform(.54, .64); u = x * math.cos(a) + y * math.sin(a) - start; v = -x * math.sin(a) + y * math.cos(a) + .5 * r.normal() * u * u; k = np.clip(u / q, 0, 1)
            half = w / 2 * np.interp(k, [0, .10, .28, .48, .68, .84, .94, 1], [.16, .26, .62, .90, 1., .80, .50, 0]); e = np.abs(v) / np.maximum(half, 1e-5); on = (e < 1) & (u > 0) & (u < q)
            shade = (.30 + .52 * k + .10 * lay) * (.62 + .38 * np.sqrt(np.clip(1 - e ** 2.4, 0, 1))) - .10 * np.exp(-(e * 6) ** 2) * (1 - k); near = np.exp(-np.clip((e - 1) * half, 0, 1) / .010) * (u > 0) * (u < q) * ~on; H = np.where(on, shade, H * (1 - .35 * near)); G = np.where(on, r.uniform(), G); B = np.where(on, 1., B)
    img = np.stack([np.clip(H, 0, 1), G, B], -1); return img.reshape(N, over, N, over, 3).mean((1, 3))

class Cards:
    """Foliage as cushions: cards that carry a rosette each and share the round shape of their cushion, so that light falls on them as on something soft."""
    def __init__(s, seed=8): s.r = np.random.default_rng(seed); s.V, s.N, s.C, s.L = [], [], [], []
    def card(s, at, face, size, soft, colour, low):
        z = unit(face); x = unit(np.cross(z, unit(s.r.normal(size=3)))); y = np.cross(z, x); h = size / 2
        s.V.append(np.stack([at - x * h - y * h, at + x * h - y * h, at + x * h + y * h, at - x * h + y * h])); s.N.append(unit(soft + z * max(0, .45 - float(soft @ z)))); s.C.append(colour); s.L.append(low)
    def puff(s, c, r, leaf, colour, flat=.82, much=1., back=.5, whole=None, turn=.45):
        """One cushion. turn: how far the cards look towards the camera, which fills the shape with fewer of them. whole: middle and radius of the crown it belongs to, for shade that runs across all of it. Returns its dark inside."""
        c = np.asarray(c, float); size = leaf * 2.15; n = max(5, int(much * 4 * math.pi * r * r * flat / (size * size) * 3.1)); i = np.arange(n) + .5; z = 1 - 1.86 * i / n; q = np.sqrt(1 - z * z); g = i * 2.39996 + s.r.uniform(0, 6)
        for d in np.stack([q * np.cos(g), q * np.sin(g), z], -1):
            d = unit(d + s.r.normal(size=3) * .16)
            if d[1] > back: continue
            p = c + d * A(1, 1, flat) * r * s.r.uniform(.80, 1.04); f = unit(d + A(0, -1, .1) * turn + s.r.normal(size=3) * .34); f = unit(A(f[0], min(f[1], -.60), f[2])); w = .5 - .5 * d[2]
            if whole: w = .45 * w + .55 * np.clip(.5 - .62 * (p[2] - whole[0][2]) / whole[1], 0, 1)
            s.card(p, f, size * s.r.uniform(.82, 1.18), unit(d * A(1, 1, 1 / flat) + f * .22), colour * s.r.uniform(.88, 1.12), w)
        return c, r * .74, flat
    def bunch(s, c, r, leaf, colour, flat=.80, much=1., back=.5, extra=5, turn=.45):
        """A crown of several cushions that lean on each other."""
        c = np.asarray(c, float); out_ = [s.puff(c + UP * r * .16, r * .66, leaf, colour, flat, much, back, (c, r), turn)]; g = s.r.uniform(0, 6)
        for i in range(extra):
            a = g + i * 6.283 / extra + s.r.uniform(-.3, .3); q = r * s.r.uniform(.34, .50)
            if math.sin(a) * .5 > back: continue
            k = s.puff(c + A(math.cos(a) * (r - q) * 1.12, math.sin(a) * (r - q), s.r.uniform(-.34, .10) * r), q, leaf, colour * s.r.uniform(.90, 1.10), flat, much, back, (c, r), turn)
            if turn < 1 and q > .8: out_.append(k)
        return out_
    def mesh(s, name):
        n = len(s.V); m = M(np.concatenate(s.V), np.arange(4 * n).reshape(-1, 4)); m.at.update(uv=np.tile(A((0, 0), (1, 0), (1, 1), (0, 1)), (n, 1)), soft=np.repeat(np.array(s.N), 4, 0), base=np.repeat(np.array(s.C), 4, 0), low=np.repeat(np.array(s.L), 4)); m.name = name; return m

def tuft(L, at, seed, size=1., n=8, face=-90, wide=300, shade=None, fine=False, group='fern', slim=.55):
    """A plant on the ground: paddles that arch out from one point, short ones in front."""
    r = np.random.default_rng(seed)
    for i in range(n):
        a = rad(face + ((i * .618) % 1 - .5) * wide + r.uniform(-9, 9)); d = A(math.cos(a), math.sin(a), 0); up = r.uniform(1.3, 2.6); v = unit(d + UP * up); L.add(np.asarray(at, float) + d * .05 * size, v, UP - d * .5 * up, size * r.uniform(.75, 1.1), shade, fine, group); L.items[-1][0][:3, 0] *= slim
