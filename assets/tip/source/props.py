"""What Tip can hold, in the same soft, chunky style. Each is built around its middle, seen from -Y."""
from shapes import *
from rig import Part

DUSK, FOG_L, FERN, NUT, CAP = lin("#27324E"), lin("#DCE5EF"), lin("#2F8F7A"), lin("#D9A066"), lin("#8A5A3C")

def solid(m, colour, gloss=.2, knit=0):
    n = len(m.V); m.at.update(base=np.broadcast_to(colour, (n, 3)).copy(), gloss=np.full(n, gloss), kind=np.full(n, float(knit))); return m

def lathe(profile, sides=22):
    """Turns a list of (radius, height) about Z, bottom to top."""
    a = np.linspace(0, 2 * math.pi, sides, endpoint=False); P = np.asarray(profile, float); n = len(P)
    V = np.stack([P[:, :1] * np.cos(a), P[:, :1] * np.sin(a), np.repeat(P[:, 1:], sides, 1)], -1).reshape(-1, 3); V = np.vstack([V, [0, 0, P[0, 1]], [0, 0, P[-1, 1]]])
    k = np.arange(sides); b = (n - 1) * sides
    return fix_winding(M(V, grid_faces(n, sides, False, True), np.vstack([np.stack([k, (k + 1) % sides, k * 0 + len(V) - 2], -1), np.stack([b + (k + 1) % sides, b + k, k * 0 + len(V) - 1], -1)])))

def slab(w, h, d, r, soft, at=(0, 0, 0), corner=5):
    """A cushion-edged tile: width, height, depth, corner radius and edge radius."""
    a = np.concatenate([np.linspace(0, math.pi / 2, corner) + q * math.pi / 2 for q in range(4)]); sx = np.repeat([1, -1, -1, 1], corner); sz = np.repeat([1, 1, -1, -1], corner)
    rings = [(soft * (1 - math.sin(t)), -d / 2 + soft * (1 - math.cos(t))) for t in np.linspace(0, math.pi / 2, 4)]; rings += [(i, -y) for i, y in rings[::-1]]
    V = [np.stack([sx * (w / 2 - r) + (r - i) * np.cos(a), np.full(len(a), y), sz * (h / 2 - r) + (r - i) * np.sin(a)], -1) for i, y in rings]; n = len(a)
    V = np.vstack(V + [[[0, -d / 2, 0]], [[0, d / 2, 0]]]); k = np.arange(n); b = (len(rings) - 1) * n
    m = fix_winding(M(V, grid_faces(len(rings), n, False, True), np.vstack([np.stack([k, (k + 1) % n, k * 0 + len(V) - 2], -1), np.stack([b + (k + 1) % n, b + k, k * 0 + len(V) - 1], -1)]))); m.V += A(*at); return m

def knitted(m, colour, tiles=2):
    """Stitches in the round, for the acorn's cap and the microphone's cover."""
    solid(m, colour, .05, 1); uv = np.stack([np.arctan2(m.V[:, 0], m.V[:, 1]) / (2 * math.pi) * tiles, m.V[:, 2] / .30], -1); r = np.hypot(m.V[:, 0], m.V[:, 1]) < 1e-6
    def corners(F):
        c = unwrap(uv[F], tiles); mid = c[..., 0].sum(1, keepdims=True) / F.shape[1]; return np.stack([np.where(r[F], mid, c[..., 0]), c[..., 1]], -1)
    return m, (corners(m.Q), corners(m.T))

def merged(name, items):
    """items: meshes, or (mesh, corner coordinates)."""
    out = []
    for i, it in enumerate(items): m, uv = it if isinstance(it, tuple) else (it, None); out.append(Part(f'{name} {i}', 'solid', m, {'root': 1.}, uv=uv))
    return out

def props():
    t = np.linspace(0, 1, 9); nut = lathe([(.150 * math.sqrt(max(0, 1 - (1 - x) ** 2.3)) * (1 - .10 * (1 - x)) + .004, -.215 + .245 * x) for x in t] + [(.10, .045)])
    c = np.linspace(0, math.pi / 2, 7); cap = lathe([(.150, .005), (.176, -.008), (.190, .018)] + [(.186 * math.cos(x) ** .75 + .004, .035 + .118 * math.sin(x)) for x in c])
    stem = tube(spline([(0, 0, .14), (.006, 0, .185), (.030, 0, .225)], 5), np.array([.030, .026, .024, .026, .020]), 8, up=A(0, 1, 0))
    line = lambda w, x, z, col, y=-.026: solid(slab(w, .040, .030, .0195, .012, (x, y, z)), col, .1)
    acorn = merged('acorn', [solid(nut, NUT, .7), knitted(cap, CAP, 2), solid(fix_winding(stem), CAP, .1)])
    card = merged('card', [solid(slab(.66, .50, .052, .070, .022), CREAM, .15), line(.24, -.145, .125, FUR), line(.42, -.055, .020, LIGHT), line(.32, -.105, -.085, LIGHT), solid(slab(.13, .13, .032, .06, .012, (.20, -.026, .105)), FERN, .2)])
    a = np.linspace(0, math.pi, 9); bracket = tube(np.stack([.155 * np.cos(a), 0 * a, .02 - .165 * np.sin(a)], -1), .021, 8, up=A(0, 1, 0))
    b = np.linspace(-math.pi / 2, math.pi / 2, 11); head = lathe([(.108 * math.cos(x) + .003, .11 + .095 * np.sign(x) * (abs(x) > .01) + .108 * math.sin(x)) for x in b])
    mic = merged('microphone', [knitted(head, lin("#B9C6DC"), 2), solid(fix_winding(bracket), CREAM, .5), solid(fix_winding(tube(np.linspace((0, 0, -.13), (0, 0, -.25), 4), .024, 8, up=A(0, 1, 0))), CREAM, .5), solid(lathe([(.10, -.285), (.112, -.275), (.108, -.255), (.060, -.243), (.02, -.24)]), DUSK, .5)])
    scr = merged('screen', [solid(slab(.70, .50, .060, .070, .026, (0, 0, .05)), DUSK, .5), solid(slab(.60, .40, .030, .035, .010, (0, -.022, .05)), FOG_L, .3), solid(slab(.27, .19, .024, .025, .008, (-.105, -.034, .115)), FUR, .2), solid(slab(.27, .19, .024, .025, .008, (.095, -.046, -.005)), FERN, .2),
                            solid(slab(.10, .13, .045, .02, .014, (0, .01, -.225)), LIGHT, .3), solid(slab(.28, .045, .13, .022, .018, (0, .01, -.29)), LIGHT, .3)])
    r = np.linspace(0, 2 * math.pi, 22, endpoint=False); ring = tube(np.stack([.118 * np.cos(r), 0 * r, .165 + .112 * np.sin(r)], -1), .040, 9, up=A(0, 1, 0), closed=True); GOLD = lin("#E6C68C")
    key = merged('key', [solid(fix_winding(ring), GOLD, .7), solid(fix_winding(tube(np.linspace((0, 0, .06), (0, 0, -.29), 6), .037, 9, up=A(0, 1, 0))), GOLD, .7), solid(slab(.13, .062, .060, .026, .022, (.055, 0, -.255)), GOLD, .7), solid(slab(.10, .058, .060, .026, .022, (.045, 0, -.160)), GOLD, .7)])
    return dict(acorn=acorn, card=card, microphone=mic, screen=scr, key=key)
