"""Builds Tip's forest and renders it.

    node poses.ts poses.json
    blender --background --factory-startup --python build.py -- count
    blender --background --factory-startup --python build.py -- still poses.json out-%.png start,home 1620 1080 96
    blender --background --factory-startup --python build.py -- blend poses.json
    blender --background --factory-startup --python build.py -- export                (what the app draws, see README.md)
    python3 check.py raw/start.png start 0 dark 1080 720        (words.html puts the interface's words over a still)

METAL=1 renders on the graphics chip. The stops: start, stays, model, permissions, hello, try, home and climb.
For light mode: light (the start) and 'light stays', 'light model' and so on.

Everything is made here from numbers. Tip himself comes from ../tip/source and is not changed.
"""
import json, math, os, sys, time
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path[:0] = [HERE, os.path.join(HERE, '..', 'tip', 'source')]; sys.dont_write_bytecode = True
import bpy
bpy.ops.wm.read_factory_settings(use_empty=True)
import numpy as np
from mathutils import Matrix, Vector
import look, props, rig, scene
from shapes import A, M, join, lin, sstep, to_object, unit
import paint, yonder
from leaves import SHADES, Cards, Leaves, leaf, tuft
from wood import GAP, UP, Hole, Limb, Tree, axis, girth, out, rad, shells, wob

ARGS = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []

# ------------------------------------------------------------------ the seven stops
class Stop:
    """az: how far the camera has walked around. left, front: Tip's place from the middle of the trunk. tall: units seen from top to bottom. tree: where the trunk stands, as a share of the width."""
    def __init__(s, i, name, az, left, front, tall, feet, z=None, tree=.745): s.tree = tree; s.i, s.name, s.az, s.left, s.front, s.tall, s.feet = i, name, az, left, front, tall, feet; s.z = GAP * i if z is None else z; s.right = A(math.cos(rad(az)), math.sin(rad(az)), 0); s.back = A(-math.sin(rad(az)), math.cos(rad(az)), 0); s.trunk = axis(s.z), float((axis(s.z + 2) - axis(s.z - 2)) @ s.right / 4); s.seat = axis(s.z) * A(1, 1, 0) + UP * s.z - s.right * left - s.back * front

STOPS = [Stop(0, 'Start', 0, 2.02, 1.95, 7.3, .845, tree=.705), Stop(1, 'Stays here', 8, .10, 1.52, 8., .62, 6.5, tree=.735), Stop(2, 'Model', 16, 2.15, .60, 8., .70), Stop(3, 'Permissions', -2, 1.78, 1.0, 7.8, .70, tree=.80),
         Stop(4, 'Say hello', -14, 1.9, .9, 8., .73), Stop(5, 'Try it', 6, 1.80, 1.0, 8.2, .74, tree=.79), Stop(6, 'Home', 0, .55, 1.55, 7.8, .66, tree=.725)]
STOPS[6].seat[2] += .07; STOPS[0].seat[2] = float(yonder.height(*STOPS[0].seat[:2, None])[0]) + .02
HOLES = [Hole(STOPS[1].z - .05, -90 + 8 + 2, 2.35, 2.65, core=.22, lip=.21), Hole(STOPS[2].z + .5, -90 + 16 + 8, 1.35, 1.30, core=.55, lip=.20), Hole(STOPS[6].z - .06, -90 - 14, 2.3, 2.85, core=.22, lip=.24)]

def grow():
    """The limbs, and the leaves on them."""
    L, C = Leaves(), Cards(); limbs = []; g = np.random.default_rng(31)
    for k, (az, long, r, side) in enumerate([(-174, 5.4, .48, .7), (-104, 5.0, .42, .7), (-66, 4.6, .40, -.6), (-26, 5.6, .50, -.7), (18, 5.0, .46, .5), (70, 4.0, .42, -.3), (118, 4.4, .46, .4), (156, 4.6, .42, -.4)]):
        d, t = out(az), out(az + 90); fl = lambda q: float(yonder.height(*q[:2, None])[0]); P = []
        for a, h, q, w in [(.55, 1.9, .50, 0), (1.25, 1.02, r, .03), (1.85, .52, r * .92, .16), (2.7, .20, r * .74, .55), (long * .72, .06, r * .55, .30), (long * .88, -.02, r * .38, -.10), (long, -.10, r * .24, -.30), (long + .7, -.30, r * .14, -.35)]: x = d * a + t * side * w; P.append((*x[:2], h * (.62 if k in (3, 4) and a < 2 else 1) + (fl(x) if a > 1 else 0), q))
        limbs.append(Limb(P, 26, .75, 'root'))
        if k in (1, 3, 4): x, v, q = limbs[-1].at(.44); s_ = np.cross(UP, v) * (-1 if k == 3 else 1); P = [(*x, q * .8), *((*(y := x + v * c + s_ * e)[:2], fl(y) + h, q * f) for c, e, h, f in [(.5, .35, .04, .62), (1.1, .9, .0, .42), (1.6, 1.1, -.08, .24), (2.1, 1.5, -.25, .14)])]; limbs.append(Limb(P, 14, .4, 'root'))
    def twig(p, d, long, r, n, size, bend=.0, **k):
        d = unit(np.asarray(d, float)); a = np.asarray(p, float); m = a + d * long * .55 + UP * bend * .4; e = a + d * long + UP * bend; limbs.append(Limb([(*a, r), (*m, r * .8), (*e, r * .5)], 6, .12, 'twig')); L.spray(e, unit(e - m), n, size, **k); return e
    def sprig(c, r, leaf=.44, along=None, dim=1.):
        """A few small tufts in a loose row, never one ball."""
        a = A(*g.normal(size=2), .1) if along is None else along; a = unit(a); t = unit(np.cross(a, UP) + 1e-6); k = green() * dim
        for f, s_, h, q in ((.45, .15, .0, .66), (-.55, .45, .16, .52), (-.35, -.55, -.12, .46), (1.25, -.10, -.16, .40)): C.puff(c + (a * f + t * s_ + UP * h) * r, r * q, leaf, k * g.uniform(.86, 1.14), .66, 1.45, .6)
    def fan(l, big, k):
        """Leaves in flat layers along the outer half of a limb, the way a cedar carries them."""
        mid = l.at(.86)[0] + UP * big * .2; c = green()
        for j, (t, s_, q, h) in enumerate([(1., 0, .66, .10), (.90, 1, .56, .46), (.82, -1, .54, -.06), (.70, 1, .46, .34), (.62, -1, .40, .14)][:5 if big > 1.5 else 4]):
            p, v, _ = l.at(t); side = unit(np.cross(v, UP)) * (1 if k % 2 else -1); r = q * big * g.uniform(.9, 1.12); inside.append(C.puff(p + side * s_ * big * .45 + UP * big * h + v * (big * .40 if t == 1 else 0), r, .56, c * g.uniform(.88, 1.12), .58, 1.3, .5, (mid, big)))
        for t in (.96, .74): p, v, _ = l.at(t); L.spray(p - UP * big * .15 + v * big * .5, v - UP * .5, 4, .62, fine=False)
    green = lambda: SHADES[g.choice([1, 2, 3, 5])] * g.uniform(.85, 1.1); inside = []; hold = lambda c, r, leaf=.62, **k: inside.extend(C.bunch(c, r, leaf, green(), **{'much': 1.25, **k}))
    # The boughs Tip stands on. Each has a bend of its own.
    for i in (2, 3, 4, 5):
        s = STOPS[i]; o = axis(s.z); d = s.seat - o; d[2] = 0; far = np.linalg.norm(d); d = unit(d); t = np.cross(UP, d); r = [0, 0, .46, .48, .42, .52][i]; w = [0, 0, .3, .25, -.25, .15][i]; top = s.z - r + .02
        beyond = [0, 0, 1.6, 2.1, 2.9, 3.7][i]; rise = [0, 0, .40, -.10, -.45, .12][i]; P = [(.30, -.95, r * 1.25, 0), (girth(s.z), -.42, r * 1.10, w * .5), (far, 0, r, w * .0), (far + beyond * .5, .02 + rise * .25, r * .74, -w * .5), (far + beyond, rise, r * .30, -w)]
        l = Limb([(*(o * A(1, 1, 0) + d * a + t * q)[:2], top + h, b) for a, h, b, q in P], 22, .55); limbs.append(l); e, v, _ = l.at(1.); L.spray(e, v + UP * .1, 5, .60); sprig(e + v * .15 - UP * .02, [.62, .78, .90, .80][i - 2], along=v, dim=.8 if i == 3 else 1.)          # quiet behind the last words of the guide
        p, v, _ = l.at(.86); q = twig(p, v * .5 + s.back * .9 + UP * .15, .8, .10, 4, .58, fine=False); sprig(q, [.50, .62, .72, .60][i - 2], along=v)
        p, v, _ = l.at(.80); q = twig(p - UP * .1, v * .7 - UP * .9 - s.back * .1, [.45, .85, .55, .40][i - 2], .07, 5, .56, fine=False, spread=(15, 70)); i in (3, 4) and sprig(q - UP * .1, .46)
    crook = [(axis(s.z) + unit((s.seat - axis(s.z)) * A(1, 1, 0)) * (girth(s.z) + .12) - UP * .10, .46) for s in STOPS[2:6]]
    # Limbs in between. An old tree grows them in clumps and leaves gaps: some rise, some hang, some fork, a few broke off long ago.
    # height, direction, length, thickness, rise, size of the leaf cushions, and a fork: where along the limb, how far it turns, its rise, its length, its cushions
    for k, (z, az, long, r, up, big, *fork) in enumerate([
            (3.7, 24, 2.7, .26, 1.5, 0), (5.0, 163, 5.0, .34, 1.2, 1.7), (9.3, 158, 7.0, .42, 1.6, 2.1, (.50, 34, .9, 2.4, 0)), (8.3, 8, 4.3, .38, 2.7, 1.7, (.42, -30, -.3, 2.3, 0)), (9.9, -12, 1.5, .24, .35, None),
            (15.7, -4, 6.9, .48, 2.9, 2.5, (.40, 26, .2, 3.1, 1.2)), (17.0, 172, 2.5, .24, 1.9, 0), (23.7, 150, 6.6, .38, 1.4, 2.2), (22.3, 22, 3.0, .27, 2.3, 0), 
            (28.2, 4, 7.3, .44, 1.5, 2.4, (.46, -24, 1.9, 2.8, 1.3)), (30.8, 168, 4.6, .32, 2.2, 0), (30.2, 112, 4.4, .30, 1.6, 1.3), (32.0, 34, 3.3, .27, -.35, 1.1), (35.0, 158, 6.7, .40, 1.9, 2.2, (.44, 30, 2.3, 2.6, 1.0)), (36.3, 12, 5.2, .36, 2.7, 1.5), (37.4, 48, 1.3, .22, .5, None)]):
        o = axis(z); d, t = out(az), out(az + 90); w = g.uniform(-.5, .5)
        if big is None: limbs.append(Limb([(*(o + d * a)[:2], z + h, b) for a, h, b in [(.3, -.4, r * 1.5), (girth(z), 0, r * 1.1), (girth(z) + long * .6, up * .8, r * .86), (girth(z) + long, up, r * .74)]], 10, .4)); continue
        l = Limb([(*(o + d * a + t * q)[:2], z + h, b) for a, h, b, q in [(.3, -.5, r * 1.25, 0), (girth(z), 0, r, .1), (girth(z) + long * .5, up * .30, r * .72, w), (girth(z) + long, up, r * .30, w * .3)]], 16, .5); limbs.append(l)
        e, v, _ = l.at(1.)
        if big: fan(l, big * 1.28, k)
        else: L.spray(e, v, 6, .70, fine=False); sprig(e + v * .2, .80, .52)
        for q, turn in ((.62, 1), (.82, -1))[:1 if big else 2]: p, v, _ = l.at(q); q_ = twig(p, v * .6 + np.cross(v, UP) * turn * .8 + UP * .35, 1.1, .09, 4, .66, .1, fine=False); big or sprig(q_, .62, .50)
        for at, turn, rise, far, leafy in fork:
            p, v, b = l.at(at); v = unit(v * A(1, 1, 0)); c, s_ = math.cos(rad(turn)), math.sin(rad(turn)); v = A(v[0] * c - v[1] * s_, v[0] * s_ + v[1] * c, 0); f = Limb([(*(p - v * .3), b * .85), (*(p + v * far * .45 + UP * rise * .3), b * .62), (*(p + v * far + UP * rise), b * .30)], 12, .32); limbs.append(f); e, v, _ = f.at(1.)
            if leafy: fan(f, leafy * 1.28, k + 1)
            else: L.spray(e, v, 5, .64, fine=False); sprig(e + v * .2, .74, .50)
    # The crown: boughs that open like a hand, and one great dome of leaves on them. It leaves the view from the hollow open.
    for k, (z, az, long, r, up) in enumerate([(42.4, -26, 6.4, .56, 3.6), (43.0, 30, 6.0, .56, 3.6), (43.6, 92, 4.4, .50, 4.0), (43.2, 160, 7.4, .60, 4.2), (44.4, -150, 4.6, .46, 4.6), (45.2, -78, 2.2, .40, 5.2), (46.4, 60, 1.6, .36, 5.4)]):
        o = axis(z); d, t = out(az), out(az + 90); w = g.uniform(-.5, .5); l = Limb([(*(o + d * a + t * q)[:2], z + h, b) for a, h, b, q in [(.1, -.9, r * 1.3, 0), (girth(z) * .9 + .3, .1, r, .1), (girth(z) + long * .5, up * .45, r * .72, w), (girth(z) + long, up, r * .40, w * .4)]], 18, .7); limbs.append(l)
        p, v, _ = l.at(.70); L.spray(p, v * .4 - UP * .7 + d * .4, 5, .70, fine=False, group='crown'); sprig(p - UP * .1, .7, .52)
    o = axis(44)
    for x, y, z, big in [(-1.0, .4, 52.6, 4.9), (4.0, .8, 51.2, 4.5), (-6.0, .4, 50.8, 4.5), (8.6, 1.2, 48.8, 3.8), (-10.2, 1.0, 48.6, 3.7), (-3.4, -2.8, 48.9, 3.3), (1.6, -3.0, 49.1, 3.2), (6.0, -2.2, 47.7, 2.9), (-7.6, -2.0, 47.3, 2.9), (1.4, 1.0, 56.4, 3.4), (-13.0, 1.4, 46.4, 2.5), (11.8, .8, 46.8, 2.6), (-4.4, 1.4, 54.8, 3.0), (6.4, 1.0, 54.0, 2.7)]:
        hold(A(o[0] + x, o[1] + y, z), big * 1.12, .92, flat=.76, much=.8, back=.35)
    for x, y, z, k in [(-8.4, .2, 45.0, 8), (-6.6, -1.0, 45.3, 9), (-4.6, -2.2, 45.7, 8), (-2.6, -2.9, 46.0, 8), (-.4, -3.0, 46.0, 7), (2.9, -2.4, 45.4, 8), (4.6, -1.2, 44.8, 8)]: p = A(o[0] + x, o[1] + y, z); limbs.append(Limb([(*(p + UP * 1.5 + A(.3, .4, 0)), .07), (*(p + UP * .8), .06), (*p, .04)], 6, .1, 'twig')); L.spray(p, A(.1, -.2, -1.), 6, .74, spread=(18, 74), droop=.2, fine=False, group='fringe'); sprig(p + UP * .35 + A(.1, .3, 0), .62, .50)
    # On the ground
    s_ = A(0, -1, 0); on = lambda x, y: float(yonder.height(np.array([x]), np.array([y]))[0])
    for x, y, s, n in [(-5.6, 1.6, 1.0, 9), (-4.7, 2.3, .8, 7), (2.7, -2.9, .85, 9), (3.5, -2.2, 1.05, 9), (5.4, .4, 1.1, 9), (-8.6, 3.4, 1.0, 8), (1.9, -3.6, .6, 7), (-3.4, 3.2, .7, 6), (6.6, 2.4, 1.2, 7)]: z = on(x, y); L.spray((x, y, z + .34 * s), UP + s_ * .15, 5, s * .62, spread=(12, 62), droop=.20, fine=x > -5.2 and y < 1, group='ground'); C.puff((x, y, z + .02), .58 * s, .40, green() * .9, .72, 1.5, .7); C.puff((x + .62 * s, y + .15, z - .04), .36 * s, .34, green() * .85, .7, 1.5, .7)
    for x, y, s, n, seed in [(-3.15, .75, 1.0, 13, 1), (-2.45, 1.45, .9, 10, 2), (-6.75, .55, .80, 13, 3), (-7.6, 1.5, .7, 10, 4), (2.55, -1.75, .70, 11, 5), (-10.2, 2.2, 1.0, 9, 8)]: tuft(L, (x, y, on(x, y) - .03), seed, s, n, shade=int(g.choice([1, 2, 3])))          # ferns
    for i in range(15):                                                              # little plants, one here and one there
        x, y = g.uniform(-7.4, 3.2), g.uniform(-2.9, 2.6)
        if math.hypot(x - STOPS[0].seat[0], y - STOPS[0].seat[1]) < 1.35 or math.hypot(x, y) < 2.3 or (x < -2.6 and y < -.9): continue
        tuft(L, (x, y, on(x, y) - .02), 20 + i, g.uniform(.24, .40), 5, shade=int(g.choice([2, 3, 5])), group='ground')
    for i in range(26):
        x, y = g.uniform(-7.2, 3.4), g.uniform(-3.3, 1.8)
        if math.hypot(x - STOPS[0].seat[0], y - STOPS[0].seat[1]) < 1.15 or math.hypot(x, y) < 2 or (x < -2.8 and y < -1.7): continue
        a = g.uniform(0, 6.28); L.add((x, y, on(x, y) + .09), (math.cos(a), math.sin(a) * .5, .18), UP * .8 + A(g.normal() * .3, -.75, 0), g.uniform(.26, .40), SHADES[4] * .9 if i % 3 else lin('#8B6A5E'), False, 'fallen')
    for l in limbs:                                                                  # no bough of the crown ends bare
        if l.blend == .7: e, v, _ = l.at(1.); inside.append(C.puff(e + v * .3, 1.35, .62, SHADES[2] * .95, .74, 1.2, .5)); C.puff(e - v * .9 + UP * .35, 1.0, .60, SHADES[1], .7, 1.2, .5)
    return Tree(limbs, HOLES), L, C, inside, crook

# ------------------------------------------------------------------ meshes into the scene
MADE, SKINS, WORLD = [], [], []                         # kept for export.py
def put(name, m, mat, coll):
    MADE.append((name, m.copy(), mat.name))
    n = m.at.pop('nsdf', None); m.at.pop('near', None); o = to_object(name, m, mat, coll)
    if n is not None: g = m.normals(); n = np.where(((n * g).sum(1) < .3)[:, None], g, n)          # points buried in a joint have no surface of their own
    if n is not None and name in ('tree', 'twig'): o.data.normals_split_custom_set_from_vertices(n.tolist())        # the true surface, so that skins meet without a seam
    return o

def near_seat(m, reach=2.7):
    """Only the moss around the places where Tip stands gets strands."""
    return m.at['moss'] * np.max([sstep(w, w * .6, np.linalg.norm((m.V - s.seat - s.right * (s.i == 0) * 1.6) * A(1, 1, 1.3), axis=1)) for s in STOPS for w in [reach + (s.i == 0) * 1.3]], 0)

def forest():
    t0 = time.time(); paint.materials(); P = paint.MATS; T, L, C, inside, crook = grow(); near = look.new_coll('Tree'); far = look.new_coll('Forest'); green = look.new_coll('Leaves'); n = {}
    def fine(p):
        """Dense where the camera stops and on the edges of the hollows, sparse at the back."""
        k = np.max([.55 + .45 * sstep(.35, .15, np.abs(h.parts(p)[0])) - .9 * (h.parts(p)[1] > .5) for h in HOLES], 0) * (p[:, 1] < 1); return np.clip(np.maximum(k, .5) * sstep(1.2, -.2, p[:, 1] - axis(p[:, 2])[:, 1]) * sstep(50, 44, p[:, 2]), 0, 1)
    skins = [T.skin(.135, 33800, fine)] + [T.tip(l, *((9, .30) if l.kind != 'twig' else (4, .34))) for l in T.limbs]; print('skins', round(time.time() - t0, 1), 's')
    n['tree'] = skins[0].tris(); n['ends and twigs'] = sum(s.tris() for s in skins[1:]); fuzz = [m for m in (shells(s, .13, 5, near_seat(s)) for s in skins if s.name == 'tree') if m.tris()]
    for c, r in crook: k = yonder.pillow(c, r); skins.append(k); fuzz.append(shells(k, .12, 5, k.at['moss'])); n['ends and twigs'] += k.tris()
    for s in skins: c = s.copy(); c.name = s.name; SKINS.append((c, near_seat(s) if s.name == 'tree' else s.at['moss'] if s.name == 'pillow' else np.zeros(len(s.V)), .13 if s.name == 'tree' else .12)); put(s.name, s, P['bark'], near)
    floor = yonder.ground(); mossy = yonder.lawn(floor, STOPS[0].seat + A(.2, -.2, 0), 4.2); WORLD[:] = [T, L, floor.copy(), mossy]; lawn = shells(floor, .11, 5, mossy); n['moss shells'] = sum(m.tris() for m in fuzz) + lawn.tris(); n['ground'] = floor.tris()
    for m in fuzz: put('moss shells', m, P['moss shells'], near)
    put('lawn', lawn, P['lawn shells'], near); core = lambda B: join([yonder.blob(c, r, i, 8 if r > 1.2 else 6, 5, f) for i, (c, r, f) in enumerate(B)])
    for a, b in ((C.mesh('foliage'), P['spray']), (core(inside), P['inside'])): n['foliage' if a.at.get('soft') is not None else 'foliage, inside'] = a.tris(); put('foliage', a, b, near)
    h = HOLES[1]; seeds = [M(yonder.acorn().V * .92 @ np.array(Matrix.Rotation(r, 3, 'Y')).T + h.d * (girth(h.z) - .12 - .10 * (row % 2)) + axis(h.z + .1) * A(1, 1, 0) + h.t * ((i - (cnt - 1) / 2) * .285) + UP * (h.z + .12 + row * .24), yonder.acorn().Q, base=yonder.acorn().at['base'], gloss=yonder.acorn().at['gloss']) for row, cnt in enumerate((4, 3, 2, 1)) for i, r in zip(range(cnt), (1.0, -.7, .5, -1.2))]; a = join(seeds + yonder.litter()); a.name = 'small things'; n[a.name] = a.tris(); put(a.name, a, P['acorn'], near)
    put('ground', floor, P['ground'], far); a, W, B = yonder.woods(); F = Cards(22); yonder.canopy(F, B); b = join([yonder.blob(c, r, i, *((7, 5) if c[1] < 48 else (5, 4)), f) for i, (c, r, f) in enumerate(B)]); b.name = 'canopy, inside'
    for m, k in ((a, 'far bark'), (W.mesh('crowns'), 'spray'), (F.mesh('canopy'), 'spray'), (b, 'inside')): n[m.name] = m.tris(); put(m.name, m, P[k], far)
    for o in far.objects: o.visible_shadow = o.name == 'ground'                      # the neighbours do not stand in the light
    sunlit = look.new_coll('Sunlit'); SUNLIT.append(sunlit)                          # the sun stays off the crowns behind the words, so that they keep quiet
    sunlit.children.link(green)
    for o in [*near.objects, *far.objects]:
        if o.name not in ('crowns', 'neighbours', 'canopy', 'foliage'): sunlit.objects.link(o)
    me = []
    for f, l in (('leaf', leaf(True)), ('leaf, plain', leaf(False))): o = to_object(f, l, P['leaf'], green); me.append((o.data, l.tris())); bpy.data.objects.remove(o)
    for i, (X, c, f, grp) in enumerate(L.items):
        d, t = me[f]; o = bpy.data.objects.new(grp, d); o.matrix_world = Matrix(X.tolist()); o.color = (*c, 1); green.objects.link(o); n['leaves, ' + grp] = n.get('leaves, ' + grp, 0) + t
    n['leaves, how many'] = len(L.items); total = sum(v for k, v in n.items() if k != 'leaves, how many')
    for k, v in n.items(): print(f'{k:24}{v:8}')
    print(f"{'ALL TRIANGLES':24}{total:8}  built in {time.time() - t0:.1f} s"); return T, L

def leaves_above(seat, sun, m, right, back):
    """Soft shade from leaves we never see: a sheet with holes, between the sun and the place. Tip keeps his light."""
    old = bpy.data.objects.get('shade')
    if old: bpy.data.objects.remove(old)
    if not m: return
    y = unit(sun); x = unit(np.cross(UP, y)); z = np.cross(y, x); r = np.random.default_rng(round(m.get('seed', 3))); V, F = [], []
    def blot(c, s): k = len(V); V.extend(tuple(c + x * s * math.cos(t) * r.uniform(.7, 1.2) + z * s * math.sin(t) * r.uniform(.7, 1.2)) for t in np.linspace(0, 6.28, 9)[:-1]); F.append(tuple(range(k, k + 8)))
    for a, b, s in m.get('on', []): blot(seat + right * a + back * b + y * m.get('far', 14), s)                # where the buttons are, the ground stays in the shade
    for _ in range(round(m['n'])):
        a, b = r.uniform(-m['wide'], m['wide']), r.uniform(-m['wide'], m['wide']); s = r.uniform(.45, 1.15) * m.get('size', 1)
        if math.hypot(a - m.get('x', 0), b - .7) < s + m.get('clear', 1.2): continue
        blot(seat + y * m.get('far', 14) + x * a + z * b, s)
    me = bpy.data.meshes.new('shade'); me.from_pydata(V, [], F); o = bpy.data.objects.new('shade', me); bpy.context.scene.collection.objects.link(o); o.visible_camera = o.visible_diffuse = o.visible_glossy = o.visible_transmission = False; me.materials.append(paint.MATS['far bark'])

# ------------------------------------------------------------------ Tip
PARTS, SUNLIT = {}, []
def tip(poses, name, seat, yaw):
    """Tip in one of the app's poses, standing at a place and turned to the camera."""
    if not PARTS: look.materials(); PARTS['tip'], PARTS['held'] = rig.parts(), props.props()
    coll = look.new_coll('Tip'); paint.only(coll, SUNLIT[0]); scene.show(coll, PARTS['tip'], poses[name], PARTS['held']); X = Matrix.Translation(Vector(seat)) @ Matrix.Rotation(rad(yaw), 4, 'Z')
    for o in coll.objects: o.matrix_world = X
    return coll

# ------------------------------------------------------------------ camera
FOV = 33.
def camera(s, w, h, tree=None, pitch=4., tall=None, z=None, eye=None, fov=FOV):
    """The trunk stays at one share of the width, whatever the shape of the window."""
    tree = tree or s.tree
    if w / h < 1.46 and not tall: tree += .055                       # a narrow window keeps its room for the words
    tall = tall or s.tall; o = axis(s.z); D = tall / 2 / math.tan(rad(FOV / 2)); c = o * A(1, 1, 0) - s.right * (tree - .5) * tall * w / h + UP * (s.z + (s.feet - .5) * tall if z is None else z); fwd = unit(s.back * math.cos(rad(pitch)) + UP * math.sin(rad(pitch))); at = c - fwd * D
    cam = bpy.data.objects.get('camera')
    if not cam: cam = bpy.data.objects.new('camera', bpy.data.cameras.new('camera')); bpy.context.scene.collection.objects.link(cam); bpy.context.scene.camera = cam
    if eye: at = A(*eye); fwd = unit(A(0, math.cos(rad(pitch)), math.sin(rad(pitch))))          # one picture of the whole tree, seen from where a person would stand
    cam.data.sensor_fit = 'VERTICAL'; cam.data.angle = rad(fov); cam.data.clip_start, cam.data.clip_end = .5, 600; cam.location = Vector(at); cam.rotation_euler = Vector(fwd).to_track_quat('-Z', 'Y').to_euler(); return at

def facing(at, seat, off=14):
    """Turns Tip so that the camera sees him from a little to his left, as in the app."""
    d = at - seat; return math.degrees(math.atan2(d[1], d[0])) + 90 - off

from hours import HOURS

def render(path, w, h, samples, part=None):
    sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.view_settings.view_transform = 'Standard'; sc.view_settings.look = 'None'; sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = w, h, 100; sc.render.image_settings.file_format = 'PNG'; sc.render.filepath = path; sc.render.film_transparent = False
    sc.render.use_border = sc.render.use_crop_to_border = bool(part)
    if part: sc.render.border_min_x, sc.render.border_min_y, sc.render.border_max_x, sc.render.border_max_y = part[0], 1 - part[3], part[2], 1 - part[1]
    c = sc.cycles; c.samples = samples; c.use_adaptive_sampling = True; c.adaptive_threshold = .03; c.use_denoising = True; c.denoiser = 'OPENIMAGEDENOISE'; c.max_bounces, c.diffuse_bounces, c.glossy_bounces, c.transmission_bounces, c.transparent_max_bounces = 5, 3, 1, 2, 40; c.caustics_reflective = c.caustics_refractive = False; c.device = 'CPU'
    if os.environ.get('METAL') == '1':
        pr = bpy.context.preferences.addons['cycles'].preferences; pr.compute_device_type = 'METAL'; pr.get_devices(); c.device = 'GPU'
        for d in pr.devices: d.use = d.type != 'CPU'
    t = time.time(); bpy.ops.render.render(write_still=True); print(f'{path} {w}x{h} in {time.time() - t:.0f} s', flush=True)

def still(poses, name, path, w, h, samples, part=None):
    m = HOURS[name]; s = STOPS[m['stop']]; cam = m.get('camera', {}); at = camera(s, w, h, **cam)
    if 'eye' not in cam: edge = cam.get('tree', s.tree) - .5 + .055 * (w / h < 1.46); m = {**m, 'glow at': (m['glow at'][0] + 3 * (w / h < 1.46) + math.degrees(math.atan(edge * w / h * 2 * math.tan(rad(FOV / 2)))) - 12.3, m['glow at'][1])}          # the glow keeps to the tree in every window
    sun = paint.hour(m, s.seat, s.right, s.back, s.trunk); leaves_above(s.seat, sun, m.get('shade'), s.right, s.back); c = tip(poses, m['pose'], s.seat, facing(at, s.seat, m.get('turn', 14))) if m.get('pose') else None; render(path, w, h, samples, part)
    if c: look.drop(c)

if ARGS:
    forest(); paint.world(); paint.lamps(); paint.LAMPS['sun'].light_linking.receiver_collection = SUNLIT[0]
    if ARGS[0] == 'still':
        P = json.load(open(ARGS[1]))
        for name in ARGS[3].split(','): still(P, name, ARGS[2].replace('%', name), *map(int, ARGS[4:7]), tuple(map(float, ARGS[7].split(','))) if len(ARGS) > 7 else None)
    if ARGS[0] == 'export': sys.modules['build'] = sys.modules['__main__']; import export; export.run('quick' in ARGS, 'keep' in ARGS)
    if ARGS[0] == 'blend':                                                           # one camera for every stop, the hour and Tip of the first
        for s, name in zip(STOPS, ('start', 'stays', 'model', 'permissions', 'hello', 'try', 'home')): camera(s, 1080, 720, **HOURS[name].get('camera', {})); o = bpy.data.objects['camera'].copy(); o.name = f'{s.i + 1} {s.name}'; bpy.context.scene.collection.objects.link(o)
        m = HOURS['start']; s = STOPS[0]; at = camera(s, 1080, 720, **m['camera']); leaves_above(s.seat, paint.hour(m, s.seat, s.right, s.back, s.trunk), m['shade'], s.right, s.back); tip(json.load(open(ARGS[1])), 'start', s.seat, facing(at, s.seat)); sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.view_settings.view_transform = 'Standard'; sc.render.resolution_x, sc.render.resolution_y = 1620, 1080
        for i in bpy.data.images:
            if i.source in ('GENERATED', 'FILE') and i.has_data and not i.packed_file: i.pack()
        bpy.context.preferences.filepaths.save_version = 0; bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, 'forest.blend'), compress=True)
