"""What stands around the tree: ground, neighbours, and the canopy that shows once we are above it."""
import math
import numpy as np
from shapes import A, M, fix_winding, grid_faces, join, lin, spline, sstep, tube, unit
from leaves import Cards
from wood import UP, TILE, outward, rad, wob

def height(x, y):
    """The forest floor."""
    p = np.stack([x, y, 0 * x], -1); d = np.hypot(x, y); return .16 * wob(p, .55, 41) * sstep(1.5, 5, d) + .30 * np.exp(-(d / 2.7) ** 2) + .5 * wob(p, .16, 42) * sstep(6, 16, d) - .012 * np.maximum(-y - 4, 0) ** 2 * (y > -14)

def ground():
    """A dish of soft earth, finer where we stand."""
    r = np.r_[0, np.linspace(.9, 6, 19), 6 * 1.27 ** np.arange(1, 16)]; a = np.linspace(0, 2 * math.pi, 50, endpoint=False); R, T = np.meshgrid(r, a, indexing='ij'); x, y = (R * np.cos(T)).ravel(), (R * np.sin(T)).ravel(); y = y - .9
    V = np.stack([x, y, height(x, y)], -1); near = sstep(9, 5, R.ravel()); V[:, 2] += near * (.085 * wob(V, 1.9, 45) + .045 * np.abs(wob(V, 3.6, 46))) * sstep(.55, 1.2, np.hypot(x + 2.25, y + 1.95)); m = outward(M(V, grid_faces(len(r), len(a), False, True)), UP); n = m.normals(); n[:50] = UP; m.at.update(nsdf=n, moss=np.clip(.60 + .55 * wob(V, .9, 43) + .25 * wob(V, 2.6, 44), 0, 1)); m.name = 'ground'; return m

def lawn(m, centre, reach):
    """How mossy the ground is right around a place."""
    return np.clip(m.at['moss'] * 1.25, 0, 1) * sstep(reach, reach * .5, np.linalg.norm(m.V[:, :2] - np.asarray(centre)[:2], axis=1))

def neighbour(x, y, r, tall, seed, sides=14):
    g = np.random.default_rng(seed); z0 = float(height(np.array([x]), np.array([y]))[0]) - .5; lean = g.uniform(-.045, .045, 2); zs = np.r_[0, .45, .95, 1.7, 3.4, tall * .35, tall * .6, tall * .85, tall]
    R = r * np.interp(zs, [0, .45, .95, 1.7, 3.4, tall], [2.9, 1.95, 1.42, 1.14, 1., .42]); ph = g.uniform(0, 6, 2); C = np.stack([x + lean[0] * zs + .25 * r * np.sin(zs / 5 + ph[0]), y + lean[1] * zs + .25 * r * np.cos(zs / 6 + ph[1]), z0 + zs], -1)
    m = fix_winding(tube(C, R, sides, up=A(0, 1, 0))); k = np.arange(sides); a = np.r_[np.tile(k / sides * 3, len(zs)), 0, 0]; v = np.r_[np.repeat(zs, sides), zs[0], zs[-1]] / (2 * TILE); q = np.arange(len(zs) * sides); f_ = k[q % sides] / sides * 2 * math.pi; w = 1 + (.20 * np.cos(3 * f_ + ph[0]) + .16 * np.cos(5 * f_ + ph[1])) * np.exp(-zs[q // sides] / 1.1)
    c = C[q // sides]; away = m.V * 0; away[q] = m.V[q] - c; m.V[q] = c + (m.V[q] - c) * w[:, None]; m = outward(m, away); m.at.update(uv=np.stack([a, v], -1), dark=0 * a, calm=0 * a, moss=np.clip(np.exp(-v * 2 * TILE / 1.6) * 1.1 - .1, 0, 1)); return m, C[-1]

MIST = [lin(c) for c in ('#2A5A66', '#33706F', '#3B7F7C', '#47788C', '#4E7898', '#4F8C88')]
def blob(c, r, seed, nu=12, nv=7, flat=.8):
    """The inside of a cushion of leaves, so that no gap shows the sky."""
    a = np.arange(nu + 1) / nu * 2 * math.pi; b = np.linspace(-.5, .5, nv) * math.pi; Bv, T = np.meshgrid(b, a, indexing='ij'); d = np.stack([np.cos(Bv) * np.cos(T), np.cos(Bv) * np.sin(T), np.sin(Bv)], -1).reshape(-1, 3); V = d * A(1, 1, flat) * r * (1 + .06 * wob(d * 1. + seed, 2.4, 53))[:, None]
    m = outward(M(V + np.asarray(c), grid_faces(nv, nu + 1)), d); m.at.update(uv=np.stack([V[:, 0] / 6 + seed * .3, (V[:, 2] + .7 * V[:, 1]) / 6], -1), low=sstep(.6, -.9, d[:, 2]), hue=np.zeros(len(V))); return m

def pillow(c, r, nu=9, nv=6):
    """A cushion of moss in the crook of a bough."""
    m = blob(c, r, 4, nu, nv, .62); d = unit(m.V - np.asarray(c)); z = np.zeros(len(d)); m.at.update(uv=m.at['uv'], dark=z, calm=z + 1, moss=z + 1, nsdf=d); m.name = 'pillow'; return m

# x, y, thickness, height. Kept calm behind the words, with one large friend on either side of the tree.
TREES = [(-11.5, 13, .95, 27), (-6.4, 20, .80, 25), (-17.5, 21, 1.15, 29), (-2.6, 28, .85, 27), (-12, 32, .95, 26), (-22, 33, 1.1, 28), (4.6, 17, .75, 24), (9.4, 12, 1.05, 28), (8.2, 26, .9, 27), (14.5, 21, .85, 25), (18, 31, 1.1, 29), (1.8, 39, 1.0, 28), (-6.5, 44, 1.0, 27), (11, 42, .9, 26), (-17, 46, 1.1, 28), (-29, 45, 1.2, 28), (23, 45, 1.1, 27), (17, 11, 1.0, 27), (-20, 11, 1.0, 26), (-31, 24, 1.1, 27), (28, 23, 1.0, 27)]

def woods():
    """Trunks and crowns of the neighbours."""
    T, C, B = [], Cards(21), []; g = np.random.default_rng(77)
    for i, (x, y, r, tall) in enumerate(TREES):
        m, top = neighbour(x, y, r, tall, i, 15 if y < 30 else 9); T.append(m); w = (8.2 + 2.6 * r * g.uniform(.8, 1.2)) * .58; c = MIST[g.integers(6)]; leaf = 1.05 + y * .012; B += C.bunch(top - UP * .6, w, leaf, c, .78, .55, .3, 5 if y < 24 else 4, 1.1)
        for j in range(2 if y < 24 else 1): a = g.uniform(3.4, 6.0); q = w * g.uniform(.34, .50); B += C.bunch(top + A(math.cos(a) * w * .95, math.sin(a) * w * .7, -w * g.uniform(.75, 1.25)), q, leaf, c * .92, .74, .55, .3, 3, 1.1)
    t = join(T); t.name = 'neighbours'; return t, C, B

def canopy(C, B):
    """The roof of the forest once we are above it: row behind row of round crowns, to the edge of what we can see."""
    g = np.random.default_rng(78); d = 40.
    while d < 230:
        wide = 8.4 * (d / 40) ** .50; step = math.degrees(wide * .98 / d)
        for t in np.arange(-48, 48, step):
            a = rad(90 + t + g.uniform(0, 1) * step); e = d * g.uniform(.94, 1.08); w = wide * g.uniform(.80, 1.35); top = 28. + g.uniform(-2.6, 2.6) + 3.0 * math.sin(a * 3.1 + d / 40) + d * .030; c = A(e * math.cos(a), e * math.sin(a), top - w * .5); hue = MIST[g.integers(6)] * g.uniform(1.15, 1.75); leaf = 1.05 * (d / 34) ** .75
            if d < 80: B += C.bunch(c, w * .62, leaf, hue, .84, .55, .25, 4, 1.1)
            else: B.append(C.puff(c, w * .58, leaf, hue, .84, .6, .1, (c, w * .6), 1.1))
        d *= 1.21

def acorn(sides=7):
    """One acorn for the store in the trunk."""
    P = [(0, -.03), (.03, 0), (.115, .09), (.150, .23), (.182, .235), (.165, .33), (.025, .385), (.02, .46), (0, .465)]; a = np.arange(sides) / sides * 2 * math.pi; V = np.array([(r * math.cos(t), r * math.sin(t), z) for r, z in P for t in a]); m = outward(M(V, grid_faces(len(P), sides, False, True)), V * A(1, 1, 0) + 1e-6); m.at['base'] = np.where(V[:, 2:] < .232, lin('#C09A6C'), lin('#7B5A4C')); m.at['gloss'] = np.ones(len(V)); return m

def mushroom(s, lean, cap, sides=10):
    """A soft little cap on a cream stem, in the colours of Tip's belly and cheeks."""
    P = [(.085, -.10, 0), (.075, .06, 0), (.060, .22, 0), (.066, .30, 0), (.20, .285, 0), (.265, .285, 1), (.285, .325, 1), (.255, .405, 1), (.165, .475, 1), (.06, .505, 1), (0, .508, 1)]; a = np.arange(sides) / sides * 2 * math.pi
    V = np.array([(r * math.cos(t), r * math.sin(t), z) for r, z, _ in P for t in a]); m = outward(M(V, grid_faces(len(P), sides, False, True)), np.array([(math.cos(t), math.sin(t), 0 if z < .3 else -1. if 0 < i < 5 else .8) for i, (r, z, _) in enumerate(P) for t in a])); k = np.repeat([c for *_, c in P], sides)[:, None]; h = np.repeat([z for _, z, _ in P], sides)[:, None]
    m.at['base'] = np.where(k > .5, lin(cap) * (.72 + .55 * np.clip((h - .28) / .22, 0, 1)), np.where(h > .25, lin('#B99C8A'), lin('#D9C9B4') * (.62 + 1.2 * np.clip(h, 0, .3)))); m.at['gloss'] = np.zeros(len(V)); m.V = m.V * s; m.V[:, :2] += np.maximum(m.V[:, 2:] / s, 0) ** 1.5 * np.asarray(lean) * s; return m

def stone(x, y, r, seed):
    """Rounded by a thousand years, half sunk into the ground, with moss on its back."""
    g = np.random.default_rng(seed); m = blob((x, y, float(height(np.array([x]), np.array([y]))[0]) + r * .12), r, seed, 9, 6, g.uniform(.50, .66)); a = g.uniform(0, 3.14); d = m.V - m.V.mean(0); c, s = math.cos(a), math.sin(a); along = d[:, 0] * c + d[:, 1] * s; m.V += along[:, None] * A(c, s, 0) * g.uniform(.1, .4); n = m.normals()
    top = sstep(.45, .85, n[:, 2] + .3 * wob(m.V, 4., 61))[:, None]; m = M(m.V, m.Q, m.T, base=lin('#6E7488') * g.uniform(.75, 1.05) * (1 - top) + lin('#4B7A70') * top, gloss=np.zeros(len(m.V))); return m

def litter():
    """Mushrooms in two small families, and a few stones."""
    out_ = []; on = lambda x, y: float(height(np.array([x]), np.array([y]))[0])
    for x, y, s, lean, cap in [(-4.62, -.46, .92, (.10, -.1), '#9C8C98'), (-4.98, -.20, .66, (-.25, 0), '#B9A9A8'), (-4.38, -.78, .48, (.3, -.2), '#A99AA0'), (-5.22, -.52, .38, (-.2, -.2), '#9C8C98'), (1.30, -3.02, .74, (.18, -.1), '#9C8C98'), (1.68, -3.12, .52, (.35, 0), '#B9A9A8'), (1.02, -3.20, .40, (-.3, -.1), '#A99AA0')]: m = mushroom(s, lean, cap); m.V += A(x, y, on(x, y)); out_.append(m)
    return out_ + [stone(*q, i) for i, q in enumerate([(-3.75, .05, .30), (-4.05, .38, .19), (-6.15, -.10, .24), (-6.5, .12, .15), (2.35, -2.55, .26), (-1.05, -3.55, .15), (-2.0, .95, .34), (-9.1, 1.2, .5), (-7.9, .4, .2)])]
