"""Tip, take "film". Rebuilds everything from nothing.

    blender --background --factory-startup --python build.py            # final images + tip.blend
    blender --background --factory-startup --python build.py -- test hero 500 24 /tmp/out

Units: Tip is about 2 units tall, stands on z = 0 and faces -Y. His left is +X.
All shapes are signed distance fields or lofts made here. Topology is the same in every pose.
"""
import bpy, sys, os, math
import numpy as np
from mathutils import Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ARGS = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
SHELLS = 12
rng = np.random.default_rng(7)

# ------------------------------------------------------------------ colour
def lin(h):
    c = np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)])
    return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)

FUR, DARK, LIGHT, CREAM = lin("#5B6A92"), lin("#4A5880"), lin("#7A86B4"), lin("#FFF1DC")
MITT, CHEEK, LINE = lin("#FF8A5C"), lin("#FFB59E"), lin("#1C2233")
FOG = np.array([0xDC, 0xE5, 0xEF]) / 255

# ------------------------------------------------------------------ maths
A = lambda *v: np.array(v, float)
def unit(v): return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)
def sstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
def smin(a, b, k):
    h = np.clip(.5 + .5 * (b - a) / k, 0, 1); return b * (1 - h) + a * h - k * h * (1 - h)
def smax(a, b, k): return -smin(-a, -b, k)
def ell(p, c, r):
    q = p - A(*c); r = A(*r)
    k0 = np.linalg.norm(q / r, axis=-1); k1 = np.linalg.norm(q / r ** 2, axis=-1)
    return k0 * (k0 - 1) / np.maximum(k1, 1e-6)
def capsule(p, a, b, ra, rb):
    a, b = A(*a), A(*b); ab = b - a
    t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
    return np.linalg.norm(p - a - t[..., None] * ab, axis=-1) - (ra + (rb - ra) * t)
def rot(axis, deg):
    return np.array(Matrix.Rotation(math.radians(deg), 3, axis))
def euler(rx, ry, rz): return rot('Z', rz) @ rot('Y', ry) @ rot('X', rx)
def xf(R=np.eye(3), t=(0, 0, 0)):
    M = np.eye(4); M[:3, :3] = R; M[:3, 3] = t; return M
def ap(M, p): return p @ M[:3, :3].T + M[:3, 3]
def grad(f, p, e=2e-3):
    g = np.stack([f(p + e * np.eye(3)[i]) - f(p - e * np.eye(3)[i]) for i in range(3)], -1)
    return unit(g)
def spline(P, n):
    """Centripetal-ish Catmull-Rom through P (any columns), resampled evenly by arc length."""
    P = np.asarray(P, float); Q = np.vstack([2 * P[0] - P[1], P, 2 * P[-1] - P[-2]])
    out = []
    for i in range(1, len(Q) - 2):
        t = np.linspace(0, 1, 40, endpoint=(i == len(Q) - 3))[:, None]
        a, b, c, d = Q[i - 1:i + 3]
        out.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t ** 2 + (3 * b - a - 3 * c + d) * t ** 3))
    C = np.vstack(out); s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(C[:, :3], axis=0), axis=1))]
    u = np.linspace(0, s[-1], n)
    return np.stack([np.interp(u, s, C[:, k]) for k in range(C.shape[1])], -1)

# ------------------------------------------------------------------ meshes
class M:
    def __init__(s, V, Q=(), T=(), **at):
        s.V = np.asarray(V, float)
        s.Q = np.asarray(Q, int).reshape(-1, 4); s.T = np.asarray(T, int).reshape(-1, 3); s.at = at
    def tris(s): return 2 * len(s.Q) + len(s.T)
    def normals(s):
        n = np.zeros_like(s.V); V = s.V
        if len(s.Q):
            f = np.cross(V[s.Q[:, 2]] - V[s.Q[:, 0]], V[s.Q[:, 3]] - V[s.Q[:, 1]])
            for k in range(4): np.add.at(n, s.Q[:, k], f)
        if len(s.T):
            f = np.cross(V[s.T[:, 1]] - V[s.T[:, 0]], V[s.T[:, 2]] - V[s.T[:, 0]])
            for k in range(3): np.add.at(n, s.T[:, k], f)
        return unit(n)
    def copy(s, V=None):
        return M(s.V.copy() if V is None else V, s.Q, s.T, **{k: v.copy() for k, v in s.at.items()})
    def flip(s): s.Q = s.Q[:, ::-1]; s.T = s.T[:, ::-1]; return s
    def mirror(s):
        m = s.copy(); m.V[:, 0] *= -1; return m.flip()
    def edges(s):
        e = [s.Q[:, [i, (i + 1) % 4]] for i in range(4)] + [s.T[:, [i, (i + 1) % 3]] for i in range(3)]
        e = np.sort(np.vstack(e), 1); return np.unique(e, axis=0)

def join(ms):
    V, Q, T, o = [], [], [], 0
    for m in ms: V.append(m.V); Q.append(m.Q + o); T.append(m.T + o); o += len(m.V)
    return M(np.vstack(V), np.vstack(Q), np.vstack(T),
             **{k: np.concatenate([m.at[k] for m in ms]) for k in ms[0].at})

def cubesphere(N):
    t = np.tan(np.linspace(-1, 1, N + 1) * math.pi / 4)
    a, b = np.meshgrid(t, t, indexing='ij'); one = np.ones_like(a); V, Q = [], []
    for k, (ax, s) in enumerate([(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)]):
        c = [a, b]; c.insert(ax, one * s); o = k * (N + 1) ** 2
        V.append(np.stack(c, -1).reshape(-1, 3))
        i = (np.arange(N)[:, None] * (N + 1) + np.arange(N)).ravel() + o
        q = np.stack([i, i + N + 1, i + N + 2, i + 1], -1)
        if (s > 0) == (ax == 1): q = q[:, ::-1]
        Q.append(q)
    V = unit(np.vstack(V)); Q = np.vstack(Q)
    _, first, inv = np.unique(np.round(V, 5), axis=0, return_index=True, return_inverse=True)
    return V[first], inv.ravel()[Q]

def radial(f, c, D, rmax=1.4):
    """Distance along each direction D from c to the outermost zero of the field f."""
    c = np.asarray(c, float); lo, hi = np.zeros(len(D)), np.full(len(D), rmax)
    ts = np.linspace(rmax, .01, 90); prev = np.full(len(D), rmax); done = np.zeros(len(D), bool)
    for t in ts:
        ins = (f(c + D * t) < 0) & ~done
        lo[ins] = t; hi[ins] = prev[ins]; done |= ins; prev[~done] = t
    for _ in range(22):
        m = (lo + hi) / 2; i = f(c + D * m[:, None]) < 0
        lo = np.where(i, m, lo); hi = np.where(i, hi, m)
    return (lo + hi) / 2

def surface_nets(f, lo, hi, h):
    ax = [np.arange(lo[i], hi[i] + h, h) for i in range(3)]
    G = np.stack(np.meshgrid(*ax, indexing='ij'), -1); S = f(G.reshape(-1, 3)).reshape(G.shape[:3])
    ins = S < 0; n = np.array(S.shape) - 1
    cs = sum(ins[i:i + n[0], j:j + n[1], k:k + n[2]].astype(int) for i in (0, 1) for j in (0, 1) for k in (0, 1))
    act = np.argwhere((cs > 0) & (cs < 8)); idx = -np.ones(tuple(n), int); idx[tuple(act.T)] = np.arange(len(act))
    V = A(*lo) + (act + .5) * h
    for _ in range(6):                                  # slide on to the surface
        e = 1e-3; g = np.stack([f(V + e * np.eye(3)[i]) - f(V - e * np.eye(3)[i]) for i in range(3)], -1) / (2 * e)
        V = V - np.clip(f(V)[:, None] * g / np.maximum((g ** 2).sum(-1, keepdims=True), .2), -h, h)
    Q = []
    for a in range(3):
        b, c = (a + 1) % 3, (a + 2) % 3
        s0 = np.take(ins, range(0, n[a]), a); s1 = np.take(ins, range(1, n[a] + 1), a)
        p = np.argwhere(s0 != s1); p = p[(p[:, b] > 0) & (p[:, c] > 0) & (p[:, b] < n[b]) & (p[:, c] < n[c])]
        eb, ec = np.eye(3, dtype=int)[b], np.eye(3, dtype=int)[c]
        q = np.stack([idx[tuple(x.T)] for x in (p - eb - ec, p - ec, p, p - eb)], -1)
        out = s0[tuple(p.T)]; q[~out] = q[~out][:, ::-1]; Q.append(q)
    return M(V, np.vstack(Q))

def remesh(m, f, faces, sym=False):
    """QuadriFlow, then back on to the exact field."""
    ob = to_object("tmp", m, None)
    bpy.context.view_layer.objects.active = ob; ob.select_set(True)
    bpy.ops.object.quadriflow_remesh(mode='FACES', target_faces=faces, use_mesh_symmetry=sym, seed=3)
    me = ob.data; V = np.empty(len(me.vertices) * 3); me.vertices.foreach_get("co", V); V = V.reshape(-1, 3)
    Q = [list(p.vertices) for p in me.polygons if len(p.vertices) == 4]
    T = [list(p.vertices) for p in me.polygons if len(p.vertices) == 3]
    bpy.data.objects.remove(ob); bpy.data.meshes.remove(me)
    r = M(V, Q, T)
    E = r.edges(); deg = np.bincount(E.ravel(), minlength=len(V))[:, None]
    for it in range(8):
        s = np.zeros_like(r.V); np.add.at(s, E[:, 0], r.V[E[:, 1]]); np.add.at(s, E[:, 1], r.V[E[:, 0]])
        r.V += .5 * (s / deg - r.V)
        for _ in range(3):
            e = 1e-3; g = np.stack([f(r.V + e * np.eye(3)[i]) - f(r.V - e * np.eye(3)[i]) for i in range(3)], -1) / (2 * e)
            r.V -= f(r.V)[:, None] * g / np.maximum((g ** 2).sum(-1, keepdims=True), .2)
    return r

def grid_faces(a, b, wrap_a=False, wrap_b=False, o=0):
    i = np.arange(a if wrap_a else a - 1); j = np.arange(b if wrap_b else b - 1)
    I, J = [x.ravel() for x in np.meshgrid(i, j, indexing='ij')]
    f = lambda x, y: (x % a) * b + y % b + o
    return np.stack([f(I, J), f(I + 1, J), f(I + 1, J + 1), f(I, J + 1)], -1)

def tube(C, r, sides=8, flat=None, up=A(0, 0, 1), closed=False):
    """Loft along C. r: radius per point. flat: second radius (along `up`)."""
    C = np.asarray(C, float); n = len(C); r = np.broadcast_to(r, n); flat = r if flat is None else np.broadcast_to(flat, n)
    d = np.roll(C, -1, 0) - np.roll(C, 1, 0) if closed else np.gradient(C, axis=0)
    d = unit(d); up = np.broadcast_to(up, C.shape); s = unit(np.cross(d, up)); u = np.cross(s, d)
    a = np.linspace(0, 2 * math.pi, sides, endpoint=False)
    V = C[:, None] + np.cos(a)[None, :, None] * s[:, None] * r[:, None, None] + np.sin(a)[None, :, None] * u[:, None] * flat[:, None, None]
    V = V.reshape(-1, 3); Q = grid_faces(n, sides, closed, True)[:, ::-1]
    if closed: return M(V, Q)
    V = np.vstack([V, C[0], C[-1]]); k = np.arange(sides); k2 = (k + 1) % sides; b = (n - 1) * sides
    T = np.vstack([np.stack([k, k2, k * 0 + len(V) - 2], -1), np.stack([b + k2, b + k, k * 0 + len(V) - 1], -1)])
    return M(V, Q, T)

def fix_winding(m):
    """Make closed meshes face outwards."""
    V = m.V - m.V.mean(0); vol = 0
    for a, b, c in ((0, 1, 2), (0, 2, 3)):
        if len(m.Q): vol += np.einsum('ij,ij', V[m.Q[:, a]], np.cross(V[m.Q[:, b]], V[m.Q[:, c]]))
    if len(m.T): vol += np.einsum('ij,ij', V[m.T[:, 0]], np.cross(V[m.T[:, 1]], V[m.T[:, 2]]))
    return m.flip() if vol < 0 else m

def to_object(name, m, mat, coll=None):
    me = bpy.data.meshes.new(name)
    faces = [tuple(map(int, q)) for q in m.Q] + [tuple(map(int, t)) for t in m.T]
    me.from_pydata(m.V.tolist(), [], faces); me.shade_smooth()
    for k, v in m.at.items():
        if k == "uv":
            l = me.uv_layers.new(name="UVMap"); li = np.empty(len(me.loops), int); me.loops.foreach_get("vertex_index", li)
            l.data.foreach_set("uv", v[li].ravel())
        elif k.startswith("_"): pass
        elif v.ndim == 1: me.attributes.new(k, 'FLOAT', 'POINT').data.foreach_set("value", v)
        else: me.attributes.new(k, 'FLOAT_VECTOR', 'POINT').data.foreach_set("vector", v.ravel())
    ob = bpy.data.objects.new(name, me)
    if mat: me.materials.append(mat)
    (coll or bpy.context.scene.collection).objects.link(ob)
    return ob

def shells(m, n=SHELLS):
    """Fur: n copies pushed out along the normal and bent along the comb direction."""
    nr = m.normals(); out = []; L = m.at["flen"][:, None]
    comb = m.at["comb"]; comb = comb - (comb * nr).sum(-1, keepdims=True) * nr
    keep = m.at["flen"] > .002
    for i in range(1, n + 1):
        h = i / n; c = m.copy(m.V + L * (nr * h * (1 - .25 * h) + comb * h ** 1.6)); c.at["h"] = np.full(len(m.V), h)
        q = keep[c.Q].any(1); c.Q = c.Q[q]; t = keep[c.T].any(1) if len(c.T) else []; c.T = c.T[t] if len(c.T) else c.T
        out.append(c)
    return join(out)

def furry(m, base, flen, comb, cream=None, dark=None, peach=None, rest=None):
    n = len(m.V); z = np.zeros(n)
    m.at.update(rest=m.V.copy() if rest is None else rest, base=np.broadcast_to(base, (n, 3)).copy(),
                flen=np.broadcast_to(flen, n).astype(float).copy(), comb=np.broadcast_to(comb, (n, 3)).astype(float).copy(),
                cream=z - 1 if cream is None else cream, dark=z - 1 if dark is None else dark,
                peach=z if peach is None else peach, h=z.copy(),
                glow=sstep(-.01, .01, z - 1 if cream is None else cream) * .05)
    return m


# =================================================================== HEAD
EX, EZ, ES = .268, .010, A(.176, .140, .214)            # eye centre and half sizes
NZ, MZ = -.125, -.232                                    # nose and mouth height

def head_f(p):
    q = p * 1.0; q[..., 0] = np.abs(q[..., 0])
    d = ell(p, (0, .03, .08), (.60, .52, .515))
    d = smin(d, ell(q, (.27, -.10, -.17), (.35, .36, .27)), .16)
    d = smin(d, ell(p, (0, -.44, -.19), (.18, .17, .12)), .10)
    d = smin(d, ell(q, (.066, -.530, -.215), (.088, .075, .060)), .05)
    d = smin(d, ell(p, (0, -.33, -.32), (.17, .16, .11)), .10)
    return smax(d, -ell(q, (EX + .012, -.60, EZ - .015), (.205, .155, .262)), .07)

def on_face(x, z, lift=0.):
    x, z = np.broadcast_arrays(np.asarray(x, float), np.asarray(z, float))
    C = np.stack([x, x * 0 - 1.2, z], -1).reshape(-1, 3)
    lo, hi = np.zeros(len(C)), np.ones(len(C)) * 1.2
    ts = np.linspace(0, 1.2, 80); done = np.zeros(len(C), bool)
    for t in ts:
        i = (head_f(C + A(0, 1, 0) * t) < 0) & ~done; hi[i] = t; done |= i; lo[~done] = t
    for _ in range(20):
        m = (lo + hi) / 2; i = head_f(C + A(0, 1, 0) * m[:, None]) < 0
        hi = np.where(i, m, hi); lo = np.where(i, lo, m)
    P = C + A(0, 1, 0) * hi[:, None]
    return P + grad(head_f, P) * lift

NEUTRAL = dict(smile=1., open=0., mw=.105, skew=0., lid=(60, 60), low=(-62, -62), tilt=(4, 4), arc=(0, 0),
               gaze=(0, 0), brow=(0, 0), btilt=(0, 0), ear=(0, 0), tongue=1.)

def lips(e, s):
    a = np.abs(s); w = 1 - sstep(.02, .10, e['open']) * .8
    zu = MZ + e['smile'] * .042 * a ** 2.4 - .017 * w * np.sin(math.pi * np.minimum(a * 1.1, 1)) + e['skew'] * s * .02
    zl = zu - e['open'] * np.maximum(1 - a ** 2.6, 0) ** .75
    return e['mw'] * s, zu, zl

def eye_frames():
    out = []
    for sx in (1, -1):
        c = on_face(EX, EZ)[0] + A(0, .080, 0); c[0] *= sx
        out.append(xf(rot('Z', 15 * sx) @ rot('X', 3), c))
    return out
EYES = None

HV, HQ = cubesphere(34)
def head_mesh(e):
    f0 = unit(A(0, -1, -.30)); th = np.arccos(np.clip(HV @ f0, -1, 1)); t2 = th - .50 * np.sin(th)
    side = unit(HV - (HV @ f0)[:, None] * f0); D = np.cos(t2)[:, None] * f0 + np.sin(t2)[:, None] * side
    c = A(0, 0, -.02); V = c + D * radial(head_f, c, D)[:, None]
    m = M(V, HQ); n = m.normals(); x, y, z = V.T; ax = np.abs(x)
    # masks are signed distances, so a shader threshold gives a clean edge on a coarse mesh
    lobe = np.hypot((ax - .243) / 1., (z - .055) / 1.12) - .262
    low = (np.hypot(x / .53, (z + .19) / .315) - 1) * .36
    cream = np.minimum(-smin(lobe, low, .05), (-y - .0) * 1.)
    blush = np.exp(-(((ax - .40) / .085) ** 2 + ((z + .185) / .062) ** 2) ** 1.3) * (y < 0)
    # fur gets short near eyes, nose and mouth and long on the cheeks and crown
    de = np.min([np.linalg.norm(((V - F[:3, 3]) @ F[:3, :3]) / (ES * 1.0), axis=1) for F in EYES], 0) - 1
    fl = .030 * sstep(.05, .55, de) * sstep(.06, .24, np.hypot(x, (z - NZ) * 1.) + (y > 0) * 1) * (.35 + .65 * sstep(.10, .34, np.hypot(x, z + .22) + (y > 0)))
    fl = fl * (1 + 1.1 * np.exp(-((ax - .60) / .12) ** 2 - ((z + .22) / .13) ** 2))
    comb = side * 1.0 + A(0, .1, -.55); comb[:, 0] *= 1.1; comb += (np.exp(-((ax - .60) / .14) ** 2 - ((z + .20) / .14) ** 2))[:, None] * np.stack([np.sign(x) * .9, 0 * x, -.2 + 0 * x], -1)
    # mouth: the skin is pushed in where the mouth is open
    if e['open'] > .005:
        s = np.clip(x / e['mw'], -1, 1); _, zu, zl = lips(e, s)
        ins = np.minimum(np.minimum(zu - z, z - zl), e['mw'] - ax); ins[y > 0] = -1
        V = V + A(0, 1, 0) * (.22 * sstep(-.007, .009, ins))[:, None]
    for F in EYES:                                       # skin that would cover an eye is drawn in behind it
        q = ((V - F[:3, 3]) @ F[:3, :3]) / ES; r = np.linalg.norm(q, axis=1); k = (sstep(1.025, .985, r) * (q[:, 1] < .3))[:, None]
        V = F[:3, 3] + ((q * (1 - k) + k * (q * A(.86, 0, .86) + A(0, .75, 0))) * ES) @ F[:3, :3].T
    m2 = M(V, HQ); furry(m2, FUR, fl, comb * .55, cream=cream, peach=blush * .75, rest=m.V,
          dark=np.minimum(.085 * sstep(.05, .30, y) - ax, y - .02))
    return m2

def mouth_meshes(e):
    s = np.sin(np.linspace(-1, 1, 25) * math.pi / 2); x, zu, zl = lips(e, s)
    r = .0092 * (1 - .75 * np.abs(s) ** 3)
    parts = [tube(on_face(x, zu, .002), r, 6)]
    if e['open'] > .005: parts.append(tube(on_face(x, zl, .002), r * .8, 6))
    else: parts.append(tube(on_face(x, zu, .001), r * .5, 6))
    zc = lips(e, np.zeros(1))[1][0]
    parts.append(tube(on_face(np.zeros(5), np.linspace(NZ - .018, zc + .002, 5), .0015), np.array([.0045, .005, .0055, .006, .006]), 6, up=A(1, 0, 0)))
    line = join([fix_winding(p) for p in parts])
    # inside of the mouth
    t = np.linspace(0, 1, 9); S, Tt = np.meshgrid(s, t, indexing='ij')
    X = np.repeat(x[:, None], 9, 1); Z = zu[:, None] * (1 - Tt) + zl[:, None] * Tt
    P = on_face(X.ravel(), Z.ravel()).reshape(25, 9, 3)
    k = min(1, e['open'] / .06)
    P[..., 1] += .13 * k * np.sqrt(np.clip(4 * Tt * (1 - Tt), 0, 1)) * np.sqrt(np.clip(1 - S ** 2, 0, 1)) - .001
    bowl = M(P.reshape(-1, 3), grid_faces(25, 9)); 
    if bowl.normals()[25 * 4 + 4 + 9 * 0][1] > 0: bowl.flip()
    v, q = cubesphere(5); op = e['open']
    ty = on_face(0, MZ - op * .75)[0]
    tong = M(v * A(e['mw'] * .60, .055, max(op * .36, .002)) + ty + A(0, .052 + (1 - k) * .1, -op * .10), q)
    tt = []
    v, q = cubesphere(3)
    for sx in (-1, 1):
        zt = lips(e, np.zeros(1))[1][0]; c = on_face(0, zt)[0]
        b = np.sign(v) * np.abs(v) ** .75
        tt.append(M(b * A(.0155, .010, .021 * k + .001) + c + A(sx * .0162, .014 + (1 - k) * .08, -.012), q))
    return line, bowl, tong, join(tt)

def nose_mesh():
    v, q = cubesphere(8); x, y, z = v.T
    w = .050 * (1 + .30 * z) ; V = np.stack([x * w, y * .034, z * .034 + .006 * np.abs(x) ** 2], -1)
    c = on_face(0, NZ)[0]; return M(V @ rot('X', -14).T + c + A(0, .004, .0), q)

def eye_dir(px, pz):
    """Unit-sphere direction from yaw (towards +X) and pitch in degrees."""
    a, b = np.radians(px), np.radians(pz); return np.stack([np.sin(a) * np.cos(b), -np.cos(a) * np.cos(b), np.sin(b) + 0 * a], -1)

IRIS = 72
def eyeball(gaze):
    """Unit sphere, front -Y; the iris sits a little behind a clear cornea."""
    n = 28; th = np.r_[np.linspace(0, IRIS, 9)[1:], np.linspace(IRIS, 180, 8)[:-1]]; dish = np.r_[np.ones(8, bool), np.zeros(7, bool)]
    a = np.linspace(0, 2 * math.pi, n, endpoint=False); V = []; uv = []
    for t, d in zip(np.radians(th), dish):
        r = math.sin(t); k = r / math.sin(math.radians(IRIS))
        y = -(math.cos(t) - .13 * (1 - k ** 2) ** 2) if d else -math.cos(t)
        V.append(np.stack([r * np.cos(a), np.full(n, y), r * np.sin(a)], -1) * .975)
        uv.append(np.stack([.5 + .5 * k * np.cos(a), .5 + .5 * k * np.sin(a)], -1) if d else np.full((n, 2), .001))
    V = np.vstack(V); uv = np.vstack(uv); L = len(th); Q = grid_faces(L, n, False, True)
    V = np.vstack([V, [0, -.87 * .975, 0], [0, .975, 0]]); uv = np.vstack([uv, [.5, .5], [.001, .001]])
    k = np.arange(n); T = np.vstack([np.stack([k, (k + 1) % n, k * 0 + L * n], -1), np.stack([(L - 1) * n + (k + 1) % n, (L - 1) * n + k, k * 0 + L * n + 1], -1)])
    m = fix_winding(M(V, Q, T, uv=uv)); m.V = m.V @ (rot('Z', gaze[0]) @ rot('X', -gaze[1])).T
    return m

def cap_disc(px, pz, rx, rz, R, n=28, rr=(.0, .55, .9, 1.)):
    d = eye_dir(px, pz); R3 = rot('Z', px) @ rot('X', -pz); V = []
    a = np.linspace(0, 2 * math.pi, n, endpoint=False)
    for r in rr[1:]:
        V.append(np.stack([np.sin(rx * r) * np.cos(a), -np.cos(np.hypot(rx * np.cos(a), rz * np.sin(a)) * r), np.sin(rz * r) * np.sin(a)], -1))
    V = np.vstack(V + [A(0, -1, 0)[None]]); V = unit(V) @ R3.T * R
    k = np.arange(n); T = np.stack([k, (k + 1) % n, k * 0 + len(V) - 1], -1)
    m = M(V, grid_faces(len(rr) - 1, n, False, True), T)
    if (m.normals()[-1] @ d) < 0: m.flip()
    return m

def lid(ang, tilt, arc, upper, sx):
    """Part of a sphere hinged on the eye corners. Unit-sphere space, so a blink is one rotation."""
    nx, na = 19, 7; x = np.sin(np.linspace(-1, 1, nx) * math.pi / 2) * .9995
    edge = ang + tilt * x * sx * (1 if upper else -.4) + arc * (1 - x ** 2)
    back = 118 if upper else -118; R = 1.080
    rows = []
    for j in range(na):
        t = j / (na - 1); al = np.radians(edge + (back - edge) * t ** 1.3); r = np.sqrt(1 - x ** 2)
        rows.append(np.stack([x, -np.cos(al) * r, np.sin(al) * r], -1) * R)
    al = np.radians(edge); r = np.sqrt(1 - x ** 2)
    rows.insert(0, np.stack([x, -np.cos(al) * r, np.sin(al) * r], -1) * 1.0)
    V = np.stack(rows).reshape(-1, 3); m = M(V, grid_faces(na + 1, nx))
    c = 3 * nx + nx // 2
    if m.normals()[c] @ V[c] < 0: m.flip()
    E = rows[0] * 1.062; rad = (.050 if upper else .012) * np.clip(1 - np.abs(x) ** 3, 0, 1) + .002
    return m, fix_winding(tube(E, rad, 6, up=A(0, 1, 0)))

def rim_mesh(E, n=44, R=1.03):
    """Soft lid margin, exactly where the skin meets the eyeball, so the edge of the eye is a clean curve."""
    X = E @ np.diag([*ES, 1]); a = np.linspace(0, 2 * math.pi, n, endpoint=False); lo, hi = np.full(n, .2), np.full(n, 2.6)
    P = lambda t: ap(X, np.stack([np.sin(t) * np.cos(a), -np.cos(t), np.sin(t) * np.sin(a)], -1) * R)
    first = np.full(n, 2.6)
    for t in np.linspace(.2, 2.6, 120)[::-1]: first = np.where(head_f(P(np.full(n, t))) < 0, t, first)
    lo = first - .022; hi = first
    for _ in range(14): m = (lo + hi) / 2; i = head_f(P(m)) < 0; hi = np.where(i, m, hi); lo = np.where(i, lo, m)
    for _ in range(2): hi = .25 * np.roll(hi, 1) + .5 * hi + .25 * np.roll(hi, -1)
    C = P(hi); return fix_winding(tube(C, .0012 + .0068 * (1 - sstep(.30, .62, np.sin(a))), 6, up=unit(C - E[:3, 3]), closed=True))

def brow_mesh(sx, raise_, tilt):
    s = np.linspace(-1, 1, 12); x = EX * 1.0 + .010 + .068 * s
    z = EZ + .275 + raise_ * .032 - .018 * s ** 2 - (s * .012) * (1 + 0) + tilt * .045 * -s
    P = on_face(x, z, .012); P[:, 0] *= sx
    r = .0175 * np.sqrt(np.clip(1 - (s * .98) ** 2, 0, 1)) * (1 - .25 * s) + .002
    n = grad(head_f, P); m = fix_winding(tube(P, r, 8, flat=r * .62, up=n))
    furry(m, FUR * .92, .016, A(sx * .9, 0, .35)); return m

def ear_mesh(sx):
    n = 24; a = np.linspace(0, 2 * math.pi, n, endpoint=False); V, inner = [], []
    rows = [(r, 0) for r in np.linspace(0, 1, 9)[1:]] + [(None, k) for k in (1, 2, 3)] + [(r, 2) for r in np.linspace(1, 0, 6)[:-1]]
    ox = .185 * np.cos(a) * (1 - .22 * sstep(-.1, 1, -np.sin(a))); oz = .200 * np.sin(a)
    for r, k in rows:
        if k == 0: V.append(np.stack([ox * r * .9, .085 * (1 - r ** 2.2) - .010 * r + 0 * a, oz * r * .9], -1)); inner.append(np.full(n, (.84 - r) * .17))
        elif r is None:
            t = k / 4 * math.pi; g = .9 + .1 * math.sin(t)
            V.append(np.stack([ox * g, np.full(n, -.010 + .055 * (1 - math.cos(t)) / 2), oz * g], -1)); inner.append(np.full(n, -.05))
        else: V.append(np.stack([ox * r * .9, .045 + .085 * (1 - r ** 2) + 0 * a, oz * r * .9], -1)); inner.append(np.full(n, -.05))
    L = len(V); V = np.vstack(V + [A(0, .085, 0)[None], A(0, .13, 0)[None]]); inner = np.r_[np.concatenate(inner), .14, -.05]
    k = np.arange(n); T = np.vstack([np.stack([k, (k + 1) % n, k * 0 + L * n], -1), np.stack([(L - 1) * n + (k + 1) % n, (L - 1) * n + k, k * 0 + L * n + 1], -1)])
    m = fix_winding(M(V, grid_faces(L, n, False, True), T))
    fl = np.where(inner > 0, .012, .032); comb = m.V * A(2.5, 0, 2.5); furry(m, FUR, fl, comb)
    m.at['peach'] = .82 * np.clip(inner / .02 + .5, 0, 1) * (1.0 + 0 * inner); m.at['inner'] = inner
    if sx < 0: m2 = m.mirror(); m2.at = {k: v.copy() for k, v in m.at.items()}; m2.at['comb'][:, 0] *= -1; m = m2
    return m

def mirror_fur(m):
    a = {k: v.copy() for k, v in m.at.items()}; r = m.mirror(); r.at = a; r.at['comb'][:, 0] *= -1; return r

def fuzz(m, n=5, L=.011, seed=1):
    """A few loose wool fibres, as five sparse shells."""
    nr = m.normals(); c = np.random.default_rng(seed).normal(size=m.V.shape) * .35; out = []
    for i in range(1, n + 1):
        s = m.copy(m.V + L * i / n * (nr + c * i / n)); s.at['h'] = np.full(len(m.V), i / n); out.append(s)
    return join(out)

def lock(P, r, base, flen=.026, flat=.75, sides=8, n=10):
    C = spline(P, n); t = np.linspace(0, 1, n); m = fix_winding(tube(C, r * (1 - t ** 2.6) + .004, sides, flat=(r * (1 - t ** 2.6) + .004) * flat, up=A(0, -1, 0)))
    d = unit(np.gradient(C, axis=0)); cb = np.vstack([np.repeat(d, sides, 0), d[:1], d[-1:]])
    return furry(m, base, flen, cb)

def tuft_mesh():
    return join([lock([(-.050, -.06, .50), (-.115, -.11, .605), (-.110, -.13, .690), (-.060, -.14, .735)], .060, FUR),
                 lock([(.005, -.05, .50), (-.015, -.10, .640), (.030, -.13, .755), (.110, -.14, .790)], .074, FUR),
                 lock([(.060, -.05, .50), (.105, -.09, .595), (.165, -.11, .640), (.220, -.12, .625)], .058, FUR)])

# =================================================================== BODY
J = dict(sh=A(.24, 0, .77), el=A(.46, 0, .62), wr=A(.67, 0, .475), hip=A(.19, -.03, .19), an=A(.42, -.05, .05))
def body_f(p):
    q = p * 1.0; q[..., 0] = np.abs(q[..., 0])
    d = smin(ell(p, (0, .02, .36), (.375, .345, .37)), ell(p, (0, .02, .72), (.265, .24, .27)), .20)
    d = smin(d, ell(p, (0, -.10, .34), (.27, .27, .27)), .10)
    d = smin(d, ell(q, (.215, -.10, .17), (.17, .22, .16)), .08)
    d = smin(d, smin(capsule(q, J['sh'], J['el'], .108, .088), capsule(q, J['el'], J['wr'], .088, .080), .02), .09)
    return smin(d, capsule(q, J['hip'], J['an'], .12, .085), .06)

BONES = ['pelvis', 'chest', 'armU.L', 'armF.L', 'leg.L', 'armU.R', 'armF.R', 'leg.R']
def seg_dist(p, a, b):
    ab = b - a; t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1); return np.linalg.norm(p - a - t[:, None] * ab, axis=1)

def build_body():
    raw = surface_nets(body_f, (-.95, -.6, -.15), (.95, .55, 1.15), .028)
    m = remesh(raw, body_f, 2300, sym=False); V = m.V
    W = []
    W.append(1 / np.maximum(seg_dist(V, A(0, 0, .08), A(0, 0, .36)) - .24, .03) ** 2)
    W.append(1 / np.maximum(seg_dist(V, A(0, 0, .60), A(0, 0, .90)) - .16, .03) ** 2)
    for s in (1, -1):
        f = A(s, 1, 1); on = sstep(-.02, .10, V[:, 0] * s)
        lim = [seg_dist(V, J['sh'] * f, J['el'] * f) - .07, seg_dist(V, J['el'] * f, J['wr'] * f) - .06, seg_dist(V, J['hip'] * f, J['an'] * f) - .09]
        lim = [np.maximum(l, .02) * np.exp((np.maximum(l, 0) / .13) ** 2) for l in lim]; lim[0] = np.where(V[:, 0] * s < .24, lim[0] + (.24 - V[:, 0] * s) * 2, lim[0])
        W += [on / np.maximum(l, .02) ** 2 for l in lim]
    W = np.array(W).T; W /= W.sum(1, keepdims=True); W = W ** 1.6; W /= W.sum(1, keepdims=True)
    E = m.edges(); deg = np.bincount(E.ravel(), minlength=len(V))[:, None]
    for _ in range(8):
        s = np.zeros_like(W); np.add.at(s, E[:, 0], W[E[:, 1]]); np.add.at(s, E[:, 1], W[E[:, 0]]); W = .4 * W + .6 * s / deg
    x, y, z = V.T
    belly = np.minimum((1 - np.hypot(x / .235, np.where(z > .42, (z - .42) / .62, (z - .42) / .36))) * .24, -y - .02)
    limb = W[:, 2:].sum(1)
    comb = np.stack([x * .5, y * .3, -1 + 0 * z], -1) * .6
    for i, (a, b) in enumerate([('sh', 'el'), ('el', 'wr'), ('hip', 'an')]):
        for k, s in ((2, 1), (5, -1)): comb += W[:, [k + i]] * (unit((J[b] - J[a]) * A(s, 1, 1)) * .6 - comb)
    furry(m, FUR, .034 * (1 - .35 * limb), comb, cream=belly, dark=np.minimum(.10 - np.abs(x), y - .05)); m.at['_W'] = W
    return m

def align(d0, d1):
    d0, d1 = Vector(d0).normalized(), Vector(d1).normalized(); return np.array(d0.rotation_difference(d1).to_matrix())
def bone_xf(a0, b0, a1, b1):
    d0, d1 = b0 - a0, b1 - a1; l0, l1 = np.linalg.norm(d0), np.linalg.norm(d1); u = d0 / l0
    S = np.eye(3) + (l1 / l0 - 1) * np.outer(u, u)       # stretch along the bone only
    R = align(d0, d1) @ S; return xf(R, a1 - R @ a0)

def side_pose(p, s):
    k = 'L' if s > 0 else 'R'; return p['arm' + k], p['leg' + k]

def body_bones(p):
    Bm = {'pelvis': p['pelvis'], 'chest': p['chest']}
    for s, k in ((1, 'L'), (-1, 'R')):
        f = A(s, 1, 1); el, wr = p['arm' + k]; sh = ap(p['chest'], J['sh'] * f); hip = ap(p['pelvis'], J['hip'] * f)
        Bm['armU.' + k] = bone_xf(J['sh'] * f, J['el'] * f, sh, A(*el)); Bm['armF.' + k] = bone_xf(J['el'] * f, J['wr'] * f, A(*el), A(*wr))
        Bm['leg.' + k] = bone_xf(J['hip'] * f, J['an'] * f, hip, A(*p['leg' + k]))
    return Bm

def skin(m, Bm):
    W = m.at['_W']; V = np.zeros_like(m.V)
    for i, b in enumerate(BONES): V += W[:, [i]] * ap(Bm[b], m.V)
    r = m.copy(V); c = np.zeros_like(V)
    for i, b in enumerate(BONES): c += W[:, [i]] * (m.at['comb'] @ Bm[b][:3, :3].T)
    r.at['comb'] = c; return r

def foot_mesh():
    def f(p):
        d = ell(p, (0, -.10, .0), (.112, .185, .088))
        for x, y, r in ((-.066, -.235, .056), (0, -.262, .060), (.066, -.235, .056)): d = smin(d, np.linalg.norm(p - A(x, y * 1.03, -.016), axis=-1) - r, .012)
        return smax(d, -p[..., 2] - .062, .03)
    v, q = cubesphere(9); c = A(0, -.12, 0); m = M(c + v * radial(f, c, v)[:, None], q)
    return furry(m, DARK * .64, .018, A(0, -.6, 0))

# =================================================================== MITTS
def mitt_f(p):
    d = smin(ell(p, (-.01, 0, .285), (.185, .118, .235)), ell(p, (-.01, 0, .41), (.170, .112, .165)), .08)
    d = smin(d, capsule(p, (0, 0, .02), (0, 0, .16), .100, .125), .06)
    return smin(d, capsule(p, (.10, -.01, .13), (.292, -.035, .315), .090, .078), .028)

def build_mitt():
    m = remesh(surface_nets(mitt_f, (-.35, -.25, -.2), (.45, .25, .68), .02), mitt_f, 950)
    x, y, z = m.V.T
    palm = np.minimum((1 - np.hypot((x + .008) / .125, (z - .315) / .165)) * .13, (-y - .02) * 1.)
    u = np.arctan2(x, .20) * .20 * 1.25 + np.where(x > .2, 0, 0); m.at.update(uv=np.stack([x / .25, z / .25], -1), palm=palm)
    return m

def bend_mitt(m, curl, thumb):
    """curl closes the fingers towards the palm, thumb swings the thumb out (+) or in (-)."""
    V = m.V.copy(); x, y, z = V.T
    w = sstep(.05, .24, x - .25 * np.maximum(z - .28, 0)) * (1 - sstep(.40, .50, z)) * sstep(.06, .16, z)
    c = A(.10, 0, .17); q = (V - c) @ rot('Y', -thumb).T + c; V = V + w[:, None] * (q - V)
    z0, L = .16, .40; a = math.radians(curl)
    if abs(a) > 1e-3:
        x, y, z = V.T; t = np.clip((z - z0) / L, 0, 1.2); k = a / L; ph = k * t * L; R = 1 / k
        on = z > z0; ny = -R + (y + R) * np.cos(ph); nz = z0 + (y + R) * np.sin(ph)
        V = np.stack([x, np.where(on, ny, y), np.where(on, nz, z)], -1)
    return m.copy(V)

def cuff_mesh():
    ribs, n = 17, 17 * 4; a = np.linspace(0, 2 * math.pi, n, endpoint=False); rib = .5 + .5 * np.cos(a * ribs)
    prof = [(-.045, .060, 0), (-.078, .108, .4), (-.068, .134, 1), (-.02, .137, 1), (.03, .137, 1), (.068, .136, 1), (.080, .118, .4), (.070, .095, 0)]
    V = np.vstack([np.stack([(r - .016 * k * (1 - rib)) * np.cos(a), (r * .93 - .016 * k * (1 - rib)) * np.sin(a), np.full(n, z)], -1) for z, r, k in prof])
    m = fix_winding(M(V, grid_faces(len(prof), n, False, True))); 
    if m.normals()[3 * n][0] < 0: m.flip()
    uv = np.vstack([np.stack([a / (2 * math.pi) * 3.4, np.full(n, z / .25)], -1) for z, _, _ in prof]); m.at['uv'] = uv
    m.at['rib'] = np.concatenate([1 - k * (1 - rib) for _, _, k in prof]); return m

def hand_xf(wrist, F, P):
    z = unit(A(*F)); y = -unit(A(*P)); y = unit(y - (y @ z) * z); return xf(np.stack([np.cross(y, z), y, z], 1), wrist)

# =================================================================== TAIL AND MEMBRANE
def tail_mesh(P, N, scale=1.):
    """P: centre line. N: which way the flat side faces, one per control point."""
    n, sides = 36, 26; C = spline(np.hstack([P, N]), n); Nn, C = C[:, 3:], C[:, :3]; s = np.linspace(0, 1, n)
    d = unit(np.gradient(C, axis=0)); w = unit(np.cross(d, Nn)); nn = np.cross(w, d)
    wd = scale * np.interp(s, [0, .06, .18, .35, .55, .74, .87, .95, .985, 1], [.060, .085, .145, .225, .295, .325, .285, .205, .120, .02])
    k = np.array([.25, .5, .25]);  wd[1:-1] = np.convolve(wd, k, 'valid')
    th = .19 * wd + .030; th[-1] = .01
    a = np.linspace(0, 2 * math.pi, sides, endpoint=False); ca, sa = np.cos(a), np.sin(a)
    V = (C[:, None] + ca[None, :, None] * (w * wd[:, None])[:, None] + sa[None, :, None] * (nn * th[:, None])[:, None]).reshape(-1, 3)
    k = np.arange(sides); b = (n - 1) * sides; V = np.vstack([V, C[0], C[-1]])
    T = np.vstack([np.stack([k, (k + 1) % sides, k * 0 + len(V) - 2], -1), np.stack([b + (k + 1) % sides, b + k, k * 0 + len(V) - 1], -1)])
    m = fix_winding(M(V, grid_faces(n, sides, False, True), T))
    SS = np.r_[np.repeat(s, sides), 0, 1]; q = np.r_[np.tile(ca, n), 0, 0]; WD = np.interp(SS, s, wd)
    stripe = np.interp(SS, [0, .22, .40, .62, .80, .87, 1], [-.03, .0, .080, .120, .085, .0, -.06]) - np.abs(q) * WD
    dd = np.vstack([np.repeat(d, sides, 0), d[:1], d[-1:]]); ww = np.vstack([np.repeat(w, sides, 0), w[:1], w[-1:]])
    fl = scale * (.040 + .010 * np.abs(q) ** 2 * sstep(.1, .5, SS) + .016 * sstep(.85, 1, SS)) * (.5 + .5 * sstep(0, .15, SS))
    rest = np.stack([q * WD, np.r_[np.tile(sa, n), 0, 0] * np.interp(SS, s, th), SS * 1.75], -1) + 5
    furry(m, LIGHT, fl, dd * .95 + ww * (q * .35)[:, None], dark=stripe, rest=rest); return m

def membrane(p, Bm, s):
    """Coons patch between arm, leg, flank and the free edge from wrist to ankle."""
    k = 'L' if s > 0 else 'R'; f = A(s, 1, 1); nu, nv = 15, 10; el, wr = (A(*v) for v in p['arm' + k]); an = A(*p['leg' + k])
    sh = ap(p['chest'], A(.235, .03, .70) * f); hp = ap(p['pelvis'], A(.27, .02, .13) * f)
    u, v = np.linspace(0, 1, nu), np.linspace(0, 1, nv)
    under = A(*p.get('under', (0, .02, -.05)))
    arm = spline([sh, (sh + el) / 2 + under * .6, el + under, wr + under * .7], nv); leg = spline([hp, (hp + an) / 2 + A(0, .03, .02), an + A(0, .03, .03)], nv)
    mid = ap(p['pelvis'], A(.30, .02, .42) * f); side = spline([sh, mid, hp], nu)
    a, b = arm[-1], leg[-1]; pull = A(*p.get('pull', (.0, 0, 0))) * f; cen = (sh + hp) / 2; c = (a + b) / 2
    out = spline([a, a * .72 + b * .28 + (cen - c) * p.get('concave', .2) * .8 + pull * .8, c + (cen - c) * p.get('concave', .2) + pull, a * .28 + b * .72 + (cen - c) * p.get('concave', .2) * .8 + pull * .8, b], nu)
    U, Vv = np.meshgrid(u, v, indexing='ij'); U, Vv = U[..., None], Vv[..., None]
    P = (1 - Vv) * side[:, None] + Vv * out[:, None] + (1 - U) * arm[None] + U * leg[None] - ((1 - U) * (1 - Vv) * sh + (1 - U) * Vv * a + U * (1 - Vv) * hp + U * Vv * b)
    P = P + A(*p.get('billow', (0, .1, 0))) * f * np.sin(math.pi * U) * np.sin(math.pi * np.minimum(Vv * .85, 1))
    g = P.reshape(-1, 3); sheet = M(g, grid_faces(nu, nv)); n = sheet.normals(); th = .013
    front, back = g + n * th, g - n * th; o = nu * nv; idx = np.arange(o).reshape(nu, nv)
    ring = np.r_[idx[:, 0], idx[-1, 1:], idx[-2::-1, -1], idx[0, -2:0:-1]]; r2 = np.roll(ring, -1)
    m = M(np.vstack([front, back]), np.vstack([grid_faces(nu, nv), grid_faces(nu, nv, o=o)[:, ::-1], np.stack([r2, ring, ring + o, r2 + o], -1)]))
    m = fix_winding(m); ed = np.tile((1 - Vv[..., 0]).ravel(), 2)
    grid = np.stack([np.tile(Vv.ravel() * .6, 2) + 9, np.r_[np.zeros(o), np.ones(o) * .3], np.tile(U.ravel() * .75, 2)], -1)
    dirv = np.tile(np.gradient(P, axis=1).reshape(-1, 3), (2, 1))
    furry(m, LIGHT * 1.30, .022 + .018 * sstep(.25, 0, ed), unit(dirv) * .9, rest=grid, dark=-np.abs(ed) * .5 + .035 - .0)
    m.at['dark'] = np.full(len(m.V), -1.); m.at['glow'] = np.full(len(m.V), .30); return m

# =================================================================== MATERIALS
class NT:
    """Small helper for writing shader maths."""
    def __init__(s, name):
        s.mat = bpy.data.materials.new(name)
        if not s.mat.node_tree: s.mat.use_nodes = True
        s.t = s.mat.node_tree; s.t.nodes.clear()
    def n(s, typ, ins=None, out=0, **kw):
        nd = s.t.nodes.new(typ)
        for k, v in kw.items(): setattr(nd, k, v)
        for k, v in (ins or {}).items():
            sk = nd.inputs[k]
            if isinstance(v, bpy.types.NodeSocket): s.t.links.new(v, sk)
            else: sk.default_value = v
        return nd.outputs[out] if len(nd.outputs) else nd
    def attr(s, name, vec=False): return s.n('ShaderNodeAttribute', out='Vector' if vec else 'Fac', attribute_name=name)
    def m(s, op, a, b=0., c=0.): return s.n('ShaderNodeMath', {0: a, 1: b, 2: c}, operation=op)
    def step(s, a, b, x): return s.n('ShaderNodeMapRange', {'Value': x, 'From Min': a, 'From Max': b}, interpolation_type='SMOOTHSTEP')
    def mix(s, f, a, b, mode='MIX'):
        nd = s.t.nodes.new('ShaderNodeMix'); nd.data_type = 'RGBA'; nd.blend_type = mode
        for k, v in ((0, f), (6, a), (7, b)):
            if isinstance(v, bpy.types.NodeSocket): s.t.links.new(v, nd.inputs[k])
            elif k: nd.inputs[k].default_value = (*v, 1) if len(v) == 3 else v
            else: nd.inputs[k].default_value = v
        return nd.outputs[2]
    def bsdf(s, col, rough=.6, spec=.3, sheen=0., sheen_col=(1, 1, 1), coat=0., normal=None, sss=0., emis=None, es=0.):
        d = {'Base Color': col if isinstance(col, bpy.types.NodeSocket) else (*col, 1), 'Roughness': rough, 'Specular IOR Level': spec,
             'Sheen Weight': sheen, 'Sheen Roughness': .45, 'Sheen Tint': (*sheen_col, 1), 'Coat Weight': coat, 'Coat Roughness': .04}
        if normal is not None: d['Normal'] = normal
        if sss: d.update({'Subsurface Weight': sss, 'Subsurface Radius': (.06, .025, .015), 'Subsurface Scale': 1.})
        if emis is not None: d.update({'Emission Color': emis if isinstance(emis, bpy.types.NodeSocket) else (*emis, 1), 'Emission Strength': es})
        return s.n('ShaderNodeBsdfPrincipled', d)
    def done(s, sh): s.n('ShaderNodeOutputMaterial', {'Surface': sh}); return s.mat

MATS = {}
def materials():
    # --- fur: one shader for the skin (h = 0) and the 12 shells
    t = NT("Tip fur"); rest = t.attr('rest', True); h = t.attr('h')
    vo = t.t.nodes.new('ShaderNodeTexVoronoi'); vo.inputs['Scale'].default_value = 105; t.t.links.new(rest, vo.inputs['Vector'])
    d = vo.outputs['Distance']; sx = t.n('ShaderNodeSeparateColor', {0: vo.outputs['Color']}); r1 = sx; r2 = sx.node.outputs[1]
    clump = t.n('ShaderNodeTexNoise', {'Vector': rest, 'Scale': 9., 'Detail': 1.})
    jag = t.m('MULTIPLY', t.m('SUBTRACT', r1, .5), .030)
    def mask(name): return t.step(-.010, .010, t.m('ADD', t.attr(name), jag))
    col = t.attr('base', True)
    col = t.mix(mask('dark'), col, DARK); col = t.mix(mask('cream'), col, CREAM * .87); col = t.mix(t.attr('peach'), col, CHEEK)
    crm = mask('cream'); val = t.m('MULTIPLY_ADD', h, t.m('MULTIPLY_ADD', crm, -.18, .30), t.m('MULTIPLY_ADD', crm, .08, .85))                                   # roots darker than tips
    val = t.m('MULTIPLY', val, t.m('MULTIPLY_ADD', r2, .16, .92)); val = t.m('MULTIPLY', val, t.m('MULTIPLY_ADD', clump, .24, .88))
    hs = t.n('ShaderNodeHueSaturation', {'Color': col, 'Value': val, 'Saturation': .92})
    fc = t.n('ShaderNodeLayerWeight', {'Blend': .5}, out='Facing'); fc = t.m('MULTIPLY', t.m('POWER', fc, 4.), .34)      # velvet rim
    hs = t.mix(fc, hs, t.mix(.55, hs, lin("#DCE5EF")))
    sh = t.bsdf(hs, rough=.85, spec=.12, sheen=.30, sheen_col=(.80, .88, 1.), emis=hs, es=t.attr('glow'))
    lim = t.m('MULTIPLY_ADD', r2, .50, .50)                                  # every strand has its own length
    rad = t.m('MULTIPLY', t.m('POWER', t.m('MAXIMUM', t.m('SUBTRACT', 1., t.m('DIVIDE', h, lim)), 0.), .55), .66)
    a = t.m('LESS_THAN', d, rad); lp = t.t.nodes.new('ShaderNodeLightPath')                                   # shells neither shadow nor bounce, as in the live renderer
    a = t.m('MULTIPLY', a, t.m('SUBTRACT', 1., t.m('MAXIMUM', lp.outputs['Is Shadow Ray'], lp.outputs['Is Diffuse Ray'])))
    a = t.m('MAXIMUM', a, t.m('LESS_THAN', h, .001))
    tr = t.n('ShaderNodeBsdfTransparent'); MATS['fur'] = t.done(t.n('ShaderNodeMixShader', {0: a, 1: tr, 2: sh}))

    # --- wool: knit height map made below, tiled over the mitt
    knit = knit_image()
    def wool(name, base, sheen, palm=False, rib=False):
        t = NT(name); im = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=knit, interpolation='Cubic')
        k = im; c = t.mix(k, base * A(.80, .66, .62), np.minimum(base * 1.12, 1))
        rest = t.n('ShaderNodeTexCoord', out='Object'); hair = t.n('ShaderNodeTexNoise', {'Vector': rest, 'Scale': 90., 'Detail': 3.})
        if palm:
            pm = t.step(-.004, .004, t.attr('palm')); c = t.mix(pm, c, lin("#FFBC9F"))
            seam = t.m('SUBTRACT', 1., t.step(.002, .009, t.m('ABSOLUTE', t.attr('palm')))); c = t.mix(seam, c, lin("#E06E45"))
            k = t.m('MULTIPLY', k, t.m('SUBTRACT', 1., t.m('MULTIPLY', pm, .8)))
        if rib: c = t.mix(t.attr('rib'), base * A(.80, .70, .60), t.mix(.35, base, c)); k = t.m('MULTIPLY', k, .35)
        ht = t.m('MULTIPLY_ADD', hair, .22, k)
        nb = t.n('ShaderNodeBump', {'Strength': .55, 'Distance': .016, 'Height': ht})
        MATS[name] = t.done(t.bsdf(c, rough=.9, spec=.1, sheen=.55, sheen_col=np.minimum(base * 1.15 + .1, 1), normal=nb, sss=.0))
    wool('mitt', MITT, .5, palm=True); wool('cuff', CREAM, .4, rib=True)

    # --- loose fibres around the wool
    t = NT("wool fuzz"); vo = t.t.nodes.new('ShaderNodeTexVoronoi'); vo.inputs['Scale'].default_value = 120; t.t.links.new(t.attr('rest', True), vo.inputs['Vector'])
    h = t.attr('h'); a = t.m('LESS_THAN', vo.outputs['Distance'], t.m('MULTIPLY_ADD', h, -.20, .34))
    lp = t.t.nodes.new('ShaderNodeLightPath'); a = t.m('MULTIPLY', a, t.m('SUBTRACT', 1., lp.outputs['Is Shadow Ray']))
    MATS['fuzz'] = t.done(t.n('ShaderNodeMixShader', {0: a, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.bsdf(t.attr('base', True), rough=.9, spec=.05, sheen=.5)}))
    MATS['fuzz'].use_backface_culling = True

    # --- eye
    t = NT("iris"); im = t.n('ShaderNodeTexImage', {'Vector': t.n('ShaderNodeUVMap')}, image=iris_image())
    MATS['iris'] = t.done(t.bsdf(im, rough=.35, spec=.2, emis=im, es=.52))
    t = NT("cornea"); lw = t.n('ShaderNodeLayerWeight', {'Blend': .30}, out='Facing')      # a painted sky reflection, steady while he moves
    nz = t.n('ShaderNodeSeparateXYZ', {0: t.n('ShaderNodeNewGeometry', out='Normal')}, out=2); f = t.m('MULTIPLY', t.m('POWER', lw, 1.6), t.m('MULTIPLY_ADD', t.step(-.2, .9, nz), .60, .10))
    MATS['cornea'] = t.done(t.n('ShaderNodeMixShader', {0: f, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.n('ShaderNodeEmission', {'Color': (.62, .74, .95, 1)})}))
    MATS['fur'].use_backface_culling = True; MATS['cornea'].surface_render_method = 'BLENDED'
    t = NT("glint"); MATS['glint'] = t.done(t.n('ShaderNodeEmission', {'Color': (1, 1, 1, 1), 'Strength': 1.}))
    def plain(k, col, **kw): t = NT(k); MATS[k] = t.done(t.bsdf(col, **kw))
    plain('lid', CREAM * A(.97, .91, .86), rough=.7, spec=.15, sheen=.3, sss=.0)
    plain('rim', lin('#EBCDB8'), rough=.5, spec=.3); plain('line', LINE, rough=.45, spec=.3); plain('nose', LINE * 1.15, rough=.25, spec=.5, coat=.6)
    plain('mouth', lin("#5A1F2E"), rough=.6, spec=.2); plain('tongue', lin("#F2818A"), rough=.35, spec=.4, coat=.3, sss=.0)
    plain('tooth', lin("#FFFBF2"), rough=.3, spec=.4)

def floor_material():
    """EEVEE has no shadow catcher: turn the shading of a white floor into a soft dusk shadow that fades out."""
    t = NT("floor shadow"); d = t.n('ShaderNodeBsdfDiffuse', {'Color': (1, 1, 1, 1)}); c = t.n('ShaderNodeShaderToRGB', {0: d})
    pos = t.n('ShaderNodeNewGeometry', out='Position'); r = t.n('ShaderNodeVectorMath', {0: pos}, operation='LENGTH', out='Value')
    v = t.n('ShaderNodeRGBToBW', {0: c}); a = t.m('MULTIPLY', t.m('SUBTRACT', 1., t.step(.25, FLOOR_REF, v)), t.m('SUBTRACT', 1., t.step(.75, 1.7, r))); a = t.m('MULTIPLY', a, .74)
    if 'dbg' in ARGS: a = 1.
    m = t.done(t.n('ShaderNodeMixShader', {0: a, 1: t.n('ShaderNodeBsdfTransparent'), 2: t.n('ShaderNodeEmission', {'Color': t.m('MULTIPLY', v, .25) if 'dbg' in ARGS else (*lin("#3A4668"), 1)})}))
    m.surface_render_method = 'BLENDED'; return m
FLOOR_REF = 1.7

def image(name, px, noncolor=False):
    h, w = px.shape[:2]; im = bpy.data.images.new(name, w, h)
    if noncolor: im.colorspace_settings.name = 'Non-Color'
    b = np.ones((h, w, 4), np.float32); b[..., :3] = px if px.ndim == 3 else px[..., None]
    im.pixels.foreach_set(np.clip(b, 0, 1).ravel()); im.pack(); return im

def knit_image(N=512, cols=4, rows=4):
    """Stocking stitch as a height map: each stitch is two leaning yarn loops."""
    y, x = np.mgrid[0:N, 0:N] / N; u = x * cols; H = np.zeros((N, N))
    for r in range(-1, rows + 2):
        for side in (-1, 1):
            cu = (u % 1) - .5 - side * .235; cv = y * rows - r - .5
            t = math.radians(24) * side; a = cu * math.cos(t) - cv * math.sin(t) * .8; b = cu * math.sin(t) * 1. + cv * math.cos(t)
            e = np.sqrt((a / .235) ** 2 + (b / .74) ** 2); ply = .06 * np.sin((b * 2.2 + a * 3.4 * side) * 2 * math.pi)
            H = np.maximum(H, np.sqrt(np.clip(1 - e ** 2, 0, 1)) * (.94 + ply))
    return image("Tip knit height", H, True)

def iris_image(N=512):
    """Dusk-blue iris, lit from below as if light had crossed the lens. sRGB values."""
    y, x = (np.mgrid[0:N, 0:N] + .5) / N * 2 - 1; r = np.hypot(x, y); a = np.arctan2(y, x)
    k = np.arange(5, 60); ph = rng.uniform(0, 6.28, len(k)); am = rng.uniform(.4, 1, len(k)) / np.sqrt(k)
    fib = sum(A_ * np.cos(K * a + P + r * 2) for K, P, A_ in zip(k, ph, am)); fib = fib / np.abs(fib).max()
    srgb = lambda h: np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)])
    c0, c1, c2, c3 = srgb("#10141F"), srgb("#1B2542"), srgb("#6883BC"), srgb("#1C2233")
    glow = sstep(.45, -.80, y)[..., None]; body = c1 + (c2 - c1) * glow * .95
    body = body * (1 + .22 * fib[..., None] * sstep(.4, .7, r)[..., None])
    p = sstep(.50, .68, r)[..., None]; col = c0 + (body - c0) * p
    limb = sstep(.80, .99, r)[..., None]; col = col + (c3 - col) * limb
    col[:3, :3] = c3; return image("Tip iris", col)

# =================================================================== ASSEMBLY
def place(m, X):
    R = X[:3, :3]; m = m.copy(ap(X, m.V))
    if 'comb' in m.at: m.at['comb'] = m.at['comb'] @ R.T
    return m

CACHE = {}
def base(name, f):
    if name not in CACHE: CACHE[name] = f()
    return CACHE[name]

def build_tip(pose, coll, prefix="Tip"):
    """Returns the triangle count of the real mesh, without shells."""
    global EYES
    if EYES is None: EYES = eye_frames()
    p = dict(POSES['rest']); p.update(pose); e = dict(NEUTRAL); e.update(p.get('face', {})); root = p.get('root', np.eye(4)); tris = {}
    def add(name, m, mat, X=np.eye(4)):
        m = place(m, root @ X); tris[name] = m.tris(); to_object(f"{prefix} {name}", m, MATS[mat], coll)
        if mat == 'mitt': to_object(f"{prefix} {name} fuzz", fuzz(m), MATS['fuzz'], coll)
        if mat == 'fur': to_object(f"{prefix} {name} fur", shells(m), MATS['fur'], coll)
    Bm = body_bones(p); add('body', skin(base('body', build_body), Bm), 'fur')
    H = p['head']; add('head', head_mesh(e), 'fur', H)
    line, bowl, tong, teeth = mouth_meshes(e); add('mouth line', line, 'line', H)
    if e['open'] > .005 or 'bind' in p: add('mouth', bowl, 'mouth', H); add('tongue', tong, 'tongue', H); add('teeth', teeth, 'tooth', H)
    add('nose', nose_mesh(), 'nose', H); add('tuft', tuft_mesh(), 'fur', H)
    for i, (s, k) in enumerate(((1, 'L'), (-1, 'R'))):
        E = H @ EYES[i] @ np.diag([*ES, 1]); add('eye.' + k, eyeball((e['gaze'][0], e['gaze'][1])), 'iris', E)
        v, q = cubesphere(6); add('cornea.' + k, M(v, q), 'cornea', E)
        add('glint.' + k, join([cap_disc(-20 - 4 * s, 26, .30, .27, 1.02), cap_disc(18 - 8 * s, -17, .105, .095, 1.02)]), 'glint', E)
        for up, nm in ((1, 'lid'), (0, 'lowlid')):
            a = (e['lid'] if up else e['low'])[i]; l, edge = lid(a, e['tilt'][i], e['arc'][i], up, s)
            add(f'{nm}.{k}', l, 'lid', E); add(f'{nm} line.{k}', edge, 'line', E)
        add('rim.' + k, rim_mesh(EYES[i]), 'rim', H); add('brow.' + k, brow_mesh(s, e['brow'][i], e['btilt'][i]), 'fur', H)
        w = e['ear'][i]; X = xf(rot('Y', s * (24 + w)) @ rot('Z', s * 16) @ rot('X', -6), A(s * .455, .045, .455)); add('ear.' + k, ear_mesh(s), 'fur', H @ X)
        el, wr = p['arm' + k]; F, P, curl, th = p['hand' + k]; m0 = base('mitt', build_mitt); m = bend_mitt(m0, curl, th); m.at['rest'] = m0.V * 1.; m.at['base'] = MITT + (lin('#FFBC9F') - MITT) * (m0.at['palm'] > 0)[:, None]; m = m if s < 0 else m.mirror()
        hx = hand_xf(wr, F, P); hs = np.diag([.97, .97, .97, 1]); add('mitt.' + k, m, 'mitt', hx @ hs); fa = unit(unit(A(*wr) - A(*el)) * .8 + unit(A(*F))); cu = cuff_mesh(); cu.at['rest'] = cu.V * 1.; cu.at['base'] = np.broadcast_to(CREAM, cu.V.shape).copy(); add('cuff.' + k, cu, 'cuff', hand_xf(wr, fa, P) @ hs)
        fx = p['foot' + k]; add('foot.' + k, foot_mesh(), 'fur', xf(euler(*fx) * 1.12, A(*p['leg' + k]) + A(0, 0, .008)))
        add('membrane.' + k, membrane({**p, **p.get('mem' + k, {})}, Bm, s), 'fur')
    P, N = p['tail']; add('tail', tail_mesh(A(*P), A(*N), p.get('tailw', 1.)), 'fur')
    return tris

# =================================================================== POSES
def lean(rx, ry, rz, t=(0, 0, 0), c=(0, 0, .3)):
    R = euler(rx, ry, rz); return xf(R, A(*c) - R @ A(*c) + A(*t))

POSES = {}
POSES['rest'] = dict(
    pelvis=np.eye(4), chest=lean(3, -4, 0, (-.01, 0, 0)), head=xf(euler(3, 6, -5), A(-.03, -.07, 1.28)),
    armL=((.58, -.10, .52), (.43, -.36, .41)), armR=((-.61, -.12, .55), (-.44, -.38, .47)),
    handL=((-.93, -.06, .16), (-.1, 1, .1), 20, 0), handR=((.88, -.38, -.22), (.25, 1, .05), 26, 4),
    legL=(.215, -.24, .065), legR=(-.215, -.26, .065), footL=(0, 0, 14), footR=(0, 0, -12),
    under=(0.0, .06, -.07), concave=-.25, billow=(.10, .02, 0),
    tail=([(.05, .24, .15), (.22, .42, .09), (.50, .53, .20), (.70, .56, .54), (.70, .52, .92), (.77, .50, 1.22), (.90, .52, 1.44), (1.08, .56, 1.58)],
          [(-.2, -.5, 1), (0, -.8, .8), (-.3, -1, .5), (-.3, -1, .1), (-.2, -1, 0), (-.2, -1, .1), (-.2, -1, .2), (-.2, -1, .2)]))

POSES['hero'] = {**POSES['rest'], 'head': xf(euler(3, 6, 5), A(-.02, -.07, 1.28)), 'face': dict(gaze=(9, 1), skew=.4, brow=(.5, .2))}

POSES['listening'] = dict(chest=lean(0, -5, 0), head=xf(euler(0, -13, 8), A(-.05, -.06, 1.275)),
    armL=((.62, .04, .95), (.69, .13, 1.36)), handL=((-.20, .02, 1), (-.70, -.70, .05), 34, 6),
    armR=((-.42, -.12, .58), (-.30, -.37, .50)), handR=((.80, -.22, .30), (.1, 1, .05), 16, 4),
    memL=dict(concave=.30, billow=(.0, .06, 0)),
    face=dict(smile=1.15, mw=.10, gaze=(10, 8), brow=(1.1, .5), btilt=(.2, .1), lid=(63, 60), ear=(6, 0)))

POSES['asking'] = dict(chest=lean(-1, 0, 0), head=xf(euler(-4, 5, 0), A(.0, -.05, 1.285)),
    armL=((.50, -.06, .60), (.66, -.28, .56)), armR=((-.50, -.06, .60), (-.66, -.28, .56)),
    handL=((.70, -.36, .42), (-.02, -.88, .50), 12, 10), handR=((-.62, -.42, .42), (.15, -.70, .70), 14, 10),
    concave=.22, billow=(.0, .05, 0),
    face=dict(smile=.8, mw=.09, gaze=(0, 4), brow=(.9, .9), btilt=(.55, .55), lid=(58, 58)))

POSES['glide'] = dict(root=xf(rot('Y', -9) @ rot('X', 13), (0, 0, .28)),
    chest=lean(-4, 0, 0), head=xf(euler(-4, 7, 0), A(0, -.21, 1.22)),
    armL=((.55, -.10, .84), (.93, -.24, .97)), armR=((-.55, -.10, .84), (-.93, -.24, .97)),
    handL=((.62, -.30, .74), (.0, -1, -.25), -8, 16), handR=((-.62, -.30, .74), (.0, -1, -.25), -8, 16),
    legL=(.72, -.10, -.06), legR=(-.72, -.10, -.10), footL=(34, 0, 60), footR=(34, 0, -60),
    under=(0, .01, -.03), concave=.04, billow=(0, .06, 0),
    tail=([(0, .22, .14), (.02, .34, -.05), (.03, .36, -.28), (.02, .30, -.52), (-.02, .16, -.74)], [(0, -1, .2)] * 5),
    face=dict(smile=1.3, open=.105, mw=.125, gaze=(0, -2), brow=(1.5, 1.5), btilt=(-.1, -.1), lid=(64, 64), low=(-60, -60), ear=(14, 14)))

POSES['peek'] = dict(chest=lean(10, 6, 0), head=xf(euler(5, 9, 10), A(.04, -.27, 1.20)),
    armL=((.44, -.22, .66), (.47, -.48, .66)), armR=((-.44, -.22, .66), (-.45, -.48, .66)),
    handL=((-.10, -.22, -1), (.06, 1, -.2), 10, 6), handR=((.10, -.22, -1), (-.06, 1, -.2), 10, 6),
    face=dict(smile=1.2, mw=.11, gaze=(10, -4), brow=(.9, .6), lid=(62, 62)))

# =================================================================== STAGE
def stage(floor=True):
    sc = bpy.context.scene; sc.view_settings.view_transform = 'Standard'; sc.view_settings.look = 'None'
    sc.render.film_transparent = True; sc.render.image_settings.file_format = 'PNG'; sc.render.image_settings.color_mode = 'RGBA'
    w = bpy.data.worlds.new("daylight"); sc.world = w; w.node_tree or setattr(w, 'use_nodes', True); w.node_tree.nodes.clear()
    nt = w.node_tree; g = nt.nodes.new('ShaderNodeTexGradient'); tc = nt.nodes.new('ShaderNodeTexCoord'); sep = nt.nodes.new('ShaderNodeSeparateXYZ')
    rp = nt.nodes.new('ShaderNodeValToRGB'); mr = nt.nodes.new('ShaderNodeMapRange'); bg = nt.nodes.new('ShaderNodeBackground'); o = nt.nodes.new('ShaderNodeOutputWorld')
    nt.nodes.remove(g); L = nt.links.new; L(tc.outputs['Generated'], sep.inputs[0]); L(sep.outputs[2], mr.inputs[0]); mr.inputs[1].default_value = -1; mr.inputs[2].default_value = 1
    L(mr.outputs[0], rp.inputs[0]); L(rp.outputs[0], bg.inputs[0]); L(bg.outputs[0], o.inputs[0]); bg.inputs[1].default_value = .58
    rp.color_ramp.elements[0].color = (.66, .65, .66, 1); rp.color_ramp.elements[1].color = (.96, .98, 1.02, 1)
    def area(name, loc, size, power, col, target=(0, 0, .9)):
        l = bpy.data.lights.new(name, 'AREA'); l.shape = 'DISK'; l.size = size; l.energy = power; l.color = col; ob = bpy.data.objects.new(name, l)
        ob.location = loc; ob.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat('-Z', 'Y').to_euler(); sc.collection.objects.link(ob); return ob
    area("key", (-3.6, -5.2, 5.4), 3.6, 610, (1., .965, .91))
    area("fill", (5.2, -4.5, 1.8), 5., 110, (.95, .97, 1.))
    area("rim right", (3.6, 4.6, 4.2), 2.2, 480, (.96, .98, 1.)); area("rim left", (-4.2, 4.2, 3.2), 2.2, 330, (1., .93, .86))
    if floor:
        bpy.ops.mesh.primitive_plane_add(size=30, location=(0, 0, -.002)); f = bpy.context.object; f.name = "floor"; f.data.materials.append(floor_material())
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam; return cam

def aim(cam, az, el, centre, height, aspect=1., dist=13.):
    """Orbit camera. az > 0 walks to Tip's left. height = world units seen from top to bottom."""
    a, b = math.radians(az), math.radians(el); c = A(*centre)
    pos = c + dist * A(math.sin(a) * math.cos(b), -math.cos(a) * math.cos(b), math.sin(b)); cam.location = pos
    cam.rotation_euler = Vector(c - pos).to_track_quat('-Z', 'Y').to_euler(); cam.data.sensor_fit = 'VERTICAL'; cam.data.sensor_height = 24
    cam.data.lens = 12 / (height / 2 / dist); cam.data.clip_end = 60

def render(path, w, h, samples, engine='BLENDER_EEVEE'):
    sc = bpy.context.scene; sc.render.engine = engine; sc.render.resolution_x, sc.render.resolution_y = w, h; sc.render.filepath = path
    if engine == 'CYCLES':
        try:
            pr = bpy.context.preferences.addons['cycles'].preferences; pr.compute_device_type = 'METAL'; pr.get_devices()   # memory only, never saved
            for d in pr.devices: d.use = d.type != 'CPU'
            sc.cycles.device = 'GPU'
        except Exception as ex: print("CPU render", ex)
        c = sc.cycles; c.samples = samples; c.use_denoising = True; c.denoiser = 'OPENIMAGEDENOISE'; c.use_adaptive_sampling = True; c.adaptive_threshold = .02
        c.max_bounces = 6; c.diffuse_bounces = 3; c.glossy_bounces = 2; c.transparent_max_bounces = 40; c.caustics_reflective = c.caustics_refractive = False
    else:
        ev = sc.eevee; ev.taa_render_samples = samples; ev.use_raytracing = True; ev.use_shadow_jitter_viewport = True
        ev.shadow_ray_count = 2; ev.shadow_step_count = 6; ev.fast_gi_distance = 1.
    bpy.ops.render.render(write_still=True); return path

# ---- small image tools, so that no other software is needed
def load(path):
    im = bpy.data.images.load(path, check_existing=False); w, h = im.size; b = np.empty(w * h * 4, np.float32); im.pixels.foreach_get(b); bpy.data.images.remove(im)
    return b.reshape(h, w, 4)[::-1].copy()
def save(path, a):
    h, w = a.shape[:2]; im = bpy.data.images.new("out", w, h); b = np.ones((h, w, 4), np.float32); b[..., :a.shape[2]] = a
    im.pixels.foreach_set(np.clip(b[::-1], 0, 1).ravel()); im.filepath_raw = path; im.file_format = 'PNG'; im.save(); bpy.data.images.remove(im)
def over(fg, bg):
    a = fg[..., 3:]; return bg * (1 - a) + fg[..., :3] * a
def shrink(a, k): h, w = a.shape[0] // k * k, a.shape[1] // k * k; return a[:h, :w].reshape(h // k, k, w // k, k, -1).mean((1, 3))
def fog(h, w): return np.broadcast_to(FOG, (h, w, 3)).copy()

def new_coll(name):
    c = bpy.data.collections.new(name); bpy.context.scene.collection.children.link(c); return c
def drop(c):
    for o in list(c.objects): d = o.data; bpy.data.objects.remove(o); bpy.data.meshes.remove(d)
    bpy.data.collections.remove(c)

POSES['blink'] = dict(face=dict(lid=(-30, -30), low=(-28, -28), tilt=(0, 0)))
POSES['half'] = dict(face=dict(lid=(28, 28)))
POSES['happy'] = dict(face=dict(lid=(-16, -16), low=(-14, -14), arc=(26, 26), tilt=(0, 0)))

VIEWS = dict(blink=('blink', 12, 4, (0, -.1, 1.30), 1.35), half=('half', 12, 4, (0, -.1, 1.30), 1.35), happy=('happy', 12, 4, (0, -.1, 1.30), 1.35), eye1=('hero', 27, 6, (.30, -.4, 1.30), .62), eye2=('rest', 27, 6, (-.22, -.5, 1.27), .62), gface=('glide', 0, -4, (0, -.3, 1.45), 1.35), pface=('peek', 0, 2, (.03, -.3, 1.25), 1.35), peek=('peek', 0, 2, (0, 0, 1.05), 2.2), top=('rest', 20, 60, (0, 0, 1.4), 1.8), hero=('hero', 27, 6, (.17, 0, .98), 2.62), front=('rest', 0, 3, (.13, 0, .98), 2.62), side=('rest', 90, 3, (0, 0, .98), 2.62), back=('rest', 180, 3, (.13, 0, .98), 2.62),
             listening=('listening', 12, 4, (.12, 0, 1.0), 2.72), asking=('asking', 12, 4, (.09, 0, 1.0), 2.72), glide=('glide', 0, -4, (-.10, 0, .92), 3.14),
             face=('rest', 20, 4, (.03, -.1, 1.30), 1.35), hands=('rest', 10, 6, (0, -.3, .5), 1.2))

def test():
    name, size, samples, out = ARGS[1], int(ARGS[2]), int(ARGS[3]), ARGS[4]; eng = 'CYCLES' if 'cycles' in ARGS else 'BLENDER_EEVEE'
    materials(); cam = stage(); imgs = []; cur = None; coll = None
    for v in name.split(','):
        pose, az, el, c, ht = VIEWS[v]
        if pose != cur:
            if coll: drop(coll)
            coll = new_coll(pose); tr = build_tip(POSES[pose], coll); cur = pose; print("TRIS", sum(tr.values()), {k: v for k, v in tr.items() if not k.endswith('.R')})
        bpy.data.objects['floor'].hide_render = pose == 'glide'
        aim(cam, az, el, c, ht); render(out + ".tmp.png", size, size, samples, eng); im0 = load(out + '.tmp.png'); print('ALPHA', im0[-1, ::100, 3], im0[-1, 0], im0[size // 2, 3], im0[..., :3].max()); sil = 'sil' in ARGS; t_ = load(out + '.tmp.png'); imgs.append(1 - np.repeat(t_[..., 3:], 3, 2) if sil else over(t_, fog(size, size)))
    save(out, np.hstack(imgs)); os.remove(out + ".tmp.png")

# =================================================================== RIG
POSES['bind'] = dict(bind=True, pelvis=np.eye(4), chest=np.eye(4), head=xf(np.eye(3), (0, -.05, 1.285)),
    armL=(J['el'], J['wr']), armR=(J['el'] * A(-1, 1, 1), J['wr'] * A(-1, 1, 1)),
    handL=(J['wr'] - J['el'], (0, -.4, -1), 0, 0), handR=((J['wr'] - J['el']) * A(-1, 1, 1), (0, -.4, -1), 0, 0),
    legL=J['an'], legR=J['an'] * A(-1, 1, 1), footL=(0, 0, 20), footR=(0, 0, -20), under=(0, .01, -.03), concave=.05, billow=(0, .04, 0))
KEYS = {'smile open': dict(open=.105, mw=.125, smile=1.3), 'blink': POSES['blink']['face'], 'happy eyes': POSES['happy']['face'],
        'brows up': dict(brow=(1.5, 1.5)), 'worry': dict(brow=(.9, .9), btilt=(.9, .9), smile=.2)}

def build_rig():
    """Bind pose, skeleton, vertex groups and shape keys. This is what gets exported to glTF."""
    c = new_coll("Tip rig"); build_tip(POSES['bind'], c, "Rig")
    for o in [o for o in c.objects if o.name.endswith((' fur', ' fuzz'))]: d = o.data; bpy.data.objects.remove(o); bpy.data.meshes.remove(d)
    p = {**POSES['rest'], **POSES['bind']}; H = p['head']; arm = bpy.data.armatures.new("Tip skeleton"); ao = bpy.data.objects.new("Tip skeleton", arm); c.objects.link(ao)
    bpy.context.view_layer.objects.active = ao; bpy.ops.object.mode_set(mode='EDIT'); eb = arm.edit_bones
    def bone(n, a, b, par=None):
        x = eb.new(n); x.head, x.tail = Vector(a), Vector(b); x.parent = eb[par] if par else None
    bone('root', (0, 0, 0), (0, .2, 0)); bone('pelvis', (0, 0, .08), (0, 0, .45), 'root'); bone('chest', (0, 0, .45), (0, 0, .85), 'pelvis')
    bone('head', (0, -.05, .85), (0, -.05, 1.75), 'chest'); TC = spline(A(*p['tail'][0]), 8)
    for i in range(7): bone(f'tail.{i + 1}', TC[i], TC[i + 1], f'tail.{i}' if i else 'pelvis')
    for s, k in ((1, 'L'), (-1, 'R')):
        f = A(s, 1, 1); d = unit(J['wr'] - J['el'])
        bone('armU.' + k, J['sh'] * f, J['el'] * f, 'chest'); bone('armF.' + k, J['el'] * f, J['wr'] * f, 'armU.' + k); bone('hand.' + k, J['wr'] * f, (J['wr'] + d * .5) * f, 'armF.' + k)
        bone('leg.' + k, J['hip'] * f, J['an'] * f, 'pelvis'); bone('foot.' + k, J['an'] * f, J['an'] * f + A(.1 * s, -.3, 0), 'leg.' + k)
        E = ap(H, EYES[0 if s > 0 else 1][:3, 3][None])[0]; bone('eye.' + k, E, E + A(.05 * s, -.2, 0), 'head'); bone('ear.' + k, ap(H, A(s * .40, .045, .33)), ap(H, A(s * .53, .045, .62)), 'head')
    bpy.ops.object.mode_set(mode='OBJECT')
    def groups(o, W):
        for n, w in W.items():
            g = o.vertex_groups.new(name=n)
            for i in np.nonzero(np.broadcast_to(w, len(o.data.vertices)) > .004)[0]: g.add([int(i)], float(np.broadcast_to(w, len(o.data.vertices))[i]), 'REPLACE')
        md = o.modifiers.new("skeleton", 'ARMATURE'); md.object = ao; o.parent = ao
    for o in [o for o in c.objects if o.type == 'MESH']:
        n = o.name[4:]; k = n[-1]; V = np.array([v.co for v in o.data.vertices])
        if n == 'body': W = CACHE['body'].at['_W']; groups(o, {b: W[:, i] for i, b in enumerate(BONES)})
        elif n == 'tail':
            D = np.stack([1 / (seg_dist(V, TC[i], TC[i + 1]) + .02) ** 4 for i in range(7)], 1); D /= D.sum(1, keepdims=True); groups(o, {f'tail.{i + 1}': D[:, i] for i in range(7)})
        elif n.startswith('membrane'):
            s = 1 if k == 'L' else -1; f = A(s, 1, 1)
            D = np.stack([1 / (seg_dist(V, J[a] * f, J[b] * f) + .03) ** 2 for a, b in (('sh', 'el'), ('el', 'wr'), ('hip', 'an'))] + [1 / (seg_dist(V, A(.24, .02, .15) * f, A(.24, .02, .42) * f) + .03) ** 2, 1 / (seg_dist(V, A(.24, .02, .45) * f, A(.24, .02, .70) * f) + .03) ** 2], 1)
            D /= D.sum(1, keepdims=True); groups(o, dict(zip(['armU.' + k, 'armF.' + k, 'leg.' + k, 'pelvis', 'chest'], D.T)))
        else: groups(o, {{'eye': 'eye.', 'ear': 'ear.', 'mitt': 'hand.', 'cuff': 'hand.', 'foot': 'foot.'}[n[:-2]] + k if n[:-2] in ('eye', 'ear', 'mitt', 'cuff', 'foot') else 'head': 1.})
    for key, ch in KEYS.items():
        e = {**NEUTRAL, **ch}; line, bowl, tong, teeth = mouth_meshes(e); new = {}
        if 'smile' in ch: new.update({'head': (head_mesh(e), H), 'mouth line': (line, H), 'mouth': (bowl, H), 'tongue': (tong, H), 'teeth': (teeth, H)})
        for i, (s, k) in enumerate(((1, 'L'), (-1, 'R'))):
            E = H @ EYES[i] @ np.diag([*ES, 1])
            if 'lid' in ch:
                for up, nm in ((1, 'lid'), (0, 'lowlid')):
                    l, edge = lid((e['lid'] if up else e['low'])[i], e['tilt'][i], e['arc'][i], up, s); new[f'{nm}.{k}'] = (l, E); new[f'{nm} line.{k}'] = (edge, E)
            if 'brow' in ch: new['brow.' + k] = (brow_mesh(s, e['brow'][i], e['btilt'][i]), H)
        for n, (m, X) in new.items():
            o = c.objects['Rig ' + n]; o.data.shape_keys or o.shape_key_add(name="Basis"); sk = o.shape_key_add(name=key); assert len(m.V) == len(sk.data), n
            sk.data.foreach_set("co", ap(X, m.V).ravel().astype(np.float32)); sk.value = 0
    return c, ao

def check_rig(c, ao):
    """Pose the skeleton like 'asking' and compare it with the posed mesh used for the renders."""
    p = {**POSES['rest'], **POSES['asking']}; Bm = body_bones(p); ref = skin(CACHE['body'], Bm).V
    for n in ('pelvis', 'chest', 'armU.L', 'armF.L', 'armU.R', 'armF.R', 'leg.L', 'leg.R'):
        ao.pose.bones[n].matrix = Matrix(Bm[n].tolist()) @ ao.data.bones[n].matrix_local; bpy.context.view_layer.update()
    ob = c.objects['Rig body'].evaluated_get(bpy.context.evaluated_depsgraph_get()); V = np.array([v.co for v in ob.data.vertices])
    print("RIG CHECK max vertex error", np.abs(V - ref).max())
    for b in ao.pose.bones: b.matrix_basis = Matrix()
    bpy.context.view_layer.update()

# =================================================================== FINAL IMAGES
def blur(a, r):
    k = np.ones(2 * r + 1) / (2 * r + 1)
    for _ in range(3): a = np.apply_along_axis(np.convolve, 0, a, k, 'same'); a = np.apply_along_axis(np.convolve, 1, a, k, 'same')
    return a
def disc_box(h, w, x0, x1, y1, r):
    """Coverage of a box that hangs from the top edge with round lower corners."""
    y, x = np.mgrid[0:h, 0:w] + .5; qx = np.abs(x - (x0 + x1) / 2) - (x1 - x0) / 2 + r; qy = y - y1 + r
    d = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r; return np.clip(.5 - d, 0, 1)

def shot(cam, view, w, h, samples, tmp):
    _, az, el, c, ht = VIEWS[view]; bpy.data.objects['floor'].hide_render = VIEWS[view][0] in ('glide', 'peek'); aim(cam, az, el, c, ht); render(tmp, w, h, samples); a = load(tmp); os.remove(tmp); return a

def notch_image(cam, out, samples, small):
    W, H = 1200, 500; tmp = out + '.tmp.png'; coll = new_coll('peek'); build_tip(POSES['peek'], coll); T = 520
    VIEWS['_n'] = ('peek', 0, 2, (0, 0, 1.05), 2.6); full = shrink(shot(cam, '_n', T * 2, T * 2, samples, tmp), 2)
    for o in coll.objects: o.hide_render = not any(k in o.name for k in ('mitt', 'cuff'))
    front = shrink(shot(cam, '_n', T * 2, T * 2, samples, tmp), 2); drop(coll)
    x0, y0 = 430 - T // 2 - 10, -28; rim = 330
    def lay(t):
        c = np.zeros((H, W, 4)); c[0:min(H, T + y0), x0:x0 + T] = t[-y0:-y0 + H][:min(H, T + y0)]; return c
    hole = disc_box(H, W, 90, 770, rim, 120)[..., None]
    F, R = lay(full), lay(front); pm = lambda a: (a[..., 3:], a[..., :3])
    sh = blur(np.roll(R[..., 3], (12, 5), (0, 1)), 6)[..., None] * (1 - hole) * .30
    outside = fog(H, W) * (1 - sh) + A(.18, .22, .36) * sh; al, rgb = pm(F); inside = rgb * al       # the edge of the hollow cuts everything but the mitts
    al, rgb = pm(R); img = (outside * (1 - hole) + inside * hole) * (1 - al) + rgb * al
    for px, x in ((64, 872), (120, 990)):
        t = shrink(small, small.shape[0] // px); y = 316 - px; img[y:y + px, x:x + px] = over(t, img[y:y + px, x:x + px])
    save(out, img)

def main():
    S = 96; global SHELLS
    materials(); cam = stage(); D = HERE; tmp = os.path.join(D, "_tmp.png"); fin = lambda v, n: over(shot(cam, v, n, n, S, tmp), fog(n, n))
    hero = new_coll("Tip hero"); tr = build_tip(POSES['hero'], hero); print("TRIANGLES resting", sum(tr.values()), tr)
    save(os.path.join(D, "hero.png"), fin('hero', 1600)); panels = []
    for o in hero.objects: o.hide_render = True
    c = new_coll('turn'); build_tip(POSES['rest'], c); save(os.path.join(D, "turn.png"), np.hstack([fin(v, 800) for v in ('front', 'side', 'back')]))
    small = shot(cam, 'small', 960, 960, 64, tmp); drop(c)
    for v in ('listening', 'glide', 'asking'):
        c = new_coll(v); tr = build_tip(POSES[v], c); print("TRIANGLES", v, sum(tr.values())); panels.append(fin(v, 800)); drop(c)
    save(os.path.join(D, "poses.png"), np.hstack(panels)); notch_image(cam, os.path.join(D, "notch.png"), 64, small)
    for o in hero.objects: o.hide_render = False
    c, ao = build_rig(); check_rig(c, ao); c.hide_render = True
    bpy.context.view_layer.layer_collection.children["Tip rig"].hide_viewport = True
    bpy.data.objects['floor'].hide_render = False; aim(cam, *VIEWS['hero'][1:]); bpy.context.scene.render.resolution_x = bpy.context.scene.render.resolution_y = 1600; bpy.context.scene.render.filepath = "//hero.png"
    bpy.context.preferences.filepaths.save_version = 0; bpy.ops.wm.save_as_mainfile(filepath=os.path.join(D, "tip.blend"))

VIEWS['small'] = ('rest', 0, 3, (.25, 0, 1.0), 2.16)
bpy.ops.wm.read_factory_settings(use_empty=True)
if ARGS[:1] == ['test']: test()
elif ARGS[:1] == ['notch']:
    materials(); cam = stage(); c = new_coll('x'); build_tip(POSES['rest'], c); sm = shot(cam, 'small', 960, 960, 24, ARGS[1] + '.t.png'); drop(c); notch_image(cam, ARGS[1], 24, sm)
elif ARGS[:1] == ['rig']:
    materials(); c, ao = build_rig(); check_rig(c, ao)
    if len(ARGS) > 1: bpy.ops.export_scene.gltf(filepath=ARGS[1], export_format='GLB', export_morph=True, export_attributes=True)
else: main()
