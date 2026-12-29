"""
Tip, take "clay": a hand-made stop-motion puppet.

Rebuilds everything from nothing:
    blender --background --factory-startup --python build.py              (all pictures + tip.blend)
    blender --background --factory-startup --python build.py -- test hero (one quick test render)

Every surface is described by maths (signed distance fields, lofts and clay "patches"
pressed on to the forms), turned into an all-quad mesh, skinned to one armature and posed by script.
Units: Tip is about 2.1 units tall, Z is up, he looks towards -Y, and his left hand is at +X.
"""
import bpy, sys, os, math, time
import numpy as np
import openvdb
import OpenImageIO as oiio
from mathutils import Matrix, Vector, Quaternion, noise as mnoise

OUT = os.path.dirname(os.path.abspath(__file__))
ARGS = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
TMP = os.environ.get("TIP_TMP", bpy.app.tempdir)
A = np.array
T0 = time.time()

COL = dict(fur="#5B6A92", dark="#4A5880", light="#7A86B4", cream="#FFF1DC", mitt="#FF8A5C",
           palm="#FFB48F", cheek="#FFB59E", ink="#1C2233", fog="#DCE5EF", mouth="#6E2B3A", tongue="#FF9583")


def lin(hexa):
    c = [int(hexa[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    return tuple(x / 12.92 if x <= .04045 else ((x + .055) / 1.055) ** 2.4 for x in c)


def rgb(hexa):
    return A([int(hexa[i:i + 2], 16) / 255 for i in (1, 3, 5)])


# ------------------------------------------------------------------ maths
def sstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def smin(a, b, k):
    h = np.clip(.5 + .5 * (b - a) / k, 0, 1)
    return b * (1 - h) + a * h - k * h * (1 - h)


def smax(a, b, k):
    return -smin(-a, -b, k)


def rot(axis, deg):
    return np.array(Matrix.Rotation(math.radians(deg), 3, axis))


def ell(p, c, r, R=None):
    q = p - A(c)
    if R is not None:
        q = q @ R                       # into the local frame (R maps local to world)
    r = A(r)
    k0 = np.linalg.norm(q / r, axis=-1)
    k1 = np.linalg.norm(q / (r * r), axis=-1)
    return k0 * (k0 - 1) / np.maximum(k1, 1e-9)


def cap(p, a, b, ra, rb):
    a, b = A(a, float), A(b, float)
    ab = b - a
    t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
    return np.linalg.norm(p - (a + t[..., None] * ab), axis=-1) - (ra + (rb - ra) * t)


def seg_dist(p, a, b):
    return cap(p, a, b, 0, 0)


def grad(f, p, e=2e-3):
    g = np.stack([f(p + A(d) * e) - f(p - A(d) * e) for d in ((1, 0, 0), (0, 1, 0), (0, 0, 1))], -1)
    return g / np.maximum(np.linalg.norm(g, axis=-1, keepdims=True), 1e-9)


def march(f, o, d, far=1.6, it=34):
    """Bisect from a point inside the form (o) outwards along d."""
    lo = np.zeros(len(d))
    hi = np.full(len(d), far)
    for _ in range(it):
        m = (lo + hi) / 2
        ins = f(o + d * m[:, None]) < 0
        lo = np.where(ins, m, lo)
        hi = np.where(ins, hi, m)
    return o + d * lo[:, None]


def lumps(p, amp=.0035, scale=3.3, seed=0.):
    """The unevenness of something pressed by hand."""
    o = Vector((seed, seed * 1.7, -seed))
    return A([mnoise.noise(Vector(q) * scale + o) + .5 * mnoise.noise(Vector(q) * scale * 2.3 + o) for q in p]) * amp


# ------------------------------------------------------------------ meshing
def sdf_mesh(f, lo, hi, vox, faces, lump=.0035, seed=0.):
    for k in (1., .93, 1.09, .85, 1.2, .78):              # try again on the rare grid that gives a pinched mesh
        v, q = sdf_mesh1(f, lo, hi, vox * k, faces, lump, seed)
        if len(q) < faces * 1.6:
            break
    return v, q


def sdf_mesh1(f, lo, hi, vox, faces, lump, seed):
    lo, hi = A(lo, float), A(hi, float)
    n = np.ceil((hi - lo) / vox).astype(int) + 1
    ax = [lo[i] + np.arange(n[i]) * vox for i in range(3)]
    g = np.stack(np.meshgrid(*ax, indexing="ij"), -1)
    val = f(g.reshape(-1, 3)).reshape(n).astype(np.float32)
    grid = openvdb.FloatGrid(1.0)
    grid.copyFromArray(np.clip(val, -4 * vox, 4 * vox))
    pts, quads = grid.convertToQuads(0.0)
    me = bpy.data.meshes.new("tmp")
    me.from_pydata((pts * vox + lo).tolist(), [], quads.tolist())
    ob = bpy.data.objects.new("tmp", me)
    bpy.context.collection.objects.link(ob)
    bpy.context.view_layer.objects.active = ob
    ob.select_set(True)
    bpy.ops.object.quadriflow_remesh(target_faces=faces, use_mesh_symmetry=False, use_preserve_sharp=False, seed=1)
    v = np.empty(len(ob.data.vertices) * 3)
    ob.data.vertices.foreach_get("co", v)
    v = v.reshape(-1, 3)
    q = [tuple(p.vertices) for p in ob.data.polygons]
    bpy.data.objects.remove(ob)
    for _ in range(4):
        v = v - grad(f, v) * f(v)[:, None]
    if lump:
        v = v + grad(f, v) * lumps(v, lump, seed=seed)[:, None]
    # make sure faces look outwards
    a, b, c = (v[[t[i] for t in q]] for i in (0, 1, 2))
    if (np.cross(b - a, c - a) * grad(f, (a + c) / 2)).sum() < 0:
        q = [t[::-1] for t in q]
    return v, q


def cube_sphere(n):
    key, verts, quads = {}, [], []
    for ax in range(3):
        for s in (-1, 1):
            u, w = (ax + 1) % 3, (ax + 2) % 3
            idx = {}
            for i in range(n + 1):
                for j in range(n + 1):
                    p = [0, 0, 0]
                    p[ax] = s
                    p[u] = math.tan((i / n - .5) * math.pi / 2)
                    p[w] = math.tan((j / n - .5) * math.pi / 2)
                    d = A(p, float)
                    d /= np.linalg.norm(d)
                    k = tuple(np.round(d, 5) + 0.)
                    if k not in key:
                        key[k] = len(verts)
                        verts.append(d)
                    idx[i, j] = key[k]
            for i in range(n):
                for j in range(n):
                    q = (idx[i, j], idx[i + 1, j], idx[i + 1, j + 1], idx[i, j + 1])
                    quads.append(q if s > 0 else q[::-1])
    return A(verts), quads


def disc_grid(h):
    """A disc made only of quads: returns ring index 0..h, angle, quads."""
    ring, phi, idx, quads = [], [], {}, []
    for i in range(-h, h + 1):
        for j in range(-h, h + 1):
            k = max(abs(i), abs(j))
            if k == 0:
                a = 0.
            elif abs(i) >= abs(j):
                a = math.pi / 4 * j / i + (math.pi if i < 0 else 0)
            else:
                a = math.pi / 2 - math.pi / 4 * i / j + (math.pi if j < 0 else 0)
            idx[i, j] = len(ring)
            ring.append(k)
            phi.append(a)
    for i in range(-h, h):
        for j in range(-h, h):
            quads.append((idx[i, j], idx[i + 1, j], idx[i + 1, j + 1], idx[i, j + 1]))
    return A(ring), A(phi), quads


def patch(outline, centre, surf, thick, h=10, bevel=.04, sink=.02, base=0., dome=0., lump=0.):
    """A slab of clay pressed on to a surface.
    outline(phi)->radius in the 2D chart, surf(uv)->(points, normals)."""
    ring, phi, quads = disc_grid(h)
    m = max(3, h // 4)                                   # rings spent on the rounded edge
    bev = [1 - math.cos(math.pi / 2 * i / m) for i in range(m + 1)]  # 0..1 from the edge inwards
    r = outline(phi)
    bw = bevel / max(1e-6, r.mean())
    frac = np.zeros(h + 1)
    hgt = np.zeros(h + 1)
    frac[h] = 1
    hgt[h] = -sink
    for i in range(m):                                   # rounded edge
        frac[h - 1 - i] = 1 - bw * bev[i]
        hgt[h - 1 - i] = thick * math.sin(math.pi / 2 * i / m)
    k0 = h - 1 - (m - 1)
    for k in range(k0):
        frac[k] = frac[k0] * k / k0
        hgt[k] = thick
    s = frac[ring]
    uv = np.stack([np.cos(phi), np.sin(phi)], -1) * (r * s)[:, None] + A(centre)
    p, n = surf(uv)
    H = hgt[ring] + base + dome * np.maximum(0, 1 - s * s)
    if lump:
        H = H + lumps(p, lump, 5., 3.) * (ring < h)
    v = p + n * H[:, None]
    a, b, c = (v[[t[i] for t in quads]] for i in (0, 1, 2))
    if (np.cross(b - a, c - a) * n[[t[0] for t in quads]]).sum() < 0:
        quads = [t[::-1] for t in quads]
    return v, quads


def outline_from(f2, centre, far=2.):
    """Star-shaped outline of a 2D distance field."""
    c = A(centre, float)

    def r(phi):
        d = np.stack([np.cos(phi), np.sin(phi)], -1)
        return np.linalg.norm(march(f2, c, d, far) - c, axis=-1)
    return r


def ell2(p, c, r):
    return ell(np.c_[p, np.zeros(len(p))], (*c, 0), (*r, 1e3))


def loft(rings, cap_ends=True):
    """rings: [n_rings, n_around, 3]. Closed around. Ends closed with quad grids."""
    R, N, _ = rings.shape
    v = rings.reshape(-1, 3)
    q = [(i * N + j, i * N + (j + 1) % N, (i + 1) * N + (j + 1) % N, (i + 1) * N + j)
         for i in range(R - 1) for j in range(N)]
    if cap_ends:
        extra = []
        for i, rev in ((0, True), (R - 1, False)):
            ci = len(v) + len(extra)
            extra.append(rings[i].mean(0))
            for j in range(0, N, 2):
                t = (i * N + j, i * N + (j + 1) % N, i * N + (j + 2) % N, ci)
                q.append(t[::-1] if rev else t)
        v = np.vstack([v, extra])
    return v, q


def fix_out(v, q, centre=None):
    a, b, c = (v[[t[i] for t in q]] for i in (0, 1, 2))
    if (np.cross(b - a, c - a) * (a)).sum() - (np.cross(b - a, c - a) @ v.mean(0)).sum() < 0:
        q = [t[::-1] for t in q]
    return v, q


def tube(path, radii, n=10):
    path, radii = A(path, float), A(radii, float)
    tan = np.gradient(path, axis=0)
    tan /= np.linalg.norm(tan, axis=1, keepdims=True)
    up = A([0, -1., .02])
    rings = []
    for p, t, r in zip(path, tan, radii):
        x = np.cross(t, up)
        x /= np.linalg.norm(x)
        y = np.cross(x, t)
        a = np.arange(n) * 2 * math.pi / n
        rings.append(p + r * (np.cos(a)[:, None] * x + np.sin(a)[:, None] * y))
    return fix_out(*loft(A(rings)))


def merge(*parts):
    vs, qs, o = [], [], 0
    for v, q in parts:
        vs.append(v)
        qs += [tuple(i + o for i in t) for t in q]
        o += len(v)
    return np.vstack(vs), qs


# ------------------------------------------------------------------ the forms
# joints in the bind pose (his left side; the right side is the mirror image)
HC = A([0, -.03, 1.37])                       # middle of the head
NECK = A([0, .02, .90])
SH = A([.22, .0, .72]); EL = A([.52, .0, .62]); WR = A([.80, .0, .53])
HIP = A([.17, .0, .27]); AN = A([.38, .0, .10])
TAILROOT = A([0, .24, .24])
TAIL_L, TAIL_N = 1.72, 6

# --- head
def f_head(p):
    q = p - HC
    q = np.stack([np.abs(q[:, 0]), q[:, 1], q[:, 2]], -1)
    d = ell(q, (0, 0, .02), (.645, .55, .53))
    d = smin(d, ell(q, (.27, -.07, -.17), (.40, .42, .33)), .16)       # full lower cheeks
    d = smin(d, ell(q, (0, -.44, -.235), (.17, .125, .115)), .13)      # small muzzle
    # the sockets: a soft press of two thumbs
    d = smax(d, -ell(q, (.305, -.62, -.02), (.19, .10, .21)), .07)
    return d


def face(uv):
    """Chart on the front of the head: angles right and up, in radians."""
    th = np.maximum(np.hypot(uv[:, 0], uv[:, 1]), 1e-9)
    d = np.stack([np.sin(th) * uv[:, 0] / th, -np.cos(th), np.sin(th) * uv[:, 1] / th], -1)
    p = march(f_head, HC, d, 1.)
    return p, grad(f_head, p, 6e-3)


def f_mask(p):
    q = np.stack([np.abs(p[:, 0]), p[:, 1]], -1)
    lobes = ell2(q, (.475, .05), (.545, .545))
    chin = ell2(q, (0, -.43), (.99, .76))
    return smin(lobes, chin, .12)


MASK_T = .022


def on_mask(uv):
    p, n = face(uv)
    return p + n * MASK_T, n


# --- eyes: an ellipsoid bead in its own frame (columns: right, forward, up)
EYE_R = A([.160, .080, .188])
EYE_ROLL = 11


def eye_frame():
    p, n = on_mask(A([[.50, -.045]]))
    f = n[0] * .75 + A([0, -1, 0]) * .25
    f /= np.linalg.norm(f)
    up = A([.05, 0, 1.])
    r = np.cross(up, f)            # his left eye: right = towards +X seen from the front
    r /= np.linalg.norm(r)
    if r[0] < 0:
        r = -r
    u = np.cross(f, r)
    if u[2] < 0:
        u = -u
    a = math.radians(EYE_ROLL)      # outer corners a little lower: kind, never cross
    r, u = r * math.cos(a) - u * math.sin(a), u * math.cos(a) + r * math.sin(a)
    return p[0] - f * .008, np.stack([r, f, u], -1)


def bead(n, k=1.):
    d, q = cube_sphere(n)
    c, F = eye_frame()
    return (d * EYE_R * k) @ F.T + c, q


def eye_surf(k=1.0):
    c, F = eye_frame()

    def s(uv):
        y = np.sqrt(np.maximum(.02, 1 - (uv ** 2).sum(1)))
        u = np.stack([uv[:, 0], y, uv[:, 1]], -1)
        n = (u / EYE_R) @ F.T
        n /= np.linalg.norm(n, axis=1, keepdims=True)
        return (u * EYE_R * k) @ F.T + c, n
    return s


def rim_angle(al, mid, side, tilt):
    """Edge of a lid as a height on the eye (-1..1): in the middle, at the corners, and a slope outwards."""
    x, c = np.sin(al), np.cos(al)
    z = mid + (side - mid) * x * x + tilt * x
    if abs(mid) > .9:                      # open: folded away round the edge of the bead
        return np.full(len(al), math.copysign(math.radians(90), mid))
    return np.arcsin(np.clip(z / np.maximum(c, 1e-3), -.985, .985))


def lid(mid, side, tilt=0, upper=True, na=20, ns=8, k_out=1.075, k_in=1.01):
    """A thin cap of clay over the bead."""
    c, F = eye_frame()
    al = np.radians(np.linspace(-86, 86, na + 1))
    rim = rim_angle(al, mid, side, tilt)
    back = math.radians(140 if upper else -140)
    rows = [(back + (rim - back) * (j / ns), k_out) for j in range(ns + 1)]      # outer skin, back to rim
    sg = 1 if upper else -1
    for a, k in ((.03, .985), (.035, .93), (.012, .90)):                         # rounded lip turning in
        rows.append((rim - sg * a, k_in + (k_out - k_in) * (k - .9) / .1))
    P = A([(np.stack([np.sin(al), np.cos(al) * np.cos(psi), np.cos(al) * np.sin(psi)], -1) * (EYE_R * k)) @ F.T + c
           for psi, k in rows])
    R, N, _ = P.shape
    q = [(i * N + j, i * N + j + 1, (i + 1) * N + j + 1, (i + 1) * N + j) for i in range(R - 1) for j in range(N - 1)]
    v = P.reshape(-1, 3)
    a, b, cc = (v[[t[i] for t in q]] for i in (0, 1, 2))
    if (np.cross(b - a, cc - a) * (a - c)).sum() < 0:
        q = [t[::-1] for t in q]
    return v, q


def lash(mid, side, tilt=0, r=.0085, k=1.05, na=20):
    c, F = eye_frame()
    al = np.radians(np.linspace(-66, 66, na + 1))
    rim = rim_angle(al, mid, side, tilt) - .03
    u = np.stack([np.sin(al), np.cos(al) * np.cos(rim), np.cos(al) * np.sin(rim)], -1)
    t = np.linspace(-1, 1, na + 1)
    return tube((u * (EYE_R * k)) @ F.T + c, r * (.35 + .65 * np.sqrt(np.maximum(0, 1 - t ** 4))), 6)


# --- ears: a pinched cup of clay
EAR_C = A([.475, .03, 1.37 + .455])
EAR_R = rot("Y", 27) @ rot("Z", 14) @ rot("X", 6)


def f_ear(p):
    q = (p - EAR_C) @ EAR_R
    q = np.stack([q[:, 0] * (1 + .9 * np.clip(q[:, 2], 0, .3)), q[:, 1], q[:, 2]], -1)     # a soft petal, not a disc
    d = ell(q, (0, 0, .02), (.215, .080, .265))
    d = smin(d, ell(q, (0, .01, -.13), (.15, .10, .13)), .08)
    return smax(d, -ell(q, (0, -.105, .02), (.158, .125, .205)), .03)


def ear_chart(uv):
    o = np.stack([uv[:, 0], np.full(len(uv), .03), uv[:, 1]], -1) @ EAR_R.T + EAR_C
    d = np.repeat((EAR_R @ A([0, -1., 0]))[None], len(uv), 0)
    p = march(f_ear, o, d, .3)
    return p, grad(f_ear, p, 8e-3)


# --- body with arms and legs
def f_torso(p):
    d = ell(p, (0, .0, .40), (.355, .315, .345))
    return smin(d, ell(p, (0, .01, .70), (.265, .225, .27)), .16)


def mir(p):
    return np.stack([np.abs(p[:, 0]), p[:, 1], p[:, 2]], -1)


def f_body(p):
    q = mir(p)
    d = f_torso(q)
    arm = smin(cap(q, SH, EL, .105, .088), cap(q, EL, WR - A([.075, 0, -.024]), .088, .080), .04)
    d = smin(d, arm, .07)
    leg = cap(q, HIP, AN, .15, .098)
    return smin(d, leg, .07)


def belly_chart(uv):
    o = np.stack([uv[:, 0], np.zeros(len(uv)), uv[:, 1]], -1)
    p = march(f_torso, o, np.repeat(A([[0, -1., 0]]), len(uv), 0), 1.)
    return p, grad(f_torso, p, 6e-3)


# --- feet, relative to the ankle; toes towards -Y
def f_foot(p):
    q = p - AN
    d = ell(q, (0, -.065, -.02), (.125, .175, .092))
    for x in (-.072, .0, .072):
        d = smin(d, ell(q, (x, -.19 + abs(x) * .45, -.035), (.047, .065, .055)), .022)
    return smax(d, -(q[:, 2] + .092), .03)


# --- mitts, relative to the wrist: fingers +X, palm -Y, thumb +Z
def f_mitt(p):
    q = p - WR
    x = q[:, 0]
    q = np.stack([x, q[:, 1] + .38 * np.clip(x, 0, 1) ** 2, q[:, 2]], -1)
    d = ell(q, (.19, 0, -.01), (.19, .118, .165))
    d = smin(d, ell(q, (.335, 0, -.02), (.165, .105, .160)), .10)
    d = smin(d, cap(q, (.0, 0, 0), (.12, 0, 0), .09, .10), .05)
    th = cap(q, (.07, -.02, .06), (.205, -.045, .285), .078, .074)
    return smin(d, th, .024)


def palm_chart(uv):
    o = np.stack([uv[:, 0], -.38 * uv[:, 0] ** 2, uv[:, 1]], -1) + WR
    p = march(f_mitt, o, np.repeat(A([[0, -1., 0]]), len(uv), 0), .4)
    return p, grad(f_mitt, p, 8e-3)


def cuff():
    ribs, per = 13, 6
    n = ribs * per
    a = np.arange(n) * 2 * math.pi / n
    prof = []                                     # rounded rectangle, x along the arm, r outwards
    x0, x1, r0, r1, c = -.105, .045, .080, .136, .026
    for cx, cr, s in ((x0 + c, r1 - c, 180), (x1 - c, r1 - c, 90)):
        for t in (0, 30, 60, 90):
            w = math.radians(s - t)
            prof.append((cx + c * math.cos(w), cr + c * math.sin(w), 1.))
    prof = [(x0 + .014, .012, 0.), (x0 + .008, r0, 0.)] + prof + [(x1 - .004, r0, 0.)]
    rings = []
    for x, r, k in prof:
        rr = r + k * .016 * (np.abs(np.cos(a * ribs / 2)) ** .8 - .6)
        rings.append(np.stack([np.full(n, x) + k * .003 * np.sin(3 * a), rr * np.cos(a), rr * np.sin(a)], -1) + WR)
    v, q = loft(A(rings), cap_ends=False)
    c0, e = v[n * 3], v[n * 3] - WR
    nrm = np.cross(v[q[n * 3][1]] - v[q[n * 3][0]], v[q[n * 3][2]] - v[q[n * 3][0]])
    if nrm @ A([0, e[1], e[2]]) < 0:
        q = [t[::-1] for t in q]
    return v, q


# --- tail: a paddle, straight along +Y in the bind pose
def tail_w(s, side=0.):
    w = .100 + .215 * sstep(.04, .62, s)
    end = np.clip((s - .68) / .32, 0, 1)
    t = (s * 5.2 + .23 * side) % 1.                 # tufts cut with a modelling tool, all sweeping to the tip
    t = np.where(t < .86, t / .86, (1 - t) / .14)
    clump = 1 - .115 * sstep(.22, .42, s) * sstep(1., .86, s) * (1 - t) ** 1.3
    return w * np.sqrt(np.maximum(0, 1 - end ** 2.4)) * clump


def tail_t(s):
    t = .085 + .040 * sstep(0, .5, s)
    end = np.clip((s - .80) / .20, 0, 1)
    return t * np.sqrt(np.maximum(0, 1 - end ** 2.2))


def tail():
    S = 1 - (1 - np.linspace(0, 1, 64)) ** 1.15
    S = np.clip(S, 0, .9985)
    n = 24
    a = np.arange(n) * 2 * math.pi / n
    rings = []
    for s in S:
        c, sn = np.cos(a), np.sin(a)
        x = np.sign(c) * np.abs(c) ** .82 * tail_w(s, np.sign(c) * np.minimum(1, np.abs(c) * 1.5))
        z = np.sign(sn) * np.abs(sn) ** .82 * tail_t(s)
        rings.append(np.stack([x, np.full(n, s * TAIL_L), z], -1) + TAILROOT)
    v, q = fix_out(*loft(A(rings)))
    return v, q


def tail_chart(side):
    def s(uv):                                    # uv: along x, along the tail
        sv = uv[:, 1] / TAIL_L
        k = np.abs(uv[:, 0]) / np.maximum(tail_w(sv), 1e-6)
        for _ in range(3):                        # follow the tufts at the edge
            sd = np.sign(uv[:, 0]) * np.minimum(1, k ** (1 / .82) * 1.5)
            k = np.clip(np.abs(uv[:, 0]) / np.maximum(tail_w(sv, sd), 1e-6), 0, .98)
        z = tail_t(sv) * (1 - k ** (2 / .82)) ** (.82 / 2)
        p = np.stack([uv[:, 0], uv[:, 1], side * z], -1) + TAILROOT
        n = np.stack([side * 0 + uv[:, 0] * .9, 0 * z, side * np.full(len(z), .32)], -1)
        return p, n / np.linalg.norm(n, axis=1, keepdims=True)
    return s


# --- membrane: a sheet of clay from wrist to ankle
MU, MV = 14, 16


def membrane():
    pts, uvs = [], []
    ph = [(0, 1.)]
    a0, a1 = A([.20, .0, .66]), A([.74, .0, .515])
    g0, g1 = A([.26, .0, .22]), A([.40, .0, .115])
    layers = []
    for side in (1, -1):
        for i in range(MU + 1):
            for j in range(MV + 1):
                u, v = i / MU, j / MV
                uu = u * (1 - .13 * 4 * v * (1 - v) * u)           # slightly concave free edge
                a = a0 + (a1 - a0) * uu
                g = g0 + (g1 - g0) * uu
                p = a + (g - a) * v
                t = .017 + .012 * sstep(.75, .97, u)              # a thicker rolled hem
                if i == MU:
                    t *= .35
                pts.append(p + A([0, -side * t, 0]))
                uvs.append((uu, v))
    n = (MU + 1) * (MV + 1)
    ix = lambda s, i, j: s * n + i * (MV + 1) + j
    q = []
    for i in range(MU):
        for j in range(MV):
            q.append((ix(0, i, j), ix(0, i + 1, j), ix(0, i + 1, j + 1), ix(0, i, j + 1))[::-1])
            q.append((ix(1, i, j), ix(1, i + 1, j), ix(1, i + 1, j + 1), ix(1, i, j + 1)))
    for j in range(MV):
        q.append((ix(0, MU, j), ix(1, MU, j), ix(1, MU, j + 1), ix(0, MU, j + 1))[::-1])
    return A(pts), q, A(uvs)


# ------------------------------------------------------------------ materials
def nodes(mat):
    mat.use_nodes = True
    return mat.node_tree.nodes, mat.node_tree.links


def clay(name, hexa, rough=.62, sss=.10, bump=1., spec=.35, sheen=0., hue2=None, trans=0., prints=1., radius=(1, .5, .35), mott=.05, comb=0., glow=0.):
    m = bpy.data.materials.new(name)
    N, L = nodes(m)
    b = N["Principled BSDF"]
    b.inputs["Roughness"].default_value = rough
    b.inputs["Specular IOR Level"].default_value = spec
    b.inputs["Subsurface Weight"].default_value = sss
    b.inputs["Subsurface Radius"].default_value = radius
    b.inputs["Subsurface Scale"].default_value = .06
    b.inputs["Sheen Weight"].default_value = sheen
    b.inputs["Sheen Roughness"].default_value = .45
    b.inputs["Emission Color"].default_value = (*lin(hue2 or hexa), 1)      # a little daylight held in thin clay
    b.inputs["Emission Strength"].default_value = glow
    m.diffuse_color = (*lin(hexa), 1)

    def nd(t, **kw):
        n = N.new(t)
        for k, v in kw.items():
            if k in n.inputs:
                n.inputs[k].default_value = v
            else:
                setattr(n, k, v)
        return n

    def math_(op, a, b_=None, c=None):
        n = nd("ShaderNodeMath", operation=op)
        for i, x in enumerate((a, b_, c)):
            if x is None:
                continue
            if isinstance(x, (int, float)):
                n.inputs[i].default_value = x
            else:
                L.new(x, n.inputs[i])
        return n.outputs[0]

    at = nd("ShaderNodeAttribute", attribute_name="rest")
    P = at.outputs["Vector"]

    def noise_(scale, detail=2., vec=P, dist=0.):
        n = nd("ShaderNodeTexNoise", Scale=scale, Detail=detail, Distortion=dist)
        L.new(vec, n.inputs["Vector"])
        return n.outputs[0]
    # colour: very slight mottling, as in kneaded clay
    c = A(lin(hexa))
    mix = nd("ShaderNodeMix", data_type="RGBA")
    mix.inputs[6].default_value = (*(c * (1 - mott * 1.6)), 1)
    mix.inputs[7].default_value = (*np.minimum(1, c * (1 + mott * .8)), 1)
    L.new(noise_(5., 3.), mix.inputs[0])
    L.new(mix.outputs[2], b.inputs["Base Color"])
    # relief: thumb dents, grain and, here and there, a fingerprint
    dents = nd("ShaderNodeTexVoronoi", feature="SMOOTH_F1", Scale=5.5, Smoothness=.8)
    L.new(P, dents.inputs["Vector"])
    h = math_("MULTIPLY", dents.outputs["Distance"], .035)
    h = math_("ADD", h, math_("MULTIPLY", noise_(13., 2.), .014))
    h = math_("ADD", h, math_("MULTIPLY", noise_(70., 3.), .0022))
    if comb:                                    # drawn along the tail with a comb-like tool
        mp = nd("ShaderNodeMapping")
        mp.inputs["Scale"].default_value = (1, .055, 1)
        L.new(P, mp.inputs["Vector"])
        h = math_("ADD", h, math_("MULTIPLY", noise_(24., 1.5, mp.outputs[0], .3), .030 * comb))
    if prints:
        cell = nd("ShaderNodeTexVoronoi", feature="F1", Scale=2.6)
        L.new(P, cell.inputs["Vector"])
        warp = math_("MULTIPLY", noise_(3.6, 1.5), 74.)
        ridg = math_("SINE", math_("ADD", math_("MULTIPLY", cell.outputs["Distance"], 520.), warp))
        ramp = nd("ShaderNodeMapRange")
        ramp.inputs[1].default_value = .21
        ramp.inputs[2].default_value = .07
        L.new(cell.outputs["Distance"], ramp.inputs[0])
        mask = math_("MULTIPLY", ramp.outputs[0], math_("GREATER_THAN", nd_sep(N, L, cell.outputs["Color"]), .45))
        h = math_("ADD", h, math_("MULTIPLY", math_("MULTIPLY", ridg, mask), .0009 * prints))
    bp = nd("ShaderNodeBump", Strength=min(1., .8 * bump), Distance=1.)
    L.new(h, bp.inputs["Height"])
    L.new(bp.outputs[0], b.inputs["Normal"])
    if trans:                                   # light passing through thin clay
        t = nd("ShaderNodeBsdfTranslucent")
        t.inputs[0].default_value = (*lin(hue2 or hexa), 1)
        L.new(bp.outputs[0], t.inputs["Normal"])
        ms = nd("ShaderNodeMixShader")
        ms.inputs[0].default_value = trans
        L.new(b.outputs[0], ms.inputs[1])
        L.new(t.outputs[0], ms.inputs[2])
        L.new(ms.outputs[0], N["Material Output"].inputs[0])
    return m


def nd_sep(N, L, col):
    s = N.new("ShaderNodeSeparateColor")
    L.new(col, s.inputs[0])
    return s.outputs[0]


def eye_material():
    m = bpy.data.materials.new("eye")
    N, L = nodes(m)
    b = N["Principled BSDF"]
    b.inputs["Roughness"].default_value = .22
    b.inputs["Specular IOR Level"].default_value = 0.
    m.diffuse_color = (*lin(COL["ink"]), 1)
    at = N.new("ShaderNodeAttribute")
    at.attribute_name = "eyeglow"
    mix = N.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    mix.inputs[6].default_value = (*lin("#171C2C"), 1)
    mix.inputs[7].default_value = (*lin("#3B4A7C"), 1)
    L.new(at.outputs["Fac"], mix.inputs[0])
    L.new(mix.outputs[2], b.inputs["Base Color"])
    return m


def plain(name, hexa, rough=.4, emit=0., spec=.4):
    m = bpy.data.materials.new(name)
    N, _ = nodes(m)
    b = N["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*lin(hexa), 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Specular IOR Level"].default_value = spec
    b.inputs["Emission Color"].default_value = (*lin(hexa), 1)
    b.inputs["Emission Strength"].default_value = emit
    m.diffuse_color = (*lin(hexa), 1)
    return m


# ------------------------------------------------------------------ rig
RIG = None
BONES = {}


def bone_table():
    b = {"root": ((0, 0, 0), (0, 0, .15), None), "body": ((0, 0, .15), (0, 0, .50), "root"),
         "chest": ((0, 0, .50), tuple(NECK), "body"), "head": (tuple(NECK), (0, .02, 1.6), "chest")}
    for s, x in ((".L", 1), (".R", -1)):
        m = lambda p: (p[0] * x, p[1], p[2])
        e0 = EAR_C + EAR_R @ A([0, 0, -.2])
        e1 = EAR_C + EAR_R @ A([0, 0, .2])
        b["ear" + s] = (m(e0), m(e1), "head")
        b["upperarm" + s] = (m(SH), m(EL), "chest")
        b["forearm" + s] = (m(EL), m(WR), "upperarm" + s)
        b["hand" + s] = (m(WR), m(WR + A([.3, 0, 0])), "forearm" + s)
        b["leg" + s] = (m(HIP), m(AN), "body")
        b["foot" + s] = (m(AN), m(AN + A([0, -.15, 0])), "leg" + s)
    for i in range(TAIL_N):
        a = TAILROOT + A([0, TAIL_L * i / TAIL_N, 0])
        c = TAILROOT + A([0, TAIL_L * (i + 1) / TAIL_N, 0])
        b[f"tail{i}"] = (tuple(a), tuple(c), f"tail{i - 1}" if i else "body")
    return b


def build_rig():
    global RIG
    arm = bpy.data.armatures.new("TipRig")
    RIG = bpy.data.objects.new("TipRig", arm)
    bpy.context.collection.objects.link(RIG)
    bpy.context.view_layer.objects.active = RIG
    bpy.ops.object.mode_set(mode="EDIT")
    for n, (h, t, p) in bone_table().items():
        e = arm.edit_bones.new(n)
        e.head, e.tail = h, t
        if p:
            e.parent = arm.edit_bones[p]
        e.inherit_scale = "NONE"
    bpy.ops.object.mode_set(mode="OBJECT")
    for b in arm.bones:
        BONES[b.name] = b.matrix_local.copy()
    RIG.hide_render = True


def w_body(p):
    """Skin weights for anything on the body, as a function of place."""
    W = {}
    z = sstep(.34, .66, p[:, 2])
    left = 1 - z
    W["body"], W["chest"] = left, z
    for s, x in ((".L", 1), (".R", -1)):
        q = p * A([x, 1, 1])
        ax = (EL - SH) / np.linalg.norm(EL - SH)
        pr = (q - SH) @ ax
        near = 1 - sstep(.14, .24, np.minimum(seg_dist(q, SH, EL), seg_dist(q, EL, WR)))
        arm = sstep(-.02, .16, pr) * near * (q[:, 0] > 0)
        fx = (WR - EL) / np.linalg.norm(WR - EL)
        fore = sstep(-.09, .09, (q - EL) @ fx)
        lx = (AN - HIP) / np.linalg.norm(AN - HIP)
        leg = sstep(-.05, .13, (q - HIP) @ lx) * (1 - sstep(.13, .24, seg_dist(q, HIP, AN))) * (q[:, 0] > 0)
        for k in ("body", "chest"):
            W[k] = W[k] * (1 - arm) * (1 - leg)
        W["upperarm" + s] = arm * (1 - fore)
        W["forearm" + s] = arm * fore
        W["leg" + s] = leg * (1 - arm)
    return W


def w_tail(p):
    t = np.clip((p[:, 1] - TAILROOT[1]) / TAIL_L * TAIL_N, 0, TAIL_N - 1e-4) - .5
    W = {}
    for i in range(TAIL_N):
        d = np.abs(t - i)
        w = np.where(d < .5, .75 - d * d, np.where(d < 1.5, .5 * (1.5 - d) ** 2, 0))
        W[f"tail{i}"] = w
    return W


def w_membrane(uv, s):
    u, v = uv[:, 0], uv[:, 1]
    out = sstep(0, .30, u)
    fore = sstep(.36, .64, u)
    vv = v
    a = out * (1 - vv)
    return {"chest": (1 - out) * (1 - v), "body": (1 - out) * v, "upperarm" + s: a * (1 - fore),
            "forearm" + s: a * fore, "leg" + s: out * vv}


OBJ = {}
SMOOTH = 1


def mk(name, v, q, mat, weights, keys=None, attrs=None):
    me = bpy.data.meshes.new(name)
    me.from_pydata(np.asarray(v).tolist(), [], [tuple(int(i) for i in t) for t in q])
    me.validate()
    me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
    a = me.attributes.new("rest", "FLOAT_VECTOR", "POINT")
    a.data.foreach_set("vector", np.asarray(v, dtype=np.float32).ravel())
    for k, val in (attrs or {}).items():
        a = me.attributes.new(k, "FLOAT", "POINT")
        a.data.foreach_set("value", np.asarray(val, dtype=np.float32))
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    if isinstance(weights, str):
        weights = {weights: np.ones(len(v))}
    tot = sum(weights.values())
    for b, w in weights.items():
        g = ob.vertex_groups.new(name=b)
        w = w / np.maximum(tot, 1e-9)
        for i in np.nonzero(w > .002)[0]:
            g.add([int(i)], float(w[i]), "REPLACE")
    if keys:
        ob.shape_key_add(name="Basis")
        for k, kv in keys.items():
            sk = ob.shape_key_add(name=k)
            sk.data.foreach_set("co", np.asarray(kv, dtype=np.float32).ravel())
            sk.value = 0
    ob.parent = RIG
    md = ob.modifiers.new("Rig", "ARMATURE")
    md.object = RIG
    sb = ob.modifiers.new("Picture smoothing", "SUBSURF")     # stills only: the counted, exported mesh is the one below it
    sb.levels, sb.render_levels = 0, SMOOTH
    sb.show_viewport = False
    OBJ[name] = ob
    return ob


def both(name, v, q, mat, wfun, keys=None, attrs=None):
    """His left part and its mirror image."""
    F = A([-1, 1, 1])
    for s in (".L", ".R"):
        if s == ".L":
            mk(name + s, v, q, mat, wfun(v, s), keys, attrs)
        else:
            mk(name + s, v * F, [t[::-1] for t in q], mat, wfun(v * F, s),
               {k: kv * F for k, kv in keys.items()} if keys else None, attrs)




def build_tip():
    build_rig()
    M = {k: clay(k, COL[k], **kw) for k, kw in dict(
        fur=dict(radius=(.5, .6, 1.)), dark=dict(radius=(.5, .6, 1.)),
        light=dict(radius=(.6, .7, 1.), comb=1.), cream=dict(sss=.16, bump=.8, mott=.025),
        mitt=dict(sss=.14, rough=.68, sheen=.15, prints=1.7), palm=dict(sss=.14, rough=.68),
        cheek=dict(sss=.2, bump=.7)).items()}
    M["skin"] = clay("skin", "#9AA9D0", trans=.42, hue2="#C2CDEB", sss=0)
    M["earfur"] = clay("earfur", COL["fur"], trans=.14, hue2="#C79AA8", sss=.05)
    M["earin"] = clay("earin", COL["cheek"], trans=.35, hue2="#FF9C80", sss=.1, glow=.20)
    M["cuff"] = clay("cuff", COL["cream"], sss=.12, bump=.7, prints=0, sheen=.2, mott=.03)
    M["eye"] = eye_material()
    M["glint"] = plain("glint", "#FFFFFF", emit=.9)
    M["ink"] = plain("ink", COL["ink"], .35)
    M["mouth"] = plain("mouth", COL["mouth"], .6)
    M["tongue"] = clay("tongue", COL["tongue"], prints=0, bump=.4)
    M["tooth"] = plain("tooth", "#FFF8EC", .35)

    # head
    d, q = cube_sphere(18)
    v = march(f_head, HC, d, 1.)
    n = grad(f_head, v, 6e-3)
    mk("head", v + n * lumps(v, .005)[:, None], q, M["fur"], "head")
    r = outline_from(f_mask, (0, -.12))
    mk("mask", *patch(r, (0, -.12), face, MASK_T, 15, .045, .03), M["cream"], "head")
    # cheeks: pellets pressed flat
    ck = lambda ph: 1 / np.sqrt((np.cos(ph) / .165) ** 2 + (np.sin(ph) / .115) ** 2)
    cv, cq = patch(ck, (.86, -.44), on_mask, .010, 7, .05, .02, dome=.012)
    both("cheek", cv, cq, M["cheek"], lambda v, s: "head")
    # eyes
    ev, eq = bead(8)
    c, F = eye_frame()
    loc = ((ev - c) @ F) / EYE_R
    glow = sstep(.15, -.85, loc[:, 2]) * sstep(1.05, .45, np.hypot(loc[:, 0], loc[:, 2] + .15)) * .5
    both("eye", ev, eq, M["eye"], lambda v, s: "head", attrs=dict(eyeglow=glow))
    # both eyes catch the same light, so the glints are not mirrored
    for s in (".L", ".R"):
        flip = 1 if s == ".L" else -1
        parts = []
        for (x, y), (rx, ry) in (((-.34, .36), (.245, .23)), ((.30, -.36), (.115, .105))):
            o = lambda ph, rx=rx, ry=ry: 1 / np.sqrt((np.cos(ph) / rx) ** 2 + (np.sin(ph) / ry) ** 2)
            gv, gq = patch(o, (x * flip, y), eye_surf(1.0), .004, 4, .05, .012)
            parts.append((gv * A([flip, 1, 1]), gq if flip > 0 else [t[::-1] for t in gq]))
        mk("glint" + s, *merge(*parts), M["glint"], "head")
    # a blink runs open > soft > half > low > closed, so that the lid always rolls over the eye
    lids = dict(open=(.93, .93, 0), soft=(.62, .40, -.05), half=(.22, .05, -.05), low=(-.18, -.10, 0), closed=(-.50, -.02, 0),
                happy=(.10, -.46, 0))
    lsh = dict(open=(.002, .86), soft=(.007, 1.05), half=(.0095, 1.05), low=(.0105, 1.05), closed=(.0115, 1.055), happy=(.0125, 1.055))
    lv, lq = lid(*lids["open"])
    both("lid_up", lv, lq, M["cream"], lambda v, s: "head", {k: lid(*lids[k])[0] for k in lids if k != "open"})
    hv, hq = lash(*lids["open"], *lsh["open"])
    both("lash", hv, hq, M["ink"], lambda v, s: "head", {k: lash(*lids[k], *lsh[k])[0] for k in lids if k != "open"})
    low = dict(open=(-.96, -.96), smile=(-.70, -.62), closed=(-.54, -.05), happy=(.06, -.50))
    lv, lq = lid(*low["open"], upper=False)
    both("lid_low", lv, lq, M["cream"], lambda v, s: "head", {k: lid(*low[k], upper=False)[0] for k in low if k != "open"})
    # nose and mouths (replacement mouths, as on a real puppet)
    p, nn = on_mask(A([[0, -.375]]))
    d, q = cube_sphere(5)
    w = 1 + .28 * d[:, 2]
    nv = np.stack([d[:, 0] * .052 * w, d[:, 1] * .034, d[:, 2] * .034], -1) @ rot("X", -8).T + p[0] + nn[0] * .006
    mk("nose", nv, q, M["ink"], "head")

    def mouth_line(k_up, width=.17, sag=.072, y0=-.565):
        a = np.linspace(-1, 1, 25)
        b = y0 - sag * np.abs(np.sin(np.pi * np.abs(a) ** .85)) ** .8 + k_up * np.maximum(0, np.abs(a) - .55)
        P, N_ = on_mask(np.stack([a * width, b], -1))
        return tube(P + N_ * .003, .0115 * (.6 + .4 * np.sqrt(np.maximum(0, 1 - a ** 4))), 6)
    mv, mq = mouth_line(.05)
    mk("mouth_line", mv, mq, M["ink"], "head", dict(calm=mouth_line(.0, .13, .045)[0], grin=mouth_line(.12, .23, .09)[0]))
    fm = lambda p: smax(ell2(p, (0, -.60), (.195, .235)), p[:, 1] + .575 - .10 * np.abs(p[:, 0]), .03)
    om = outline_from(fm, (0, -.66))
    mk("mouth_open", *patch(om, (0, -.66), on_mask, .006, 7, .02, .02), M["mouth"], "head")
    ft = lambda p: smax(fm(p) + .022, ell2(p, (0, -.82), (.16, .11)), .01)
    mk("tongue", *patch(outline_from(ft, (0, -.77)), (0, -.77), on_mask, .010, 5, .03, .02, dome=.006), M["tongue"], "head")

    # ears and tuft
    v, q = sdf_mesh(f_ear, EAR_C - .36, EAR_C + .36, .012, 620)
    both("ear", v, q, M["earfur"], lambda v, s: "ear" + s)
    eo = lambda ph: 1 / np.sqrt((np.cos(ph) / .128) ** 2 + (np.sin(ph) / .165) ** 2)
    v, q = patch(eo, (0, .018), ear_chart, .010, 8, .03, .02)
    both("ear_in", v, q, M["earin"], lambda v, s: "ear" + s)
    top = HC + A([0, -.10, .50])
    parts = []
    for bx, dx, hh, lean, r0 in ((-.052, -.120, .125, .02, .054), (.0, .050, .205, -.03, .064), (.066, .130, .100, .02, .047)):
        t = np.sin(np.linspace(0, 1, 13) * math.pi / 2 * .985)
        path = np.stack([bx + dx * t ** 1.7, lean * t + .03 * t * t, -.05 + (hh + .05) * t], -1) + top
        parts.append(tube(path, r0 * (1 - .22 * t) * np.sqrt(np.maximum(.004, 1 - t ** 3.4)), 12))
    mk("tuft", *merge(*parts), M["fur"], "head")

    # body
    v, q = sdf_mesh(f_body, (-1, -.45, -.1), (1, .45, 1.05), .016, 2100)
    mk("body", v, q, M["fur"], w_body(v))
    fb = lambda p: smin(ell2(p, (0, .37), (.225, .255)), ell2(p, (0, .66), (.165, .20)), .1)
    v, q = patch(outline_from(fb, (0, .45)), (0, .45), belly_chart, .018, 13, .04, .025)
    mk("belly", v, q, M["cream"], w_body(v))
    v, q = sdf_mesh(f_foot, AN - .32, AN + .32, .010, 620)
    both("foot", v, q, M["dark"], lambda v, s: "foot" + s)

    # mitts
    v, q = sdf_mesh(f_mitt, WR + A([-.14, -.35, -.3]), WR + A([.62, .25, .45]), .012, 1250)
    both("mitt", v, q, M["mitt"], lambda v, s: "hand" + s)
    po = lambda ph: 1 / np.sqrt((np.cos(ph) / .150) ** 2 + (np.sin(ph) / .100) ** 2)
    v, q = patch(po, (.285, -.02), palm_chart, .008, 9, .03, .02)
    both("palm", v, q, M["palm"], lambda v, s: "hand" + s)
    v, q = cuff()
    both("cuff", v, q, M["cuff"], lambda v, s: "hand" + s)

    # membrane and tail
    v, q, uv = membrane()
    both("membrane", v, q, M["skin"], lambda _, s: w_membrane(uv, s))
    v, q = tail()
    mk("tail", v, q, M["light"], w_tail(v))
    tc = (0, 1.03)
    ft = lambda p: ell2(np.stack([p[:, 0] / (1 + .34 * np.clip((p[:, 1] - 1.0) / .5, -1, 1)), p[:, 1]], -1), (0, 1.0), (.128, .49))
    parts = []
    for side in (1, -1):
        parts.append(patch(outline_from(ft, tc), tc, tail_chart(side), .009, 10, .03, .028))
    v, q = merge(*parts)
    mk("tail_core", v, q, M["dark"], w_tail(v))


# ------------------------------------------------------------------ posing
def M4(R=None, t=(0, 0, 0)):
    m = np.eye(4)
    if R is not None:
        m[:3, :3] = R
    m[:3, 3] = t
    return m


def about(R, c):
    return M4(None, c) @ M4(R) @ M4(None, -A(c))


def app(m, p):
    return m[:3, :3] @ A(p) + m[:3, 3]


def seg_map(a, b, a2, b2, R0):
    d = R0 @ (b - a)
    e = b2 - a2
    R = np.array(Vector(d).rotation_difference(Vector(e)).to_matrix()) @ R0
    u = (b - a) / np.linalg.norm(b - a)
    s = np.linalg.norm(e) / np.linalg.norm(b - a)
    S = np.eye(3) + (s - 1) * np.outer(u, u)
    return M4(None, a2) @ M4(R @ S) @ M4(None, -a)


def unit(v):
    v = A(v, float)
    return v / np.linalg.norm(v)


def pose(body=None, chest=None, head=(0, 0, 0), arms=None, legs=None, tailpts=None, tailn=(0, -1, 0),
         ears=((0, 0, 0), (0, 0, 0)), lid_up={}, lid_low={}, mouth="line", mouth_keys={}, neck=0.):
    """body/chest: 4x4 moves. head: (turn, nod, tilt) degrees. arms: per side
    (wrist, elbow hint, finger direction, palm direction, and how loosely the elbow bends)."""
    D = {"root": np.eye(4)}
    D["body"] = np.eye(4) if body is None else body
    D["chest"] = D["body"] @ (np.eye(4) if chest is None else about(chest, (0, 0, .5)))
    turn, nod, tilt = head
    D["head"] = D["chest"] @ M4(None, (0, 0, -neck)) @ about(rot("Z", turn) @ rot("Y", tilt) @ rot("X", nod), NECK)
    mx = np.diag([-1., 1, 1])
    for i, s in enumerate((".L", ".R")):
        X = np.eye(3) if i == 0 else mx
        e0 = X @ (EAR_C + EAR_R @ A([0, 0, -.2]))
        fw, si, tw = ears[i]
        sg = 1 if i == 0 else -1
        D["ear" + s] = D["head"] @ about(rot("Y", si * sg) @ rot("X", fw) @ rot("Z", tw * sg), e0)
        wr, hint, f, n, slack = (*arms[i], 1.10)[:5]
        wr, hint, f, n = A(wr, float), A(hint, float), unit(f), A(n, float)
        S = app(D["chest"], X @ SH)
        Rc = D["chest"][:3, :3]
        L1, L2 = np.linalg.norm(EL - SH), np.linalg.norm(WR - EL)
        # the cuff hides the wrist joint; the arm may stretch a little, as clay does
        d = wr - S
        L = np.linalg.norm(d)
        k = max(min(1., L * slack / (L1 + L2)), slack > 1.10 and L * slack / (L1 + L2), L / ((L1 + L2) * .985), .70)
        l1, l2 = L1 * k, L2 * k
        a = (l1 * l1 - l2 * l2 + L * L) / (2 * L)
        h = math.sqrt(max(0, l1 * l1 - a * a))
        u = d / L
        side = hint - S
        side = side - u * (side @ u)
        E = S + u * a + unit(side) * h
        D["upperarm" + s] = seg_map(X @ SH, X @ EL, S, E, Rc)
        D["forearm" + s] = seg_map(X @ EL, X @ WR, E, wr, D["upperarm" + s][:3, :3])
        n = unit(n - f * (n @ f))
        t = np.cross(n, f) if i == 0 else np.cross(f, n)
        # rest frame: fingers +-X, palm -Y, thumb +Z
        rest = np.stack([X @ A([1., 0, 0]), A([0, -1., 0]), A([0, 0, 1.])], -1)
        R = np.stack([f, n, t], -1) @ rest.T
        D["hand" + s] = M4(None, wr) @ M4(R) @ M4(None, -(X @ WR))
        an, fr = legs[i]
        an = A(an, float)
        D["leg" + s] = seg_map(X @ HIP, X @ AN, app(D["body"], X @ HIP), an, D["body"][:3, :3])
        D["foot" + s] = M4(None, an) @ M4(fr) @ M4(None, -(X @ AN))
    # tail along a smooth curve
    pts = A(tailpts, float)
    root = app(D["body"], TAILROOT)
    pts = np.vstack([root, pts])
    t = np.linspace(0, len(pts) - 1, TAIL_N * 12 + 1)
    crv = A([catmull(pts, x) for x in t])
    ln = np.r_[0, np.cumsum(np.linalg.norm(np.diff(crv, axis=0), axis=1))]
    J = A([[np.interp(x, ln, crv[:, c]) for c in range(3)] for x in np.linspace(0, ln[-1], TAIL_N + 1)])
    nn = A(tailn, float)
    if nn.ndim == 1:
        nn = np.stack([nn, nn])
    for i in range(TAIL_N):
        k = i / (TAIL_N - 1)
        n = nn[0] * (1 - k) + nn[1] * k
        y = unit(J[i + 1] - J[i])
        z = unit(n - y * (n @ y))
        R = np.stack([np.cross(y, z), y, z], -1)
        a = TAILROOT + A([0, TAIL_L * i / TAIL_N, 0])
        sc = np.linalg.norm(J[i + 1] - J[i]) / (TAIL_L / TAIL_N)
        D[f"tail{i}"] = M4(None, J[i]) @ M4(R @ np.diag([1, sc, 1])) @ M4(None, -a)
    for pb in RIG.pose.bones:                      # parents come first in this list
        pb.matrix = Matrix(D[pb.name].tolist()) @ BONES[pb.name]
        bpy.context.view_layer.update()
    for part in ("lid_up", "lash", "lid_low"):
        for s in (".L", ".R"):
            ks = OBJ[part + s].data.shape_keys.key_blocks
            src = lid_low if part == "lid_low" else lid_up
            for k in ks[1:]:
                val = src.get(k.name + s, src.get(k.name, 0))
                k.value = val
    for k in OBJ["mouth_line"].data.shape_keys.key_blocks[1:]:
        k.value = mouth_keys.get(k.name, 0)
    show = {"line": ("mouth_line",), "open": ("mouth_open", "tongue")}[mouth]
    for n in ("mouth_line", "mouth_open", "tongue"):
        OBJ[n].hide_render = n not in show
        OBJ[n].hide_viewport = n not in show
    bpy.context.view_layer.update()


def blink(t):
    """Lid keys for a blink of 0 (open) to 1 (shut)."""
    names = ("open", "soft", "half", "low", "closed")
    i = min(3, int(t * 4))
    f = t * 4 - i
    return {k: v for k, v in ((names[i], 1 - f), (names[i + 1], f)) if k != "open" and v > 0}


def catmull(P, t):
    i = min(int(t), len(P) - 2)
    u = t - i
    p1, p2 = P[i], P[i + 1]
    p0 = P[i - 1] if i > 0 else 2 * p1 - p2
    p3 = P[i + 2] if i + 2 < len(P) else 2 * p2 - p1
    return .5 * (2 * p1 + (p2 - p0) * u + (2 * p0 - 5 * p1 + 4 * p2 - p3) * u * u + (3 * p1 - p0 - 3 * p2 + p3) * u ** 3)


I3 = np.eye(3)
STAND = (((.185, -.06, .10), rot("Z", 14)), ((-.185, -.06, .10), rot("Z", -14)))
TAIL_REST = ((.32, .42, .19), (.68, .50, .36), (.86, .50, .80), (.90, .46, 1.24), (1.10, .64, 1.66))


def mirror_arm(a):
    m = A([-1, 1, 1])
    return tuple(A(x) * m for x in a[:4]) + tuple(a[4:])


REST_ARM = ((.46, -.16, .56), (.66, .12, .66), (.36, -.24, -.90), (-.25, 1, -.15))


def pose_rest(head=(-5, 0, 3)):
    left = REST_ARM
    right = mirror_arm(((.45, -.19, .585), (.66, .12, .68), (.30, -.24, -.90), (-.25, 1, -.15)))    # never quite symmetrical
    pose(chest=rot("Y", 1.5), head=head, arms=(left, right), legs=STAND, tailpts=TAIL_REST, ears=((0, 0, 0), (0, 0, 0)), lid_low=dict(smile=.35))


def pose_listen():
    r = ((-.90, -.02, 1.14), (-.9, .1, .5), (.13, .0, 1), (.30, -1, .1), 1.2)
    pose(chest=rot("Y", -4), head=(-4, 2, -15), arms=(REST_ARM, r), legs=STAND, tailpts=TAIL_REST,
         ears=((0, -4, 0), (-4, 20, 6)), lid_up={}, lid_low=dict(smile=.3), neck=.035)


def pose_glide():
    B = M4(None, (0, 0, .52)) @ about(rot("Y", -9) @ rot("X", 28), (0, 0, .5))
    l = ((.95, -.40, 1.50), (.6, .1, 1.30), (.80, -.20, .60), (.1, -1, .05))
    r = ((-.98, -.40, 1.34), (-.6, .1, 1.2), (-.86, -.20, .46), (-.1, -1, .05))
    legs = (((.68, .16, .52), rot("Z", 50) @ rot("X", 55)), ((-.64, .16, .44), rot("Z", -50) @ rot("X", 55)))
    pose(body=B, head=(0, -25, 9), arms=(l, r), legs=legs,
         tailpts=((.05, .46, .34), (.18, .54, .06), (.40, .56, -.18), (.68, .54, -.36), (1.02, .50, -.46)), tailn=(0, -1, 0),
         ears=((-10, 14, 0), (-10, 14, 0)), lid_low=dict(smile=.5), mouth="open", neck=.07)


def pose_ask():
    l = ((.60, -.22, .60), (.55, .15, .45), (.82, -.45, .30), (-.15, -.55, .85))
    pose(head=(0, -2, -5), arms=(l, mirror_arm(l)), legs=STAND, tailpts=TAIL_REST, ears=((4, 4, 0), (4, 4, 0)),
         mouth_keys=dict(calm=1))


# ------------------------------------------------------------------ studio
CAM = None
SHADOW = .62


def finish_meshes():
    """UV layers, so that colour, relief and thickness can be baked, and at most four bones a vertex."""
    vl = bpy.context.view_layer
    for o in OBJ.values():
        o.hide_viewport = False
        for v in o.data.vertices:
            g = sorted(((x.weight, x.group) for x in v.groups), reverse=True)
            for _, i in g[4:]:
                o.vertex_groups[i].remove([v.index])
            t = sum(w for w, _ in g[:4])
            for w, i in g[:4]:
                o.vertex_groups[i].add([v.index], w / t, "REPLACE")
        bpy.ops.object.select_all(action="DESELECT")
        o.select_set(True)
        vl.objects.active = o
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.uv.smart_project(angle_limit=1.15, island_margin=.01)
        bpy.ops.object.mode_set(mode="OBJECT")


def studio():
    global CAM
    sc = bpy.context.scene
    w = bpy.data.worlds.new("day")
    sc.world = w
    w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (*lin("#E4EAF4"), 1)
    w.node_tree.nodes["Background"].inputs[1].default_value = .44
    cam = bpy.data.cameras.new("cam")
    CAM = bpy.data.objects.new("cam", cam)
    sc.collection.objects.link(CAM)
    sc.camera = CAM
    cam.lens = 85
    cam.sensor_width = 36
    piv = bpy.data.objects.new("lights", None)
    sc.collection.objects.link(piv)

    def area(name, loc, size, power, col, tgt=(0, 0, 1)):
        l = bpy.data.lights.new(name, "AREA")
        l.shape = "DISK"
        l.size = size
        l.energy = power
        l.color = lin(col)
        o = bpy.data.objects.new(name, l)
        o.location = loc
        o.rotation_euler = (Vector(tgt) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
        o.parent = piv
        sc.collection.objects.link(o)
    area("key", (-2.6, -4.0, 4.6), 3.0, 285, "#FFFAF3")
    area("fill", (4.2, -3.4, 1.8), 4.0, 70, "#E3ECFF")
    area("rim", (2.4, 3.6, 3.4), 2.0, 330, "#FFEBD6")
    bpy.ops.mesh.primitive_plane_add(size=30)
    g = bpy.context.object
    g.name = "ground"
    g.is_shadow_catcher = True
    m = plain("ground", COL["fog"], 1., spec=0)
    g.data.materials.append(m)
    sc.view_settings.view_transform = "Standard"
    sc.view_settings.look = "None"
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA"


def shoot(path, w, h, az=0., el=6., target=(.12, 0, 1.0), span=2.75, samples=32, engine="CYCLES", ground=True, floor=0., lens=85):
    """span: how many units fit in the picture's height."""
    sc = bpy.context.scene
    CAM.data.lens = lens
    f = lens / 36 * max(w, h) / h
    dist = span * f * (1.0)
    a, e = math.radians(az), math.radians(el)
    t = Vector(target)
    CAM.location = t + Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e))) * dist
    CAM.rotation_euler = (t - CAM.location).to_track_quat("-Z", "Y").to_euler()
    bpy.data.objects["lights"].rotation_euler = (0, 0, a)
    bpy.data.objects["ground"].location.z = floor
    sc.render.resolution_x, sc.render.resolution_y = w, h
    sc.render.engine = engine
    if engine == "CYCLES":
        sc.cycles.device = "CPU"                  # the GPU is shared with other work and ran out of memory
        sc.cycles.samples = samples
        sc.cycles.use_denoising = True
        sc.cycles.adaptive_threshold = .03
        sc.cycles.max_bounces = 6
    else:
        sc.eevee.taa_render_samples = samples
    g = bpy.data.objects["ground"]
    g.is_shadow_catcher = False
    g.visible_camera = False                     # Tip alone, but still lit by the ground
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    tip = load(path)
    if not ground or engine != "CYCLES":
        return tip
    g.is_shadow_catcher = True                   # then the soft contact shadow, as its own layer
    g.visible_camera = True
    for o in OBJ.values():
        o.visible_camera = False
    sc.cycles.samples = max(16, samples // 2)
    sc.render.filepath = path.replace(".png", "_s.png")
    bpy.ops.render.render(write_still=True)
    for o in OBJ.values():
        o.visible_camera = True
    sh = load(sc.render.filepath)[..., 3] * SHADOW
    x, y = np.arange(w) / w, np.arange(h) / h                     # let it fade before the picture's edge
    sh = sh * (sstep(0, .22, x) * sstep(1, .78, x))[None, :] * sstep(1, .93, y)[:, None]
    a = tip[..., 3]
    al = a + sh * (1 - a)
    out = np.empty_like(tip)
    out[..., 3] = al
    out[..., :3] = (tip[..., :3] * a[..., None] + rgb("#3A4768") * (sh * (1 - a))[..., None]) / np.maximum(al, 1e-5)[..., None]
    return out


def load(path):
    c = oiio.ImageSpec()
    c.attribute("oiio:UnassociatedAlpha", 1)     # keep straight alpha as Blender wrote it
    i = oiio.ImageInput.open(path, c)
    a = i.read_image(oiio.FLOAT)
    i.close()
    return a if a.shape[2] == 4 else np.dstack([a, np.ones(a.shape[:2])])


def save(path, a):
    a = np.clip(a[..., :3], 0, 1)
    s = oiio.ImageSpec(a.shape[1], a.shape[0], 3, oiio.UINT8)
    b = oiio.ImageBuf(s)
    b.set_pixels(oiio.ROI(), a.astype(np.float32))
    b.write(path)


def over(bg, im, x=0, y=0, shadow="#27324E"):
    """Straight-alpha over, with catcher shadows tinted dusk instead of black."""
    h, w = im.shape[:2]
    a = im[..., 3:4]
    dst = bg[y:y + h, x:x + w]
    dst[:] = im[..., :3] * a + dst * (1 - a)
    return bg


def resize(im, w, h):
    pm = im.copy()
    pm[..., :3] *= pm[..., 3:4]
    s = oiio.ImageBuf(oiio.ImageSpec(im.shape[1], im.shape[0], 4, oiio.FLOAT))
    s.set_pixels(oiio.ROI(), pm.astype(np.float32))
    d = oiio.ImageBufAlgo.resize(s, "lanczos3", 6.0, oiio.ROI(0, w, 0, h, 0, 1, 0, 4)).get_pixels(oiio.FLOAT)
    d[..., :3] /= np.maximum(d[..., 3:4], 1e-4)
    return np.clip(d, 0, 1)


def bg(w, h, c="fog"):
    return np.ones((h, w, 3)) * rgb(COL[c] if c in COL else c)


def tri_count():
    t = 0
    for o in OBJ.values():
        n = sum(len(p.vertices) - 2 for p in o.data.polygons)
        t += n
    return t


def silhouette(im, c="fog"):
    s = im.copy()
    s[..., :3] = 0
    return s


# ------------------------------------------------------------------ pictures
def pic_hero(px=1600, s=128, eng="CYCLES"):
    pose_rest(head=(14, 0, 5))
    return over(bg(px, px), shoot(TMP + "/h.png", px, px, az=26, el=7, target=(.20, 0, 1.05), span=2.62, samples=s, engine=eng))


def pic_poses(px=800, s=128, eng="CYCLES"):
    out = bg(px * 3, px)
    for i, (p, t) in enumerate(((pose_listen, (.14, 0, 1.03)), (pose_glide, (0, 0, 1.12)), (pose_ask, (.10, 0, 1.03)))):
        p()
        over(out, shoot(f"{TMP}/p{i}.png", px, px, az=0 if i == 1 else -8, el=5, target=t, span=3.45 if i == 1 else 2.75, samples=s, engine=eng, ground=i != 1, floor=-1.2 if i == 1 else 0, lens=50 if i == 1 else 85), i * px)
    return out


def pic_turn(px=800, s=128, eng="CYCLES"):
    out = bg(px * 3, px)
    pose_rest(head=(0, 0, 0))
    for i, (az, t) in enumerate(((0, (.12, 0, 1.03)), (-90, (0, .05, 1.03)), (180, (.12, 0, 1.03)))):
        over(out, shoot(f"{TMP}/t{i}.png", px, px, az=az, el=5, target=t, span=2.75, samples=s, engine=eng), i * px)
    return out


def hollow(w, h, cx, half, depth, r=120, flare=26):
    """Coverage of the notch-shaped hollow that hangs from the top edge."""
    k = 4
    y, x = np.mgrid[0:h * k, 0:w * k]
    x, y = np.abs((x + .5) / k - cx), (y + .5) / k
    dx, dy = x - (half - r), y - (depth - r)
    d = np.minimum(np.maximum(dx, dy), 0) + np.hypot(np.maximum(dx, 0), np.maximum(dy, 0)) - r
    ins = (d < 0) & (y < depth)
    fl = (x >= half) & (x < half + flare) & (y < flare) & (np.hypot(x - half - flare, y - flare) > flare)
    return (ins | fl).reshape(h, k, w, k).mean((1, 3))


def blur(a, r):
    for _ in range(3):
        for ax in (0, 1):
            c = np.cumsum(np.pad(a, [(r + 1, r) if i == ax else (0, 0) for i in (0, 1)], mode="edge"), axis=ax)
            n = a.shape[ax]
            a = (np.take(c, range(2 * r + 1, n + 2 * r + 1), ax) - np.take(c, range(0, n), ax)) / (2 * r + 1)
    return a


FRONT = ("head", "mask", "cheek", "eye", "glint", "lid", "lash", "nose", "mouth", "tongue", "ear", "tuft", "mitt", "palm", "cuff")
LIP = .62


def pose_lean():
    B = M4(None, (.0, -.10, -.20)) @ about(rot("Y", -5) @ rot("X", 15), (0, 0, .3))
    l = ((.62, -.40, LIP + .13), (.75, .1, .55), (.10, -.12, -1), (0, 1, -.1))
    r = ((-.76, -.40, LIP + .13), (-.8, .1, .55), (-.10, -.12, -1), (0, 1, -.1))
    pose(body=B, head=(8, -9, -9), arms=(l, r), legs=STAND, ears=((0, 0, 0), (0, 3, 0)), lid_low=dict(smile=.35),
         tailpts=((.35, .50, .15), (.74, .60, .42), (.98, .58, .85), (1.08, .5, 1.25), (1.30, .55, 1.55)))


def pic_notch(s=128, eng="CYCLES"):
    W, H, cx, ppu, lip = 1200, 500, 366, 222, 372
    out = bg(W, H)
    hol = hollow(W, H, cx, 316, lip)[..., None]
    out = out * (1 - hol)
    pose_lean()
    kw = dict(az=0, el=0, target=((W / 2 - cx) / ppu, 0, LIP + (lip - H / 2) / ppu), span=H / ppu, floor=-.6, samples=s, engine=eng, ground=False)
    layers = []
    for front in (False, True):
        for n, o in OBJ.items():
            o.visible_camera = n.split(".")[0].split("_")[0] in FRONT if front else n.split(".")[0].split("_")[0] not in FRONT
        layers.append(shoot(f"{TMP}/n{int(front)}.png", W, H, **kw))
    for o in OBJ.values():
        o.visible_camera = True
    back, fr = layers
    back[..., 3] *= hol[..., 0]
    over(out, back)
    sh = np.roll(blur(fr[..., 3], 7), 9, 0) * .30 * (1 - hol[..., 0])      # one short shadow on the desktop
    out = out * (1 - sh[..., None]) + rgb("#27324E") * sh[..., None]
    over(out, fr)
    # true small sizes, front view, on both grounds
    out[:, 960:] = rgb("#27324E")
    pose_rest(head=(0, 0, 0))
    f = shoot(TMP + "/n2.png", 720, 720, az=0, el=4, target=(.17, 0, 1.03), span=2.42, samples=s, engine=eng, ground=False)
    for x0 in (734, 974):
        over(out, resize(f, 120, 120), x0, 190)
        over(out, resize(f, 64, 64), x0 + 136, 246)
    return out


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    build_tip()
    finish_meshes()
    studio()
    print("TRIS", tri_count(), {n: sum(len(p.vertices) - 2 for p in o.data.polygons) for n, o in OBJ.items()})
    print("built in", round(time.time() - T0, 1))
    if ARGS and ARGS[0] == "test":
        for what in ARGS[1].split(","):
            eng = "BLENDER_EEVEE" if "e" in ARGS[2:] else "CYCLES"
            if what == "crop":                     # a close look at the face and the surface
                pose_rest(head=(14, 0, 4))
                im = over(bg(600, 600), shoot(TMP + "/c.png", 600, 600, az=26, el=7, target=(.05, 0, 1.35), span=1.3, samples=32))
                save(f"{TMP}/test_crop.png", im)
                continue
            if what == "big":
                save(f"{TMP}/test_big.png", pic_hero(1000, 32))
                continue
            if what == "crop2":
                pose_rest(head=(14, 0, 4))
                im = over(bg(600, 600), shoot(TMP + "/c.png", 600, 600, az=26, el=7, target=(.45, 0, .62), span=1.4, samples=32))
                save(f"{TMP}/test_crop2.png", im)
                continue
            if what == "lids":
                im = bg(1500, 300)
                for i, (u, l, m) in enumerate((({}, {}, {}), (dict(half=1), {}, {}), (dict(closed=1), dict(closed=1), {}),
                                              (dict(happy=1), dict(happy=1), dict(grin=1)), (blink(.33), dict(smile=1), dict(calm=1)))):
                    pose(head=(0, 0, 0), arms=(REST_ARM, mirror_arm(REST_ARM)), legs=STAND, tailpts=TAIL_REST, lid_up=u, lid_low=l, mouth_keys=m)
                    over(im, shoot(TMP + "/c.png", 300, 300, az=0, el=3, target=(0, 0, 1.37), span=1.4, samples=16), i * 300)
                save(f"{TMP}/test_lids.png", im)
                continue
            if what == "sil":                      # solid black, and true small sizes
                im = bg(1500, 560)
                pose_rest(head=(0, 0, 0))
                for i, (f, az, t, sp) in enumerate(((pose_rest, 26, (.10, 0, 1.03), 2.75), (lambda: pose_rest((0, 0, 0)), 0, (.12, 0, 1.03), 2.75),
                                               (pose_listen, -8, (.14, 0, 1.03), 2.75), (pose_glide, 0, (0, 0, 1.12), 3.15), (pose_ask, -8, (.1, 0, 1.03), 2.75))):
                    f()
                    k = shoot(TMP + "/c.png", 400, 400, az=az, el=5, target=t, span=sp, samples=16, ground=False)
                    over(im, resize(silhouette(k), 300, 300), i * 300, 0)
                    over(im, resize(k, 150, 150), i * 300, 310)
                    over(im, resize(k, 80, 80), i * 300 + 160, 310)
                    im[400:460, i * 300 + 160:i * 300 + 290] = rgb("#27324E")
                    over(im, resize(k, 60, 60), i * 300 + 160, 400)
                    over(im, resize(k, 40, 40), i * 300 + 240, 410)
                save(f"{TMP}/test_sil.png", im)
                continue
            im = pic_notch(24, eng) if what == "notch" else dict(hero=pic_hero, poses=pic_poses, turn=pic_turn)[what](600 if what == "hero" else 500, 24, eng)
            save(f"{TMP}/test_{what}.png", im)
            print("saved", what, round(time.time() - T0, 1))
    else:
        n = 64                                   # denoised
        save(OUT + "/hero.png", pic_hero(1600, n))
        save(OUT + "/poses.png", pic_poses(800, n))
        save(OUT + "/turn.png", pic_turn(800, n))
        save(OUT + "/notch.png", pic_notch(n))
        pose_rest(head=(0, 0, 0))
        bpy.context.scene.render.filepath = "//tip.png"
        bpy.context.preferences.filepaths.save_version = 0
        bpy.ops.wm.save_as_mainfile(filepath=OUT + "/tip.blend", compress=True)
        print("done in", round(time.time() - T0, 1))
