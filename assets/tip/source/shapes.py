"""Tip's shapes: signed distance fields and lofts that turn into meshes. No scene, no files.

Units: Tip is about 2 units tall, stands on z = 0 and faces -Y. His left is +X.
Every shape keeps its topology, whatever its parameters, so shapes can become shape keys.
"""
import math
import bpy
import numpy as np
from mathutils import Matrix, Vector

rng = np.random.default_rng(7)

# ------------------------------------------------------------------ colour
def lin(h):
    c = np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)])
    return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)

FUR, DARK, LIGHT, CREAM = lin("#5B6A92"), lin("#4A5880"), lin("#7A86B4"), lin("#FFF1DC")
SKIN = LIGHT * 1.42                                      # the gliding skin catches the light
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

def shells(m, n=12):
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

def face_f(p):
    """The head before the eyes are set in."""
    q = p * 1.0; q[..., 0] = np.abs(q[..., 0])
    d = ell(p, (0, .03, .08), (.60, .52, .515))
    d = smin(d, ell(q, (.27, -.10, -.17), (.35, .36, .27)), .16)
    d = smin(d, ell(p, (0, -.44, -.19), (.18, .17, .12)), .10)
    d = smin(d, ell(q, (.066, -.530, -.215), (.088, .075, .060)), .05)
    return smin(d, ell(p, (0, -.33, -.32), (.17, .16, .11)), .10)

def head_f(p):
    q = p * 1.0; q[..., 0] = np.abs(q[..., 0])
    return smax(face_f(p), -ell(q, (EX + .012, -.60, EZ - .015), (.205, .155, .262)), .07)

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
EYES = eye_frames()

def head_mesh(e, grid=25):
    HV, HQ = cubesphere(grid); f0 = unit(A(0, -1, -.30)); th = np.arccos(np.clip(HV @ f0, -1, 1)); t2 = th - .50 * np.sin(th)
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
        q = ((V - F[:3, 3]) @ F[:3, :3]) / ES; r = np.linalg.norm(q, axis=1); k = (sstep(.995, .94, r) * (q[:, 1] < .3))[:, None]
        V = F[:3, 3] + ((q * (1 - k) + k * (q * A(.86, 0, .86) + A(0, .75, 0))) * ES) @ F[:3, :3].T
    m2 = M(V, HQ); furry(m2, FUR, fl, comb * .55, cream=cream, peach=blush * .75, rest=m.V,
          dark=np.minimum(.085 * sstep(.05, .30, y) - ax, y - .02))
    return m2

SHUT = 1.10                                              # how far a shut eye stands out, over the lids and the eyeball
def closed_skin(m):
    """The face grown over both eyes, so that a shut eye is a soft rise in the same fur and not a disc on it.
    Also normals that run on across eye and socket, because every edge in the light there looks like goggles."""
    V = m.at['rest'].copy(); n = m.normals(); near = np.zeros(len(V))
    for F in EYES:
        q = ((V - F[:3, 3]) @ F[:3, :3]) / ES; r = np.linalg.norm(q, axis=1, keepdims=True); front = q[:, 1:2] < .3
        far = np.where(front, -smin(-r, np.full_like(r, -SHUT), .45), r)
        V = F[:3, 3] + (q / r * far * ES) @ F[:3, :3].T; near = np.maximum(near, (sstep(1.95, 1.15, r) * front)[:, 0])
    k = near[:, None]; return V, unit(n * (1 - k) + unit(.35 * M(V, m.Q).normals() + .65 * grad(face_f, m.at['rest'])) * k)

def mouth_meshes(e):
    s = np.sin(np.linspace(-1, 1, 19) * math.pi / 2); x, zu, zl = lips(e, s)
    r = .0092 * (1 - .75 * np.abs(s) ** 3)
    parts = [tube(on_face(x, zu, .002), r, 5)]
    if e['open'] > .005: parts.append(tube(on_face(x, zl, .002), r * .8, 5))
    else: parts.append(tube(on_face(x, zu, .001), r * .5, 5))
    zc = lips(e, np.zeros(1))[1][0]
    parts.append(tube(on_face(np.zeros(5), np.linspace(NZ - .018, zc + .002, 5), .0015), np.array([.0045, .005, .0055, .006, .006]), 5, up=A(1, 0, 0)))
    line = join([fix_winding(p) for p in parts])
    # inside of the mouth
    t = np.linspace(0, 1, 7); S, Tt = np.meshgrid(s, t, indexing='ij')
    X = np.repeat(x[:, None], 7, 1); Z = zu[:, None] * (1 - Tt) + zl[:, None] * Tt
    P = on_face(X.ravel(), Z.ravel()).reshape(19, 7, 3)
    k = min(1, e['open'] / .06)
    P[..., 1] += .13 * k * np.sqrt(np.clip(4 * Tt * (1 - Tt), 0, 1)) * np.sqrt(np.clip(1 - S ** 2, 0, 1)) - .001
    bowl = M(P.reshape(-1, 3), grid_faces(19, 7)); 
    if bowl.normals()[9 * 7 + 3][1] > 0: bowl.flip()
    v, q = cubesphere(4); op = e['open']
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
    v, q = cubesphere(6); x, y, z = v.T
    w = .050 * (1 + .30 * z) ; V = np.stack([x * w, y * .034, z * .034 + .006 * np.abs(x) ** 2], -1)
    c = on_face(0, NZ)[0]; return M(V @ rot('X', -14).T + c + A(0, .004, .0), q)

def eye_dir(px, pz):
    """Unit-sphere direction from yaw (towards +X) and pitch in degrees."""
    a, b = np.radians(px), np.radians(pz); return np.stack([np.sin(a) * np.cos(b), -np.cos(a) * np.cos(b), np.sin(b) + 0 * a], -1)

IRIS = 72
def eyeball(gaze):
    """Unit sphere, front -Y; the iris sits a little behind a clear cornea."""
    n = 24; th = np.r_[np.linspace(0, IRIS, 8)[1:], np.linspace(IRIS, 180, 5)[:-1]]; dish = np.r_[np.ones(7, bool), np.zeros(4, bool)]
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

def lid(ang, tilt, arc, upper, sx, lash=1.075):
    """Part of a sphere hinged on the eye corners, and the line along its edge. Unit-sphere space, so a blink is one rotation."""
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
    E = rows[0] * lash; rad = (.054 if upper else .010) * np.clip(1 - np.abs(x) ** 2.4, 0, 1) + .0005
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
    """A lock of darker fur in the mask. Its core lies under the skin, so only strands show and nothing looks stuck on."""
    s = np.linspace(-1, 1, 11); x = EX + .010 + .062 * s
    z = EZ + .272 + raise_ * .032 - .020 * s ** 2 - s * .012 - tilt * .045 * s
    r = .0175 * np.sqrt(np.clip(1 - (s * .97) ** 2, 0, 1)) * (1 - .22 * s) + .002
    P = on_face(x, z, .004); P[:, 0] *= sx
    n = grad(head_f, P); m = fix_winding(tube(P, r, 8, flat=r * .45, up=n))
    furry(m, FUR * .80, .026, A(sx * .75, 0, .42)); return m

def ear_mesh(sx):
    n = 20; a = np.linspace(0, 2 * math.pi, n, endpoint=False); V, inner = [], []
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
    m = remesh(raw, body_f, 1900, sym=False); V = m.V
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
    v, q = cubesphere(7); c = A(0, -.12, 0); m = M(c + v * radial(f, c, v)[:, None], q)
    return furry(m, DARK * .64, .018, A(0, -.6, 0))

# =================================================================== MITTS
def mitt_f(p):
    d = smin(ell(p, (-.01, 0, .285), (.185, .118, .235)), ell(p, (-.01, 0, .41), (.170, .112, .165)), .08)
    d = smin(d, capsule(p, (0, 0, .02), (0, 0, .16), .100, .125), .06)
    return smin(d, capsule(p, (.10, -.01, .13), (.292, -.035, .315), .090, .078), .028)

def build_mitt():
    m = remesh(surface_nets(mitt_f, (-.35, -.25, -.2), (.45, .25, .68), .02), mitt_f, 780)
    x, y, z = m.V.T
    palm = np.minimum((1 - np.hypot((x + .008) / .125, (z - .315) / .165)) * .13, (-y - .02) * 1.)
    m.at.update(palm=palm); return m

THUMB = A(.10, -.01, .13), A(.292, -.035, .315)
def mitt_uv(m):
    """Knitted in the round: 16 stitches about the hand, 8 about the thumb. Per face corner, in tiles of 4 x 4 stitches."""
    a, b = THUMB; ax = unit(b - a); e1 = unit(np.cross(ax, A(0, 1, 0))); e2 = np.cross(ax, e1)
    hand = smin(ell(m.V, (-.01, 0, .285), (.185, .118, .235)), ell(m.V, (-.01, 0, .41), (.170, .112, .165)), .08)
    thumb = capsule(m.V, a, b, .090, .078); q = m.V - a
    main = np.stack([np.arctan2(m.V[:, 0], m.V[:, 1]) / (2 * math.pi) * 4, m.V[:, 2] / .25], -1)
    side = np.stack([np.arctan2(q @ e1, q @ e2) / (2 * math.pi) * 2, q @ ax / .25 + .5], -1)
    def corners(F):
        t = (thumb[F].mean(1) < hand[F].mean(1))[:, None]
        return np.where(t[..., None], unwrap(side[F], 2), unwrap(main[F], 4))
    return corners(m.Q), corners(m.T)

def unwrap(uv, period):
    """Keeps a face that crosses the seam in one piece."""
    uv = uv.copy(); uv[..., 0] += period * np.round((uv[:, :1, 0] - uv[..., 0]) / period); return uv

def box_uv(m, scale):
    """Each face from the side it looks to most. Strands have no visible seams, so this is all the fur needs."""
    def corners(F):
        P = m.V[F]; n = np.cross(P[:, 2] - P[:, 0], P[:, -1] - P[:, 1]); k = np.abs(n).argmax(1)
        ij = A([1, 2], [0, 2], [0, 1]).astype(int)[k]
        return np.take_along_axis(P, ij[:, None, :], 2) * scale + k[:, None, None] * .37
    return corners(m.Q), corners(m.T)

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
    ribs, n = 17, 17 * 2; a = np.linspace(0, 2 * math.pi, n, endpoint=False); rib = .5 + .5 * np.cos(a * ribs)
    prof = [(-.045, .060, 0), (-.078, .108, .4), (-.068, .134, 1), (-.02, .137, 1), (.03, .137, 1), (.068, .136, 1), (.080, .118, .4), (.070, .095, 0)]
    V = np.vstack([np.stack([(r - .016 * k * (1 - rib)) * np.cos(a), (r * .93 - .016 * k * (1 - rib)) * np.sin(a), np.full(n, z)], -1) for z, r, k in prof])
    m = fix_winding(M(V, grid_faces(len(prof), n, False, True))); 
    if m.normals()[3 * n][0] < 0: m.flip()
    m.at['rib'] = np.concatenate([1 - k * (1 - rib) for _, _, k in prof]); return m

def hand_xf(wrist, F, P):
    z = unit(A(*F)); y = -unit(A(*P)); y = unit(y - (y @ z) * z); return xf(np.stack([np.cross(y, z), y, z], 1), wrist)

# =================================================================== TAIL AND SKIN
TAIL_LENGTH = 1.98
def tail_width(s):
    """Half width from root to tip: a slim handle, a broad blade and a truly round end."""
    blade = .066 + .262 * sstep(.03, .62, s); r = .20
    end = np.clip((s - (1 - r)) / r, 0, 1); return blade * np.sqrt(np.maximum(1 - end ** 2.15, 0))

def tail_mesh():
    """The paddle, straight along +Z from the origin with its flat side to -Y. The skeleton bends it."""
    n, sides = 30, 22; t = np.linspace(0, 1, n); s = 1 - (1 - t) ** 1.55; s[-1] = .9985
    wd = tail_width(s); th = np.minimum(.055 + .20 * wd, wd * .92 + .004)
    a = np.linspace(0, 2 * math.pi, sides, endpoint=False); ca, sa = np.cos(a), np.sin(a)
    V = np.stack([ca[None] * wd[:, None], sa[None] * th[:, None], np.repeat(s[:, None] * TAIL_LENGTH, sides, 1)], -1).reshape(-1, 3)
    k = np.arange(sides); b = (n - 1) * sides; V = np.vstack([V, [0, 0, 0], [0, 0, TAIL_LENGTH]])
    T = np.vstack([np.stack([k, (k + 1) % sides, k * 0 + len(V) - 2], -1), np.stack([b + (k + 1) % sides, b + k, k * 0 + len(V) - 1], -1)])
    m = fix_winding(M(V, grid_faces(n, sides, False, True), T))
    SS = np.r_[np.repeat(s, sides), 0, 1]; q = np.r_[np.tile(ca, n), 0, 0]
    stripe = np.interp(SS, [0, .20, .40, .62, .78, .86, 1], [-.03, .0, .080, .118, .080, .0, -.10]) - np.abs(q) * tail_width(SS)
    comb = np.stack([q * (.35 + .5 * sstep(.8, 1, SS)), 0 * q, .95 - .55 * sstep(.86, 1, SS)], -1)
    furry(m, LIGHT, (.042 + .010 * q ** 2 * sstep(.1, .5, SS)) * (.5 + .5 * sstep(0, .15, SS)), comb, dark=stripe)
    # around the paddle by its own girth, so strands keep their size on the thin edge
    dl = np.hypot(np.diff(np.r_[ca, ca[:1]])[None] * wd[:, None], np.diff(np.r_[sa, sa[:1]])[None] * th[:, None])
    turn = np.hstack([np.zeros((n, 1)), np.cumsum(dl, 1)]); mid = turn[:, [sides // 2]]
    def corners(F):
        ring, col = np.minimum(F // sides, n - 1), F % sides; pole = F >= n * sides
        wrap = (col.max(1, keepdims=True) == sides - 1) & (col == 0) & ~pole
        u = np.where(wrap, turn[ring, sides], turn[ring, col]) - mid[ring, 0]; u = np.where(pole, 0, u)
        return np.stack([u, V[F][..., 2]], -1)
    return m, corners

def patch(ctl, billow, concave, f, nu=13, nv=9):
    """The skin between arm, leg and flank, with a free edge from wrist to ankle."""
    sh, el, wr, hp, mid, an, under = ctl; u, v = np.linspace(0, 1, nu), np.linspace(0, 1, nv)
    arm = spline([sh, (sh + el) / 2 + under * .6, el + under, wr + under * .7], nv); leg = spline([hp, (hp + an) / 2 + A(0, .03, .02), an + A(0, .03, .03)], nv)
    side = spline([sh, mid, hp], nu); a, b = arm[-1], leg[-1]; cen = (sh + hp) / 2; c = (a + b) / 2; pull = (cen - c) * concave
    out = spline([a, a * .72 + b * .28 + pull * .8, c + pull, a * .28 + b * .72 + pull * .8, b], nu)
    U, W = np.meshgrid(u, v, indexing='ij'); U, W = U[..., None], W[..., None]
    P = (1 - W) * side[:, None] + W * out[:, None] + (1 - U) * arm[None] + U * leg[None] - ((1 - U) * (1 - W) * sh + (1 - U) * W * a + U * (1 - W) * hp + U * W * b)
    return P + A(*billow) * f * np.sin(math.pi * U) * np.sin(math.pi * np.minimum(W * .85, 1)), U[..., 0], W[..., 0]

def membrane(s):
    """In the bind pose. Returns the mesh and its place (u, v) on the patch: u from arm to leg, v from flank to free edge."""
    f = A(s, 1, 1); P, U, W = patch((A(.235, .03, .70) * f, J['el'] * f, J['wr'] * f, A(.27, .02, .13) * f, A(.30, .02, .42) * f, J['an'] * f, A(0, .01, -.03)), (0, .02, 0), .05, f)
    nu, nv = U.shape; g = P.reshape(-1, 3); sheet = M(g, grid_faces(nu, nv)); n = sheet.normals(); th = .011
    front, back = g + n * th, g - n * th; o = nu * nv; idx = np.arange(o).reshape(nu, nv)
    ring = np.r_[idx[:, 0], idx[-1, 1:], idx[-2::-1, -1], idx[0, -2:0:-1]]; r2 = np.roll(ring, -1)
    m = M(np.vstack([front, back]), np.vstack([grid_faces(nu, nv), grid_faces(nu, nv, o=o)[:, ::-1], np.stack([r2, ring, ring + o, r2 + o], -1)]))
    m = fix_winding(m); u, v = np.tile(U.ravel(), 2), np.tile(W.ravel(), 2)
    out = unit(np.tile(np.gradient(P, axis=1).reshape(-1, 3), (2, 1)))
    trim = sstep(.80, .95, v)[:, None]                          # a soft hem in the colour of the arms draws the edge of the sail
    furry(m, SKIN + (FUR * .92 - SKIN) * trim, .016 + .018 * sstep(.80, 1., v), out * .7)
    m.at['glow'] = np.full(len(m.V), .16); return m, u, v
