"""Tip, take "plush": a beautifully made soft toy.

Rebuilds everything from nothing:
    blender --background --factory-startup --python build.py
Writes tip.blend, hero.png, poses.png, turn.png and notch.png next to this file.

Environment, for test renders only:
    TIP_SHOT=hero|front|side|back|listening|gliding|asking|notch|face|mitts   one small render
    TIP_OUT=/path/x.png  TIP_RES=600  TIP_SPP=24  TIP_BLACK=1 (silhouette)  TIP_BORDER=x0,y0,x1,y1

Conventions: Z up, Tip faces -Y, his left is +X (the viewer's right). One unit is about a
hand's breadth. Everything is modelled in a spread "gliding" bind pose and posed by an armature.
"""
import bpy, os, math, sys, time, tempfile, warnings
import numpy as np
from mathutils import Vector, Matrix
warnings.filterwarnings('ignore', category=DeprecationWarning)

HERE = os.path.dirname(os.path.abspath(__file__))
ENV = os.environ.get
SHOT = ENV('TIP_SHOT')
rng = np.random.default_rng(7)
T0 = time.time()

FUR, FUR_D, FUR_L = '#5B6A92', '#4A5880', '#7A86B4'
CREAM, MITT, CHEEK, INK, FOG = '#FFF1DC', '#FF8A5C', '#FFB59E', '#1C2233', '#DCE5EF'
LAYERS = 12


def rgb(h):
    h = h.lstrip('#')
    return np.array([int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)])


def lin(h):
    c = rgb(h) if isinstance(h, str) else np.asarray(h)
    return tuple(np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)) + (1.,)


def sstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def nrm(v):
    v = np.asarray(v, float)
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


def smin(a, b, k):
    h = np.clip(.5 + .5 * (b - a) / k, 0, 1)
    return b * (1 - h) + a * h - k * h * (1 - h)


# ------------------------------------------------------------------ mesh generators

def quad_sphere(n):
    """Welded cube sphere, all quads, no poles. Returns unit directions and faces."""
    t = np.tan(np.linspace(-1, 1, n + 1) * math.pi / 4)
    ids, V, F = {}, [], []

    def vid(p):
        k = tuple(np.round(p, 5))
        if k not in ids:
            ids[k] = len(V)
            V.append(p)
        return ids[k]
    for ax in range(3):
        for s in (-1, 1):
            u, v = (ax + 1) % 3, (ax + 2) % 3
            g = np.zeros((n + 1, n + 1), int)
            for i in range(n + 1):
                for j in range(n + 1):
                    p = np.zeros(3)
                    p[ax], p[u], p[v] = s, t[i], t[j]
                    g[i, j] = vid(p)
            for i in range(n):
                for j in range(n):
                    q = [g[i, j], g[i + 1, j], g[i + 1, j + 1], g[i, j + 1]]
                    F.append(q if s > 0 else q[::-1])
    return nrm(np.array(V)), [list(map(int, f)) for f in F]


def azim(d):
    """Azimuthal coordinates around the front (-Y): radians from the nose, right and up."""
    d = nrm(d)
    th = np.arccos(np.clip(-d[:, 1], -1, 1))
    ph = np.arctan2(d[:, 2], d[:, 0])
    return np.stack([th * np.cos(ph), th * np.sin(ph)], 1)


def unazim(ab):
    ab = np.atleast_2d(np.asarray(ab, float))
    th = np.hypot(ab[:, 0], ab[:, 1])
    k = np.where(th > 1e-6, np.sin(th) / np.maximum(th, 1e-6), 1)
    return np.stack([ab[:, 0] * k, -np.cos(th), ab[:, 1] * k], 1)


def azim_uv(dirs, F):
    """Per-corner UVs of the azimuthal chart; the corner at the back pole follows its face."""
    ab = azim(dirs) / math.pi
    out = []
    for f in F:
        c = ab[f].copy()
        r = np.hypot(c[:, 0], c[:, 1])
        bad = r > .999
        if bad.any():
            m = c[~bad].mean(0)
            c[bad] = m / np.hypot(*m)
        out.append(c * .5 + .5)
    return np.concatenate(out)


def spow(x, e):
    return np.sign(x) * np.abs(x) ** e


def loft(C, A, B, n=24, exp=2., cap0=True, cap1=True, vv=None):
    """Rings around centres C with half axes A and B. Corner UV = (around, along)."""
    C, A, B = (np.asarray(x, float) for x in (C, A, B))
    m = len(C)
    ph = np.arange(n) * 2 * math.pi / n
    c, s = spow(np.cos(ph), 2 / exp), spow(np.sin(ph), 2 / exp)
    V = (C[:, None] + A[:, None] * c[None, :, None] + B[:, None] * s[None, :, None]).reshape(-1, 3)
    vv = np.linspace(0, 1, m) if vv is None else np.asarray(vv)
    F, UV = [], []
    for i in range(m - 1):
        for j in range(n):
            k = (j + 1) % n
            F.append([i * n + j, i * n + k, (i + 1) * n + k, (i + 1) * n + j])
            UV += [(j / n, vv[i]), ((j + 1) / n, vv[i]), ((j + 1) / n, vv[i + 1]), (j / n, vv[i + 1])]
    V = list(V)
    if cap0:
        V.append(C[0])
        for j in range(n):
            F.append([len(V) - 1, (j + 1) % n, j])
            UV += [((j + .5) / n, vv[0]), ((j + 1) / n, vv[0]), (j / n, vv[0])]
    if cap1:
        V.append(C[-1])
        o = (m - 1) * n
        for j in range(n):
            F.append([len(V) - 1, o + j, o + (j + 1) % n])
            UV += [((j + .5) / n, vv[-1]), (j / n, vv[-1]), ((j + 1) / n, vv[-1])]
    return np.array(V), F, np.array(UV)


def tube(P, r, n=6, up=(0, -1, .01)):
    """Thread: a round tube along points P (radius may vary)."""
    P = np.asarray(P, float)
    r = np.broadcast_to(np.asarray(r, float), (len(P),))
    T = nrm(np.gradient(P, axis=0))
    A = nrm(np.cross(T, np.asarray(up, float)))
    B = np.cross(T, A)
    return loft(P, A * r[:, None], B * r[:, None], n)


def outward(V, F, UV=None):
    """Make face winding point outward (positive volume)."""
    vol = 0
    for f in F:
        for k in range(1, len(f) - 1):
            vol += np.dot(V[f[0]], np.cross(V[f[k]], V[f[k + 1]]))
    if vol < 0:
        if UV is not None:
            out, o = [], 0
            for f in F:
                out.append(UV[o:o + len(f)][::-1])
                o += len(f)
            UV = np.concatenate(out)
        F = [f[::-1] for f in F]
    return F, UV


def normals(V, F):
    N = np.zeros_like(V)
    for k in (3, 4):
        f = np.array([x for x in F if len(x) == k], int)
        if not len(f):
            continue
        a = np.cross(V[f[:, 1]] - V[f[:, 0]], V[f[:, 2]] - V[f[:, 0]])
        if k == 4:
            a = a + np.cross(V[f[:, 2]] - V[f[:, 0]], V[f[:, 3]] - V[f[:, 0]])
        for j in range(k):
            np.add.at(N, f[:, j], a)
    return nrm(N)


def crom(P, n):
    """Catmull-Rom through P, n samples."""
    P = np.asarray(P, float)
    Q = np.vstack([2 * P[0] - P[1], P, 2 * P[-1] - P[-2]])
    out = []
    for t in np.linspace(0, len(P) - 1 - 1e-9, n):
        i, u = int(t), t - int(t)
        a, b, c, d = Q[i:i + 4]
        out.append(.5 * (2 * b + (c - a) * u + (2 * a - 5 * b + 4 * c - d) * u * u + (3 * b - a - 3 * c + d) * u ** 3))
    return np.array(out)


# ------------------------------------------------------------------ images (all bakeable, plain numpy)

def image(name, px, color=True):
    h, w = px.shape[:2]
    if px.shape[2] == 3:
        px = np.dstack([px, np.ones((h, w))])
    im = bpy.data.images.new(name, w, h, alpha=True)
    im.colorspace_settings.name = 'sRGB' if color else 'Non-Color'
    im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set(np.clip(px, 0, 1).astype(np.float32).ravel())
    im.update()
    im.pack()
    return im


def vnoise(w, h, cells, seed=0):
    """Smooth value noise in 0..1."""
    r = np.random.default_rng(seed).random((cells + 1, cells + 1))
    y, x = np.mgrid[0:h, 0:w]
    x, y = x / w * cells, y / h * cells
    i, j = np.minimum(x.astype(int), cells - 1), np.minimum(y.astype(int), cells - 1)
    u, v = sstep(0, 1, x - i), sstep(0, 1, y - j)
    return (r[j, i] * (1 - u) + r[j, i + 1] * u) * (1 - v) + (r[j + 1, i] * (1 - u) + r[j + 1, i + 1] * u) * v


def mix(a, b, m):
    return a * (1 - m[..., None]) + b * m[..., None]


def grid(n):
    y, x = np.mgrid[0:n, 0:n]
    return ((x + .5) / n * 2 - 1) * math.pi, ((y + .5) / n * 2 - 1) * math.pi


EYE_AB = np.array([.485, -.075])


def head_image(n=1024):
    """Colour in RGB, fur length in alpha, on the azimuthal chart of the head."""
    a, b = grid(n)
    x = np.abs(a)
    lobe = np.hypot(x - .485, (b - .06) * .97) - .515
    low = (np.hypot(x / .90, (b + .42) / .60) - 1) * .66
    d = smin(lobe, low, .10)                       # < 0 inside the face mask
    m = sstep(.010, -.010, d)
    px = mix(np.ones((n, n, 1)) * rgb(FUR), rgb(CREAM), m)
    ch = np.exp(-(((x - .79) / .17) ** 2 + ((b + .43) / .125) ** 2) ** 1.5)
    px = mix(px, rgb(CHEEK), ch * m * .95)
    # soft warm shade around the eye, as if the bead were pulled in with thread
    px *= (1 - .10 * np.exp(-((np.hypot(x - EYE_AB[0], (b - EYE_AB[1]) * .87) - .245) / .035) ** 2) * m)[..., None]
    L = np.ones((n, n)) * 1.0
    L = L * (1 - m) + .62 * m
    muz = np.exp(-((a / .27) ** 2 + ((b + .40) / .16) ** 2) ** 2)
    L = L * (1 - .62 * muz)
    L *= .02 + .98 * sstep(.245, .37, np.hypot(x - EYE_AB[0], (b - EYE_AB[1]) * .87))
    seam = np.exp(-(d / .020) ** 2)
    back = np.exp(-(a / .016) ** 2) * sstep(.30, .40, np.abs(b + .05)) * (1 - m) * (np.abs(d) > .02)
    seam = np.maximum(seam, back * np.where(b > 0, .45 + .4 * sstep(1.2, 1.8, b), .85))
    st = .5 + .5 * np.cos((np.arctan2(b + .2, a) * 58) % (2 * math.pi))
    px *= (1 - seam * (.16 + .22 * sstep(.55, .8, st)))[..., None]
    L *= 1 - .80 * seam
    L *= .90 + .2 * vnoise(n, n, 26, 3)
    px *= (.975 + .05 * vnoise(n, n, 40, 5))[..., None]
    return image('head_color_len', np.dstack([px, L]))


def body_image(n=512):
    a, b = grid(n)
    x = np.abs(a)
    d = (((x / .66) ** 2.2 + (np.abs(b + .06) / .98) ** 2.2) ** (1 / 2.2) - 1) * .7
    m = sstep(.014, -.014, d)
    px = mix(np.ones((n, n, 1)) * rgb(FUR), rgb(CREAM), m)
    L = 1 - .25 * m
    seam = np.maximum(np.exp(-(d / .026) ** 2), np.exp(-(a / .02) ** 2) * (np.abs(b) > 1.3))
    st = .5 + .5 * np.cos(np.arctan2(b, a) * 60)
    px *= (1 - seam * (.16 + .2 * sstep(.55, .8, st)))[..., None]
    L *= (1 - .8 * seam) * (.9 + .2 * vnoise(n, n, 20, 11))
    return image('body_color_len', np.dstack([px, L]))


def ear_image(n=256):
    a, b = grid(n)
    r = np.hypot(np.sin(np.minimum(np.hypot(a, b), math.pi / 2)), 0)
    front = np.hypot(a, b) < math.pi / 2
    d = np.where(front, r - .74, 1)
    m = sstep(.03, -.03, d)
    px = mix(np.ones((n, n, 1)) * rgb(FUR), rgb('#FFC2AE'), m)
    seam = np.exp(-(d / .05) ** 2)
    px *= (1 - .18 * seam - .06 * m * sstep(.2, .0, r))[..., None]
    return image('ear_color_len', np.dstack([px, (1 - .5 * m) * (1 - .7 * seam)]))


def tail_image(n=512):
    y, x = np.mgrid[0:n, 0:n]
    u, t = (x + .5) / n, (y + .5) / n
    c = np.abs(np.cos(u * 2 * math.pi))            # 0 at the middle of a face, 1 at the rim
    # measured in real widths, so that the patch keeps an even border all the way round
    wide = c * np.interp(t, [0, .3, .5, .68, .82, .92, 1], [.15, .39, .55, .62, .60, .46, .1])
    d = (np.hypot(wide / (.34 + .06 * (t - .6)), (t - .605) / .235) - 1) * .3
    m = sstep(.012, -.012, d)
    px = mix(np.ones((n, n, 1)) * rgb(FUR_L), rgb(FUR), m)
    seam = np.exp(-(d / .016) ** 2)
    px *= (1 - .2 * seam)[..., None]
    rim = np.exp(-((1 - c) / .012) ** 2) * .5
    L = (1 - .18 * m) * (1 - .72 * seam) * (1 - rim) * (.86 + .28 * vnoise(n, n, 18, 21))
    return image('tail_color_len', np.dstack([px, L]))


def eye_image(n=256):
    y, x = np.mgrid[0:n, 0:n]
    x, z = (x + .5) / n * 2 - 1, (y + .5) / n * 2 - 1
    glow = np.exp(-(((x + .08) / .62) ** 2 + ((z + .52) / .34) ** 2) ** 1.3) * sstep(.98, .80, np.hypot(x, z))
    pupil = sstep(.42, .60, np.hypot(x, z - .06))
    px = mix(np.ones((n, n, 1)) * rgb('#141826'), rgb(INK), pupil)
    px = mix(px, rgb('#46568C'), glow * pupil * .85)
    return image('eye_color', px)


def knit_images(cell=128, reps=4):
    """Stockinette: every stitch is a V of two plump, twisted strands. Tiles in both axes."""
    n = cell * reps
    y, x = np.mgrid[0:n, 0:n]
    X, Y = (x + .5) / cell, (y + .5) / cell
    ix = np.floor(X).astype(int)
    fx = X - ix
    side = np.where(fx < .5, -1, 1)
    H, tw, who = np.zeros((n, n)), np.zeros((n, n)), np.zeros((n, n))
    jit = np.random.default_rng(4).random((reps, reps, 3)) - .5
    iy = np.floor(Y).astype(int)
    for k in range(-2, 3):
        r = iy + k
        J = jit[r % reps, ix % reps]
        cy = r + .5 + J[..., 0] * .08
        cx = .5 + side * (.245 + J[..., 1] * .02)
        dx, dy = fx - cx, Y - cy
        ang = side * .50                            # lean of each leg of the V
        q = dy * math.cos(.50) + dx * np.sin(ang)
        p = dx * math.cos(.50) - dy * np.sin(ang)
        q = q - .0
        h = np.sqrt(np.clip(1 - (p / .285) ** 2 - (q / .86) ** 2, 0, 1)) * (1 - .10 * sstep(-.2, .9, -q))
        h = h + .20 * q * (h > 0)         # each row tucks under the one above
        t = np.sin((q * 3.4 + p * 5.0 * side) * 2 * math.pi)
        up = h > H
        H, tw, who = np.where(up, h, H), np.where(up, t, tw), np.where(up, J[..., 2], who)
    H = np.clip(H / 1.08, 0, 1)
    H *= 1 - .55 * np.exp(-(np.minimum(fx, 1 - fx) / .055) ** 2)      # columns part from each other,
    H *= 1 - .22 * np.exp(-((fx - .5) / .035) ** 2)                    # the two legs of a V only touch
    height = np.clip(H + .060 * tw * sstep(.2, .7, H), 0, 1)
    shade = sstep(.0, .75, H)
    col = np.dstack([height] * 3)
    data = np.dstack([height, shade, .5 + who, np.ones_like(H)])
    return image('knit_height_shade', data, False)


# ------------------------------------------------------------------ materials

class N:
    """Tiny helper that keeps node code readable."""
    def __init__(self, name):
        self.m = bpy.data.materials.new(name)
        self.m.use_nodes = True
        self.t = self.m.node_tree
        self.p = self.t.nodes['Principled BSDF']

    def new(self, kind, _out=0, **kw):
        n = self.t.nodes.new(kind)
        for k, v in kw.items():
            setattr(n, k, v)
        return n

    def put(self, sock, v):
        if isinstance(v, bpy.types.NodeSocket):
            self.t.links.new(v, sock)
        elif v is not None:
            sock.default_value = v

    def math(self, op, a, b=0., c=None, clamp=False):
        n = self.new('ShaderNodeMath', operation=op, use_clamp=clamp)
        for s, v in zip(n.inputs, (a, b, c)):
            self.put(s, v)
        return n.outputs[0]

    def mix(self, f, a, b, mode='MIX'):
        n = self.new('ShaderNodeMix', data_type='RGBA', blend_type=mode)
        s = {i.identifier: i for i in n.inputs}
        self.put(s['Factor_Float'], f)
        self.put(s['A_Color'], a)
        self.put(s['B_Color'], b)
        return [o for o in n.outputs if o.identifier == 'Result_Color'][0]

    def attr(self, name, out='Fac'):
        return self.new('ShaderNodeAttribute', attribute_name=name).outputs[out]

    def tex(self, im, vec=None):
        n = self.new('ShaderNodeTexImage', image=im)
        if vec is not None:
            self.put(n.inputs[0], vec)
        return n.outputs

    def ramp(self, f, a, b, c=0., d=1.):
        n = self.new('ShaderNodeMapRange', interpolation_type='SMOOTHSTEP')
        for s, v in zip(n.inputs, (f, a, b, c, d)):
            self.put(s, v)
        return n.outputs[0]

    def set(self, **kw):
        for k, v in kw.items():
            self.put(self.p.inputs[k.replace('_', ' ')], v)
        return self


def fur_material(name, color, length=1., scale=92., radius=.74, root=.55, tip=1.10, tint=None, sheen=.30, sheer=(1., .42)):
    """One plush material for the opaque skin (h = 0) and the shells (h = 0..1).
    A strand is a Voronoi cell of the *bind* position, so it is constant along the normal and
    can be replaced by a small tiling noise texture in real time."""
    n = N(name)
    if isinstance(color, bpy.types.Image):
        o = n.tex(color)
        col, ln = o['Color'], o['Alpha']
    else:
        col, ln = lin(color), length
    h, rest = n.attr('h'), n.attr('rest', 'Vector')
    vo = n.new('ShaderNodeTexVoronoi', voronoi_dimensions='3D', feature='F1')
    n.put(vo.inputs['Vector'], rest)
    vo.inputs['Scale'].default_value = scale
    rnd = n.new('ShaderNodeSeparateColor')
    n.put(rnd.inputs[0], vo.outputs['Color'])
    no = n.new('ShaderNodeTexNoise')
    n.put(no.inputs['Vector'], rest)
    no.inputs['Scale'].default_value = 7.
    no.inputs['Detail'].default_value = 1.
    uneven = n.math('MULTIPLY_ADD', no.outputs[0], .55, .72)
    strand = n.math('MULTIPLY', n.math('MULTIPLY_ADD', rnd.outputs[0], .45, .55), uneven)
    ln = n.math('MULTIPLY', ln, strand)
    k = n.math('DIVIDE', h, n.math('MAXIMUM', ln, .001))
    r = n.math('MULTIPLY', n.math('SQRT', n.math('MAXIMUM', n.math('SUBTRACT', 1., k), 0.)), radius)
    skin = n.math('LESS_THAN', h, .001)
    # strands thin out and turn sheer towards the tip: a soft halo instead of bristles
    soft = n.math('MULTIPLY', n.math('LESS_THAN', vo.outputs['Distance'], r), n.ramp(h, .25, 1., *sheer))
    a = n.math('MAXIMUM', soft, skin)
    # depth shading inside the pile: this is what makes it read as fabric and not as noise
    lum = n.new('ShaderNodeRGBToBW')
    n.put(lum.inputs[0], col)
    root = n.ramp(lum.outputs[0], .25, .85, root, max(root, .80))
    sh = n.ramp(n.math('DIVIDE', h, .80), 0., 1., root, tip)
    sh = n.math('MULTIPLY', sh, n.math('MULTIPLY_ADD', rnd.outputs[1], .12, .94))
    c = n.mix(1., col, n.new('ShaderNodeCombineColor').outputs[0], 'MULTIPLY')
    cc = c.node.inputs['B_Color' if 'B_Color' in c.node.inputs else 7].links[0].from_node
    for s in cc.inputs[:3]:
        n.put(s, sh)
    n.set(Base_Color=c, Alpha=a, Roughness=.92, Sheen_Weight=sheen, Sheen_Roughness=.45)
    n.p.inputs['Specular IOR Level'].default_value = .15
    n.p.inputs['Sheen Tint'].default_value = lin(tint) if tint else (1, 1, 1, 1)
    return n.m


def plain(name, color, rough=.8, sheen=.0, **kw):
    n = N(name)
    n.set(Base_Color=lin(color) if isinstance(color, str) else color, Roughness=rough, Sheen_Weight=sheen)
    for k, v in kw.items():
        n.p.inputs[k.replace('_', ' ')].default_value = v
    return n


def felt_material(name, color, scale=60.):
    n = plain(name, color, .95, .25)
    no = n.new('ShaderNodeTexNoise')
    n.put(no.inputs['Vector'], n.attr('rest', 'Vector'))
    no.inputs['Scale'].default_value = scale
    no.inputs['Detail'].default_value = 4.
    b = n.new('ShaderNodeBump')
    b.inputs['Strength'].default_value = .25
    b.inputs['Distance'].default_value = .02
    n.put(b.inputs['Height'], no.outputs[0])
    n.put(n.p.inputs['Normal'], b.outputs[0])
    n.p.inputs['Specular IOR Level'].default_value = .15
    return n.m


def knit_material(name, knit, color, deep):
    n = N(name)
    o = n.tex(knit)
    s = n.new('ShaderNodeSeparateColor')
    n.put(s.inputs[0], o['Color'])
    c = n.mix(s.outputs[1], lin(deep), lin(color))
    c = n.mix(n.math('MULTIPLY', n.math('SUBTRACT', s.outputs[2], .5), .16), c, (1, 1, 1, 1))
    b = n.new('ShaderNodeBump')
    b.inputs['Strength'].default_value = .9
    b.inputs['Distance'].default_value = .060
    n.put(b.inputs['Height'], s.outputs[0])
    n.set(Base_Color=c, Roughness=.9, Sheen_Weight=.25, Sheen_Roughness=.5)
    n.p.inputs['Specular IOR Level'].default_value = .15
    n.p.inputs['Sheen Tint'].default_value = lin('#FFC9A8')
    n.put(n.p.inputs['Normal'], b.outputs[0])
    return n.m


# ------------------------------------------------------------------ objects

RIG = None
STATS = {}
PARTS = {}


def mesh_object(name, V, F, UV, mat, weights, rest=None, h=None, coll=None, keys=None, count=True):
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(v) for v in V], [], F)
    me.polygons.foreach_set('use_smooth', np.ones(len(F), bool))
    if UV is not None:
        me.uv_layers.new(name='UVMap').data.foreach_set('uv', np.asarray(UV, np.float32).ravel())
    a = me.attributes.new('rest', 'FLOAT_VECTOR', 'POINT')
    a.data.foreach_set('vector', np.asarray(V if rest is None else rest, np.float32).ravel())
    a = me.attributes.new('h', 'FLOAT', 'POINT')
    a.data.foreach_set('value', np.asarray(np.zeros(len(V)) if h is None else h, np.float32))
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me)
    (coll or bpy.data.collections['Tip']).objects.link(ob)
    if isinstance(weights, str):
        weights = {weights: np.ones(len(V))}
    for b, w in weights.items():
        g = ob.vertex_groups.new(name=b)
        w = np.asarray(w, float)
        q = np.round(w, 3)
        for val in np.unique(q):
            if val > 0:
                g.add(np.nonzero(q == val)[0].tolist(), float(val), 'REPLACE')
    if keys:
        ob.shape_key_add(name='Basis')
        for k, KV in keys.items():
            sk = ob.shape_key_add(name=k)
            sk.data.foreach_set('co', np.asarray(KV, np.float32).ravel())
            sk.value = 0
    ob.parent = RIG
    ob.modifiers.new('Armature', 'ARMATURE').object = RIG
    if count:
        STATS[name] = sum(len(f) - 2 for f in F)
    PARTS[name] = ob
    return ob


def fur_object(name, V, F, UV, mat, weights, length, comb=None, lean=.55, layers=LAYERS):
    """The clean base mesh plus a second object that holds only its shells."""
    F, UV = outward(V, F, UV)
    base = mesh_object(name, V, F, UV, mat, weights)
    Nn = normals(V, F)
    comb = np.zeros_like(V) if comb is None else np.broadcast_to(np.asarray(comb, float), V.shape)
    comb = comb - Nn * (comb * Nn).sum(1, keepdims=True)
    if isinstance(weights, str):
        weights = {weights: np.ones(len(V))}
    SV, SF, SH = [], [], []
    for i in range(1, layers + 1):
        h = i / layers
        SV.append(V + (Nn * h + comb * lean * h ** 1.7) * length)
        SF += [[x + (i - 1) * len(V) for x in f] for f in F]
        SH.append(np.full(len(V), h))
    mesh_object(name + '_fur', np.concatenate(SV), SF, np.tile(UV, (layers, 1)), mat,
                {b: np.tile(w, layers) for b, w in weights.items()}, np.tile(V, (layers, 1)),
                np.concatenate(SH), bpy.data.collections['Fur shells'], count=False).visible_shadow = False   # as in real time
    return base


# ------------------------------------------------------------------ the forms

HC = np.array([0, 0, 2.40])


def head_shape(d):
    """Unit direction to a point on the head: a plump, slightly low-slung ball with a small muzzle."""
    d = nrm(np.atleast_2d(d))
    p = 2.25
    r = (np.abs(d) ** p).sum(1) ** (-1 / p)
    P = d * r[:, None] * np.array([1.13, 1.0, .955])
    low = sstep(.45, -.75, d[:, 2])
    P[:, 0] *= 1 + .075 * low - .035 * sstep(.2, 1, d[:, 2])
    front = sstep(.2, 1, -d[:, 1])
    P[:, 1] *= 1 - .07 * front
    ab = azim(d)

    def g(a, b, s, t=None):
        return np.exp(-((ab[:, 0] - a) / s) ** 2 - ((ab[:, 1] - b) / (t or s)) ** 2)
    k = .135 * g(0, -.38, .30, .20)
    for s in (-1, 1):
        k = k + .055 * g(s * .72, -.46, .30, .24) - .060 * g(s * EYE_AB[0], EYE_AB[1], .27, .30)
    k = k - .045 * g(0, .24, .12, .34)
    return P * (1 + k)[:, None] + HC


def head_normal(ab, e=.02):
    a, b = ab
    px = head_shape(unazim([[a + e, b], [a - e, b], [a, b + e], [a, b - e]]))
    return nrm(np.cross(px[0] - px[1], px[2] - px[3]))


def on_head(ab, off=0.):
    ab = np.atleast_2d(ab)
    P = head_shape(unazim(ab))
    return P + np.array([head_normal(q) for q in ab]) * off


BC = np.array([0, .02, .93])


def body_shape(d):
    d = nrm(np.atleast_2d(d))
    P = d * np.array([.86, .76, .92])
    z = d[:, 2]
    P[:, 0] *= 1 - .20 * sstep(-.1, 1, z) + .03 * sstep(0, -.7, z)
    P[:, 1] *= 1 - .14 * sstep(-.1, 1, z)
    P[:, 1] -= .05 * sstep(.5, -.4, z) * sstep(0, 1, -d[:, 1])      # tummy
    P[:, 2] = np.where(P[:, 2] < -.70, -.70 - .16 * np.tanh((-.70 - P[:, 2]) / .16), P[:, 2])
    return P + BC


SHO = np.array([.53, 0, 1.40])
WRI = np.array([1.50, 0, 1.40])
HIP = np.array([.38, .02, .52])
ANK = np.array([.70, .0, .14])
MITT_L = 1.08


def make_rig():
    global RIG
    arm = bpy.data.armatures.new('TipRig')
    RIG = bpy.data.objects.new('TipRig', arm)
    bpy.context.scene.collection.objects.link(RIG)
    bpy.context.view_layer.objects.active = RIG
    bpy.ops.object.mode_set(mode='EDIT')

    def bone(name, h, t, parent=None, z=(0, -1, 0)):
        b = arm.edit_bones.new(name)
        b.head, b.tail = Vector(h), Vector(t)
        b.align_roll(Vector(z))
        if parent:
            b.parent = arm.edit_bones[parent]
        return b
    bone('root', (0, 0, 0), (0, 0, .3))
    bone('body', (0, .02, .3), (0, .02, 1.0), 'root')
    bone('chest', (0, .02, 1.0), (0, 0, 1.6), 'body')
    bone('head', (0, 0, 1.6), (0, 0, 3.3), 'chest')
    bone('tuft', TUFT, TUFT + np.array([0, 0, .3]), 'head')
    bone('jaw', on_head([0, -.42])[0], on_head([0, -.42])[0] + np.array([0, -.2, 0]), 'head', (0, 0, 1))
    for s, S in ((1, '.L'), (-1, '.R')):
        m = np.array([s, 1, 1])
        bone('ear' + S, EAR * m, EAR * m + nrm([s * .55, 0, .8]) * .5, 'head')
        e = EYES[s]
        bone('gaze' + S, e['c'], e['c'] + e['n'] * .3, 'head', (0, 0, 1))
        mid = (SHO + WRI) / 2
        bone('upperarm' + S, SHO * m, mid * m, 'chest')
        bone('forearm' + S, mid * m, WRI * m, 'upperarm' + S)
        k = WRI + np.array([MITT_L * .52, 0, 0])
        bone('hand' + S, WRI * m, k * m, 'forearm' + S)
        bone('fingers' + S, k * m, (WRI + np.array([MITT_L, 0, 0])) * m, 'hand' + S)
        a, b = THUMB
        bone('thumb' + S, a * m, b * m, 'hand' + S)
        bone('leg' + S, HIP * m, ANK * m, 'body')
        bone('foot' + S, ANK * m, (ANK + np.array([0, -.42, 0])) * m, 'leg' + S, (0, 0, 1))
    for i in range(6):
        bone(f'tail{i + 1}', TAIL0 + TAILD * TAILN * i / 6, TAIL0 + TAILD * TAILN * (i + 1) / 6,
             f'tail{i}' if i else 'body')
    bpy.ops.object.mode_set(mode='OBJECT')
    for pb in RIG.pose.bones:
        pb.rotation_mode = 'QUATERNION'


EAR = np.array([.70, .06, 3.02])
THUMB = (WRI + np.array([.24, 0, .26]), WRI + np.array([.47, 0, .66]))
TAIL0 = np.array([0, .36, .42])
TAILD = nrm([0, .6, .8])
TAILN = 3.55
EYE_R = np.array([.262, .16, .300])


def make_eyes_info():
    out = {}
    for s in (1, -1):
        ab = EYE_AB * [s, 1]
        n = nrm(head_normal(ab) * .55 + np.array([0, -1, 0]) * .45)
        x = nrm(np.cross(np.array([0, 0, 1.]), n))
        x = x if x[0] > 0 else -x
        z = nrm(np.cross(n, x))
        z = z if z[2] > 0 else -z
        tilt = -.10 * s                                  # outer corner slightly raised, kind not sly
        x, z = x * math.cos(tilt) + z * math.sin(tilt) * -1, z * math.cos(tilt) + x * math.sin(tilt)
        out[s] = dict(c=on_head(ab)[0] - n * .035, n=n, x=x, z=z)
    return out


def eye_point(e, x, z, scale=1.):
    """Local disc coordinates (-1..1) to the bead surface."""
    y = np.sqrt(np.clip(1 - x * x - z * z, 0, 1))
    return e['c'] + scale * (np.outer(x * EYE_R[0], e['x']) + np.outer(z * EYE_R[2], e['z']) + np.outer(y * EYE_R[1], e['n']))


TUFT = head_shape([[0, -.16, 1.]])[0]
EYES = make_eyes_info()


def build_head():
    mat = fur_material('Plush head', head_image())
    d, F = quad_sphere(20)
    V = head_shape(d)
    comb = nrm(V - (HC + [0, -1.0, -.25])) * [1, 1, .6] + [0, .1, -.45]
    fur_object('head', V, F, azim_uv(d, F), mat, 'head', .072, comb)

    # ears: soft discs with a real hollow, sewn on with the base sunk into the head
    em = fur_material('Plush ear', ear_image(), root=.80, tip=1.18)
    d, F = quad_sphere(10)
    for s, S in ((1, '.L'), (-1, '.R')):
        q = d * [s, 1, 1]
        r = np.hypot(q[:, 0], q[:, 2])
        x = .385 * q[:, 0] * (1 - .13 * sstep(-.1, 1, q[:, 2]))
        z = .415 * q[:, 2]
        cup = sstep(1.0, .15, r) * .15
        y = np.where(q[:, 1] < 0, -.115 * np.abs(q[:, 1]) ** .8 + cup, .115 * np.abs(q[:, 1]) + cup * .9)
        P = np.stack([x, y, z], 1)
        t = .60                                            # lean outwards
        yaw = .28                                          # turned a little to the front
        P = np.stack([P[:, 0] * math.cos(yaw) - P[:, 1] * math.sin(yaw), P[:, 0] * math.sin(yaw) + P[:, 1] * math.cos(yaw), P[:, 2]], 1)
        P = np.stack([P[:, 0] * math.cos(t) + P[:, 2] * math.sin(t), P[:, 1], P[:, 2] * math.cos(t) - P[:, 0] * math.sin(t)], 1)
        P = (P + EAR + nrm([.55, 0, .8]) * .25) * [s, 1, 1]
        G = F if s > 0 else [f[::-1] for f in F]
        uv = azim_uv(d * [s, 1, 1], G)
        fur_object('ear' + S, P, G, uv, em, 'ear' + S, .05, nrm(P - EAR * [s, 1, 1]))

    # tuft: three soft locks
    tm = fur_material('Plush tuft', FUR, 1.)
    for i, (x, h, lx, ly) in enumerate(((-.10, .27, -.12, -.03), (.0, .43, .09, -.13), (.10, .27, .22, .0))):
        P = crom([[x * .5, 0, -.10], [x, -.01, h * .45], [x + lx * .55, ly * .5, h * .85], [x + lx * 1.25, ly * 1.6, h]], 9) + TUFT
        t = np.linspace(0, 1, 9)
        r = .100 * np.clip(1 - t, 0, 1) ** .62 * (1 - .15 * np.exp(-(t / .2) ** 2)) + .003
        T = nrm(np.gradient(P, axis=0))
        A = nrm(np.cross(T, [0, -1, 0]))
        V, G, UV = loft(P, A * r[:, None], np.cross(T, A) * r[:, None] * .8, 10)
        fur_object(f'tuft{i + 1}', V, G, UV, tm, 'tuft', .030, T.repeat(10, 0).tolist() + [[0, 0, 0]] * 2, layers=8)

    # eyes, highlights, lids
    glass = plain('Bead eye', INK, .12)
    glass.p.inputs['Specular IOR Level'].default_value = .25
    glass.put(glass.p.inputs['Base Color'], glass.tex(eye_image())['Color'])
    glass.set(Coat_Weight=.45, Coat_Roughness=.04)
    white = plain('Eye highlight', '#FFFFFF', .3)
    white.put(white.p.inputs['Emission Color'], (1, 1, 1, 1))
    white.p.inputs['Emission Strength'].default_value = .9
    lidm = felt_material('Lid felt', '#F7DCC3')
    lash = plain('Dark thread', INK, .7, .2).m
    for s, S in ((1, '.L'), (-1, '.R')):
        e = EYES[s]
        # bead
        m = 13
        a = np.linspace(0, math.pi * .62, m)[1:]
        n = 40
        ph = np.arange(n) * 2 * math.pi / n
        L = np.concatenate([[[0, 0, 1.]]] + [np.stack([np.sin(q) * np.cos(ph), np.sin(q) * np.sin(ph), np.full(n, np.cos(q))], 1) for q in a])
        V = e['c'] + L[:, :1] * EYE_R[0] * e['x'] + L[:, 1:2] * EYE_R[2] * e['z'] + L[:, 2:] * EYE_R[1] * e['n']
        F = [[0, 1 + j, 1 + (j + 1) % n] for j in range(n)]
        for i in range(m - 2):
            F += [[1 + i * n + j, 1 + (i + 1) * n + j, 1 + (i + 1) * n + (j + 1) % n, 1 + i * n + (j + 1) % n] for j in range(n)]
        F, _ = outward(V - e['c'], F)
        uv = np.concatenate([L[f][:, :2] * .5 + .5 for f in F])
        mesh_object('eye' + S, V, F, uv, glass.m, 'head')
        # two catch lights that belong to the gaze bone
        Vs, Fs = [], []
        for hx, hz, hr in ((.27, .36, .27), (-.33, -.36, .125)):
            o = sum(map(len, Vs))
            rr = [0, .5, .85, 1.]
            loc = [[hx, hz]] + [[hx + hr * q * math.cos(p), hz + hr * q * math.sin(p) * EYE_R[0] / EYE_R[2]] for q in rr[1:] for p in np.arange(24) * math.pi / 12]
            loc = np.array(loc)
            lift = np.array([1.045] + [1.043] * 24 + [1.033] * 24 + [1.004] * 24)
            Vs.append(np.array([eye_point(e, np.array([p[0]]), np.array([p[1]]), k)[0] for p, k in zip(loc, lift)]))
            Fs += [[o, o + 1 + j, o + 1 + (j + 1) % 24] for j in range(24)]
            for i in range(2):
                Fs += [[o + 1 + i * 24 + j, o + 25 + i * 24 + j, o + 25 + i * 24 + (j + 1) % 24, o + 1 + i * 24 + (j + 1) % 24] for j in range(24)]
        mesh_object('highlights' + S, np.concatenate(Vs), Fs, None, white.m, 'gaze' + S)
        # lids are morphs on the bead: upper closes down (sleep, calm), lower pushes up (smile)
        for nm, sg, ks in (('lid_upper', 1, dict(Basis=.93, half=.42, closed=-.42)), ('lid_lower', -1, dict(Basis=.97, half=.45, closed=-.50))):
            nx, nz = 15, 6
            xs = np.sin(np.linspace(-1, 1, nx) * math.pi / 2) * .995

            def lid(k, off):
                R = np.sqrt(1 - xs ** 2)
                pts = []
                for j in range(nz):
                    z = sg * R * math.cos(math.acos(k) * j / (nz - 1))   # even steps over the bead
                    pts.append(eye_point(e, xs, z, off))
                return np.concatenate(pts)
            K = {k: lid(v, .90 if k == 'Basis' else 1.075) for k, v in ks.items()}     # tucked away when open
            F = [[j * nx + i, j * nx + i + 1, (j + 1) * nx + i + 1, (j + 1) * nx + i] for j in range(nz - 1) for i in range(nx - 1)]
            nn = normals(K['closed'], F)
            if (nn @ e['n']).mean() < 0:
                F = [f[::-1] for f in F]
            mesh_object(nm + S, K['Basis'], F, None, lidm, 'head', keys={k: v for k, v in K.items() if k != 'Basis'})

            def edge(k, off=1.085):
                R = np.sqrt(1 - xs ** 2)
                w = .006 + .013 * np.sqrt(np.clip(1 - xs ** 2, 0, 1))
                return tube(eye_point(e, xs, sg * R * k, off), w, 6, e['n'])
            KV = {k: edge(v, .88 if k == 'Basis' else 1.085) for k, v in ks.items()}
            V, F, _ = KV['Basis']
            F, _ = outward(V - V.mean(0), F)
            mesh_object(nm + '_thread' + S, V, F, None, lash, 'head', keys={k: v[0] for k, v in KV.items() if k != 'Basis'})

    # nose: a small padded triangle in satin stitch
    nd = plain('Nose satin', '#232A40', .42, .3)
    w = nd.new('ShaderNodeTexWave', wave_type='BANDS', bands_direction='X')
    nd.put(w.inputs['Vector'], nd.attr('rest', 'Vector'))
    w.inputs['Scale'].default_value = 14.
    b = nd.new('ShaderNodeBump')
    b.inputs['Distance'].default_value = .012
    b.inputs['Strength'].default_value = .6
    nd.put(b.inputs['Height'], w.outputs[1])
    nd.put(nd.p.inputs['Normal'], b.outputs[0])
    d, F = quad_sphere(8)
    c, nn = on_head([0, -.285])[0], head_normal([0, -.285])
    zz = nrm(np.cross(nn, [1, 0, 0]))
    zz = zz if zz[2] > 0 else -zz
    q = d.copy()
    q[:, 0] *= 1 + .34 * q[:, 2]
    V = c + q[:, :1] * .092 * np.array([1, 0, 0]) + q[:, 2:] * .064 * zz + -q[:, 1:2] * .055 * nn + nn * .018
    F, _ = outward(V - c, F)
    mesh_object('nose', V, F, None, nd.m, 'head')

    # mouth: one line of embroidery, with an open shape hidden behind it
    X = np.linspace(-1, 1, 25)

    def mouth_line(smile, wide):
        a = X * wide
        z = -.432 - .034 * np.abs(np.sin(X * math.pi)) ** .9 * (1 - .2 * np.abs(X)) + smile * np.abs(X) ** 2.2
        return np.stack([a, z], 1)

    def thread(ab, r=.0135, off=.015):
        return tube(on_head(ab, off), r * (1 - .55 * np.abs(np.linspace(-1, 1, len(ab))) ** 6), 6)
    KV = {k: thread(mouth_line(*v)) for k, v in dict(Basis=(.034, .142), smile=(.066, .172), calm=(.018, .118)).items()}
    V, F, _ = KV['Basis']
    F, _ = outward(V - V.mean(0), F)
    mesh_object('mouth', V, F, None, lash, 'head', keys=dict(smile=KV['smile'][0], calm=KV['calm'][0]))
    V, F, _ = tube(on_head([[0, -.335], [0, -.36], [0, -.39], [0, -.425]], .013), .011, 6)
    F, _ = outward(V - V.mean(0), F)
    mesh_object('philtrum', V, F, None, lash, 'head')

    def open_patch(depth, wide, inset=0., off=.020):
        top = mouth_line(.066, .172)[2:-2]
        xs = np.linspace(-1, 1, len(top))
        rows = []
        for j in range(7):
            u = j / 6
            bot = top[:, 1] - depth * np.sqrt(np.clip(1 - np.abs(xs) ** 2.4, 0, 1)) - .001
            rows.append(on_head(np.stack([top[:, 0] * (1 - .10 * u), top[:, 1] * (1 - u) + bot * u], 1), off + .006 * math.sin(u * math.pi)))
        return np.concatenate(rows)
    n = 21
    F = [[j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i] for j in range(6) for i in range(n - 1)]
    B, O = open_patch(.0, 1), open_patch(.165, 1)
    if (normals(O, F) @ head_normal([0, -.45])).mean() < 0:
        F = [f[::-1] for f in F]
    mesh_object('mouth_open', B - head_normal([0, -.43]) * .05, F, None, felt_material('Mouth felt', '#5A2B3A'), 'head', keys=dict(open=O))

    def tongue(depth):
        rows = []
        xs = np.linspace(-1, 1, 11)
        for j in range(5):
            u = j / 4
            lo = -.584 + .055 * np.abs(xs) ** 2.2
            hi = -.584 + depth * np.sqrt(1 - .92 * xs ** 2)
            rows.append(on_head(np.stack([xs * .088, lo * (1 - u) + np.maximum(hi, lo) * u], 1), .030 + .012 * math.sin(u * math.pi)))
        return np.concatenate(rows)
    F = [[j * 11 + i, j * 11 + i + 1, (j + 1) * 11 + i + 1, (j + 1) * 11 + i] for j in range(4) for i in range(10)]
    O = tongue(.072)
    if (normals(O, F) @ head_normal([0, -.45])).mean() < 0:
        F = [f[::-1] for f in F]
    col = on_head([0, -.44])[0] - head_normal([0, -.44]) * .08
    mesh_object('tongue', np.tile(col, (len(O), 1)) + (O - col) * .02, F, None, felt_material('Tongue felt', '#FF9C86'), 'head', keys=dict(open=O))


def build_body():
    d, F = quad_sphere(14)
    V = body_shape(d)
    t = sstep(.75, 1.25, V[:, 2])
    fur_object('body', V, F, azim_uv(d, F), fur_material('Plush body', body_image()), {'body': 1 - t, 'chest': t}, .062, (0, .05, -1))

    am = fur_material('Plush limb', FUR, 1.)
    fm = fur_material('Plush foot', FUR_D, 1.)
    dark = PARTS['mouth'].data.materials[0]
    for s, S in ((1, '.L'), (-1, '.R')):
        mir = np.array([s, 1, 1])
        n = 15
        t = np.linspace(-.16, 1.04, n)
        C = SHO + (WRI - SHO) * t[:, None]
        r = .240 - .055 * sstep(0, .9, t)
        r[0], r[1] = .12, .21
        V, F, UV = loft(C, np.outer(r, [0, 0, 1]), np.outer(r, [0, 1, 0]), 16, 2.1)
        tt = np.r_[np.repeat(t, 16), t[0], t[-1]]
        f = sstep(.22, .78, tt)
        e = .75 * sstep(.74, 1.02, tt)                      # the wrist follows the cuff
        fur_object('arm' + S, V * mir, F, UV, am, {'upperarm' + S: 1 - f, 'forearm' + S: f * (1 - e), 'hand' + S: f * e}, .055, (s, 0, -.3))

        t = np.linspace(-.25, 1.0, 9)
        C = HIP + (ANK - HIP) * t[:, None]
        r = .27 - .09 * sstep(0, 1, t)
        r[0] = .16
        ax = nrm(ANK - HIP)
        A = nrm(np.cross(ax, [0, 1, 0]))
        V, F, UV = loft(C, np.outer(r, A), np.outer(r, [0, 1, 0]), 14)
        tt = np.r_[np.repeat(t, 14), t[0], t[-1]]
        f = sstep(-.2, .3, tt)
        fur_object('leg' + S, V * mir, F, UV, am, {'body': 1 - f, 'leg' + S: f}, .05, (0, 0, -1))

        # foot: a stuffed bean with two sewn toe lines
        d, F = quad_sphere(10)

        def foot_shape(d):
            P = d.copy()
            P[:, 0] *= .265 * (1 + .14 * sstep(.3, -1, d[:, 1]))
            P[:, 1] *= .37
            P[:, 2] *= .185 * (1 + .22 * sstep(.2, -.9, d[:, 1]))
            P[:, 2] = np.maximum(P[:, 2], -.155 - .02 * np.tanh((-.155 - P[:, 2]) * 8))
            for tx in (-.085, .085):
                g = np.exp(-((P[:, 0] - tx) / .045) ** 2) * sstep(-.55, -.95, d[:, 1])
                P -= d * (.035 * g)[:, None]
            return P + ANK + [0, -.17, .02]
        P = foot_shape(d)
        fur_object('foot' + S, P * mir, F if s > 0 else [f[::-1] for f in F], azim_uv(d, F), fm, 'foot' + S, .04, (0, .4, -.6))
        for j, tx in enumerate((-.085, .085)):
            a = np.linspace(-.15, .95, 8)
            q = nrm(np.stack([np.full(8, tx / .30), -np.cos(a), np.sin(a)], 1))
            lift = np.interp(np.arange(8), [0, 1, 6, 7], [-.01, .034, .034, -.01])
            V, G, _ = tube((foot_shape(q) + q * lift[:, None]) * mir, .0125, 6, (s, 0, 0.01))
            G, _ = outward(V - V.mean(0), G)
            mesh_object(f'toe{j + 1}' + S, V, G, None, dark, 'foot' + S)


def mitt_profile(y):
    """Half width and half thickness of the hand part, y = 0 at the wrist, 1 at the tip."""
    k = np.interp(y, [0, .12, .3, .5, .68, 1], [.215, .285, .350, .390, .395, .385])
    e = np.sqrt(np.clip(1 - (np.clip((y - .56) / .44, 0, 1)) ** 2.5, 0, 1))
    t = np.interp(y, [0, .12, .3, .55, 1], [.185, .215, .235, .225, .20])
    return k * e, t * np.clip(1 - (np.clip((y - .50) / .50, 0, 1)) ** 2.8, 0, 1) ** .5


SW, RH = .132, .104


def knit_uv(P2, F, arc, y):
    """UV measured in stitches: arc length from the middle of the front or back panel."""
    out = []
    for f in F:
        a = arc[f].copy()
        per = P2[f]
        for i in range(1, len(a)):
            while a[i] - a[0] > per[i] / 2:
                a[i] -= per[i]
            while a[i] - a[0] < -per[i] / 2:
                a[i] += per[i]
        m = a.mean()
        p = per.mean()
        if abs(m) > p / 4:                                # back panel, measured from its own middle
            a = a - math.copysign(p / 2, m)
        out.append(np.stack([a / SW / 4, y[f] / RH / 4], 1))
    return np.concatenate(out)


def build_mitts():
    knit = knit_images()
    km = knit_material('Knit tangerine', knit, MITT, '#D9532B')
    fuzz = fur_material('Mitt fuzz', '#FF9468', 1., scale=70., radius=.40, root=1., tip=1.05, sheen=.2, sheer=(.22, .30))
    cream = fur_material('Cuff wool', '#FFF3E2', 1., scale=80., radius=.55, root=.86, tip=1.05, sheen=.2, sheer=(.5, .3))
    pad = felt_material('Palm felt', '#FFB48F')
    seam = plain('Cream thread', '#FFE3CB', .8, .3).m
    n = 32
    ys = np.r_[np.linspace(-.06, .62, 13), .62 + .38 * np.sin(np.linspace(0, 1, 11)[1:] * math.pi / 2)]
    ys[-1] = .9985
    for s, S in ((1, '.L'), (-1, '.R')):
        # local axes in the bind pose: fingers +X, palm to the front, thumb up
        def W(a, y, p):
            a, y, p = np.broadcast_arrays(*(np.asarray(q, float) for q in (a, y, p)))
            return (np.stack([y * MITT_L, -p, a], -1) + WRI) * [s, 1, 1]
        w, t = mitt_profile(np.clip(ys, 0, 1))
        C = np.stack([ys * MITT_L, ys * 0, ys * 0], 1)
        V, F, _ = loft(C, np.outer(w, [0, 0, 1]), np.outer(t, [0, -1, 0]), n, 2.35)
        R = V[:len(ys) * n].reshape(len(ys), n, 3)
        seg = np.linalg.norm(np.roll(R, -1, 1) - R, axis=2)
        per = seg.sum(1)
        arc = np.concatenate([np.zeros((len(ys), 1)), np.cumsum(seg, 1)[:, :-1]], 1) - per[:, None] / 4
        arc = (arc + per[:, None] / 2) % per[:, None] - per[:, None] / 2
        along = np.r_[0, np.cumsum(np.hypot(np.diff(ys) * MITT_L, np.diff(t)))]
        along = along - along[1]
        P2 = np.r_[per.repeat(n), per[0], per[-1]]
        arcv = np.r_[arc.ravel(), 0, 0]
        yv = np.r_[along.repeat(n), along[0], along[-1]]
        uv = knit_uv(np.maximum(P2, 1e-6), F, arcv, yv)
        # a mitten is stuffed: palm slightly hollow, back full
        yy = V[:, 0] / MITT_L
        V[:, 1] += -.03 * np.sin(np.clip(yy, 0, 1) * math.pi) * -1
        f = sstep(.36, .70, yy)
        P = (V + WRI) * [s, 1, 1]
        F2 = F if s > 0 else [q[::-1] for q in F]
        if s < 0:
            uv = np.concatenate([u[::-1] for u in np.split(uv, np.cumsum([len(q) for q in F])[:-1])])
        fur_knit('mitt' + S, P, F2, uv, km, fuzz, {'hand' + S: 1 - f, 'fingers' + S: f}, (s, 0, 0))

        # thumb, with a flared base that melts into the hand like a knitted gore
        a = np.r_[np.linspace(0, .62, 8), .62 + .38 * np.sin(np.linspace(0, 1, 8)[1:] * math.pi / 2)]
        a[-1] = .9985
        cen = crom([[.08, .15], [.28, .22], [.48, .315], [.655, .435]], 200)[np.round(a * 199).astype(int)]     # (thumb axis, finger axis)
        r = np.interp(a, [0, .16, .34, .6, .8, 1], [.24, .190, .156, .162, .160, .15]) * np.sqrt(np.clip(1 - np.clip((a - .60) / .40, 0, 1) ** 2.4, 0, 1))
        a2 = a
        CC = np.stack([cen[:, 1] * MITT_L, cen[:, 0] * 0, cen[:, 0]], 1)
        T = nrm(np.gradient(CC, axis=0))
        A = nrm(np.cross(T, [0, 1, 0]))
        nt = 18
        V, F, _ = loft(CC, A * r[:, None], np.outer(r * (.95 - .10 * sstep(.4, 0, a)), [0, -1, 0]), nt, 2.1, vv=a2)
        per = np.full(len(V), 2 * math.pi * .15)
        ph = np.arange(nt) / nt
        arcv = np.r_[np.tile(((ph - .25 + .5) % 1 - .5) * per[0], len(CC)), 0, 0]
        al = np.r_[0, np.cumsum(np.linalg.norm(np.diff(CC, axis=0), axis=1))]
        yv = np.r_[al.repeat(nt), al[0], al[-1]]
        F, _ = outward(V - V.mean(0), F)
        uv = knit_uv(per, F, arcv, yv)
        ty = np.r_[a.repeat(nt), 0, 1]
        f = sstep(.12, .5, ty)
        P = (V + WRI) * [s, 1, 1]
        if s < 0:
            uv = np.concatenate([u[::-1] for u in np.split(uv, np.cumsum([len(q) for q in F])[:-1])])
            F = [q[::-1] for q in F]
        fur_knit('thumb' + S, P, F, uv, km, fuzz, {'hand' + S: 1 - f, 'thumb' + S: f}, (s, 0, .5))

        # palm: an appliqued felt pad with a running stitch
        def palm(x, y, lift):
            w0, t0 = mitt_profile(y)
            h = t0 * np.clip(1 - np.abs(x / w0) ** 2.35, 0, 1) ** (1 / 2.35)
            return W(x, y, h - .03 * np.sin(y * math.pi) + lift)
        rr = np.array([0, .3, .6, .84, .96, 1.])
        lf = np.array([.034, .034, .034, .032, .026, .002])
        th = np.arange(28) * 2 * math.pi / 28
        ox, oy = lambda q: .235 * np.cos(q) * (1 - .06 * np.sin(q)), lambda q: .53 + .265 * np.sin(q)
        Vp = [palm(np.array([0.]), np.array([.53]), .034)]
        for q, l in zip(rr[1:], lf[1:]):
            Vp.append(palm(ox(th) * q, .53 + (oy(th) - .53) * q, l))
        Vp = np.concatenate(Vp)
        F = [[0, 1 + j, 1 + (j + 1) % 28] for j in range(28)]
        for i in range(4):
            F += [[1 + i * 28 + j, 1 + (i + 1) * 28 + j, 1 + (i + 1) * 28 + (j + 1) % 28, 1 + i * 28 + (j + 1) % 28] for j in range(28)]
        if (normals(Vp, F) @ np.array([0, -1, 0])).mean() < 0:
            F = [q[::-1] for q in F]
        f = sstep(.36, .70, (Vp[:, 0] * s - WRI[0]) / MITT_L)
        mesh_object('palm' + S, Vp, F, None, pad, {'hand' + S: 1 - f, 'fingers' + S: f})
        SV, SF = [], []
        for k in range(18):
            q = np.linspace(k, k + .55, 3) * 2 * math.pi / 18
            P = palm(ox(q) * .87, .53 + (oy(q) - .53) * .87, np.array([.030, .042, .030]))
            v, g, _ = tube(P, .0085, 5, (0, -1, .01))
            g, _ = outward(v - v.mean(0), g)
            SF += [[i + sum(map(len, SV)) for i in x] for x in g]
            SV.append(v)
        SV = np.concatenate(SV)
        f = sstep(.36, .70, (SV[:, 0] * s - WRI[0]) / MITT_L)
        mesh_object('palm_stitch' + S, SV, SF, None, seam, {'hand' + S: 1 - f, 'fingers' + S: f})

        # ribbed cuff, turned back on itself
        prof = np.array([[-.13, .150], [-.18, .222], [-.15, .262], [-.07, .272], [.02, .275], [.085, .268], [.12, .240], [.115, .19]])
        ribs, k = 18, 4
        nc = ribs * k
        ph = np.arange(nc) * 2 * math.pi / nc
        V = []
        for i, (y, r) in enumerate(prof):
            b = (.020 if 0 < i < len(prof) - 1 else .008) * np.cos(ph * ribs)
            V.append(W((r + b) * np.sin(ph) * 1.02, (y + 0 * ph) / MITT_L, (r + b) * np.cos(ph) * .90))
        V = np.concatenate(V)
        F = [[i * nc + j, i * nc + (j + 1) % nc, (i + 1) * nc + (j + 1) % nc, (i + 1) * nc + j] for i in range(len(prof) - 1) for j in range(nc)]
        F, _ = outward(V - WRI * [s, 1, 1], F)
        fur_object('cuff' + S, V, F, np.zeros((sum(map(len, F)), 2)), cream, 'hand' + S, .022, (s, 0, 0), layers=4)


def fur_knit(name, V, F, UV, knit, fuzz, weights, comb):
    """Knitted surface with a thin woolly halo from four sparse shells."""
    F, UV = outward(V - V.mean(0), F, UV)
    b = fur_object(name, V, F, UV, fuzz, weights, .030, comb, layers=4)
    b.data.materials[0] = knit
    return b


def build_tail():
    n, m = 24, 38
    t = np.linspace(0, 1, m) ** .92
    t = np.r_[np.linspace(0, .72, 24), .72 + .28 * np.sin(np.linspace(0, 1, 15)[1:] * math.pi / 2)]
    w = np.interp(t, [0, .12, .3, .5, .68, .82, 1], [.15, .22, .39, .55, .625, .62, .60])
    w *= np.sqrt(np.clip(1 - np.clip((t - .70) / .30, 0, 1) ** 2.3, 0, 1)) + .002
    # smooth the interpolated profile
    w[1:20] = np.convolve(np.pad(w, 2, 'edge'), np.ones(5) / 5, 'valid')[1:20]
    th = np.interp(t, [0, .2, .6, 1], [.13, .16, .20, .16]) * np.sqrt(np.clip(1 - np.clip((t - .72) / .28, 0, 1) ** 2.4, 0, 1)) + .002
    C = TAIL0 + np.outer(t * TAILN, TAILD)
    nn = nrm(np.cross([1, 0, 0], TAILD))
    V, F, UV = loft(C, np.outer(w, [1, 0, 0]), np.outer(th, nn), n, 2.0, vv=t)
    tt = np.r_[t.repeat(n), 0, 1.]
    W = {}
    x = tt * 6 - .5
    for i in range(6):
        W[f'tail{i + 1}'] = np.clip(1 - np.abs(np.clip(x, 0, 5) - i), 0, 1)
    fur_object('tail', V, F, UV, fur_material('Plush tail', tail_image(), scale=66.), W, .095, TAILD, .75)


def build_membrane():
    """The gliding skin: a padded sheet from wrist to ankle, sewn to arm, flank and leg."""
    n = 17
    s_ = np.linspace(0, 1, n)
    s, t = np.meshgrid(s_, s_, indexing='ij')              # s: flank to free edge, t: arm to leg
    A0, A1 = np.array([.50, .03, 1.30]), np.array([1.46, .03, 1.34])
    L0, L1 = np.array([.48, .05, .34]), np.array([.76, .04, .20])

    def flank(t):
        return A0 * (1 - t)[..., None] + L0 * t[..., None] + np.multiply.outer(np.sin(t * math.pi), [.13, 0, 0])

    def free(t):
        return A1 * (1 - t)[..., None] + L1 * t[..., None] + np.multiply.outer(np.sin(t * math.pi) ** .9, [-.04, 0, .03])
    c = lambda a, b, s: a * (1 - s)[..., None] + b * s[..., None]
    P = c(flank(t), free(t), s) + c(c(A0, A1, s), c(L0, L1, s), t) - c(c(A0, A1, s), c(L0, L1, s), t)
    y, x = np.mgrid[0:256, 0:256]
    S, T = (y + .5) / 256, (x + .5) / 256                  # image rows follow s
    hem = np.exp(-((S - .90) / .010) ** 2)
    dash = sstep(.35, .5, .5 + .5 * np.cos(T * 2 * math.pi * 15))
    px = np.ones((256, 256, 1)) * rgb(FUR_L)
    px = px * (1 - .16 * hem)[..., None]
    px = mix(px, rgb('#D9DEF2'), np.exp(-((S - .90) / .013) ** 4) * dash)
    L = (1 - .8 * np.exp(-((S - .90) / .03) ** 2)) * (.85 + .3 * vnoise(256, 256, 12, 8))
    mat = fur_material('Plush membrane', image('membrane_color_len', np.dstack([px, L])), scale=82., root=1.0, tip=1.42)
    for sg, Sx in ((1, '.L'), (-1, '.R')):
        th = .030 * (1 - .35 * s)
        Nn = np.array([0, 1., 0])
        front, back = P - th[..., None] * Nn, P + th[..., None] * Nn
        V = np.concatenate([front.reshape(-1, 3), back.reshape(-1, 3)])
        F, UV = [], []
        o = n * n
        for i in range(n - 1):
            for j in range(n - 1):
                q = [i * n + j, (i + 1) * n + j, (i + 1) * n + j + 1, i * n + j + 1]
                u = [(j, i), (j, i + 1), (j + 1, i + 1), (j + 1, i)]
                F += [q, [k + o for k in q[::-1]]]
                UV += u + u[::-1]
        rim = [i * n for i in range(n)] + [(n - 1) * n + j for j in range(1, n)] + [i * n + n - 1 for i in range(n - 2, -1, -1)] + [j for j in range(n - 2, 0, -1)]
        for a, b in zip(rim, rim[1:] + rim[:1]):
            F.append([a, b, b + o, a + o])
            u = [(a % n, a // n), (b % n, b // n)]
            UV += [u[0], u[1], u[1], u[0]]
        # rim winding: check against one front face
        UV = np.array(UV, float) / (n - 1) * .985 + .0075
        F, UV = outward(V - V.mean(0), F, UV)
        ss, tt = np.tile(s.ravel(), 2), np.tile(t.ravel(), 2)
        k = sstep(-.05, .62, ss)
        arm, leg = k * sstep(1, 0, tt), k * sstep(0, 1, tt)
        body = 1 - k
        f = sstep(.22, .78, ss)
        ch = sstep(.85, .15, tt)
        Wt = {'upperarm' + Sx: arm * (1 - f), 'forearm' + Sx: arm * f, 'leg' + Sx: leg, 'body': body * (1 - ch), 'chest': body * ch}
        bil = np.sin(ss * math.pi * .8) * np.sin(tt * math.pi)
        mir = np.array([sg, 1, 1])
        G = F if sg > 0 else [q[::-1] for q in F]
        if sg < 0:
            UV = np.concatenate([u[::-1] for u in np.split(UV, np.cumsum([len(q) for q in F])[:-1])])
        fur_object('membrane' + Sx, V * mir, G, UV, mat, Wt, .030, (0, 0, -1), layers=8)
        for ob in (PARTS['membrane' + Sx], PARTS['membrane' + Sx + '_fur']):
            r = len(ob.data.vertices) // len(bil)
            co = np.empty(len(ob.data.vertices) * 3, np.float32)
            ob.data.vertices.foreach_get('co', co)
            ob.shape_key_add(name='Basis')
            k = ob.shape_key_add(name='billow')
            k.data.foreach_set('co', (co.reshape(-1, 3) + np.outer(np.tile(bil, r), [0, .10, 0]) + np.outer(np.tile(ss ** 2 * np.sin(tt * math.pi), r), [.30 * sg, 0, -.06])).astype(np.float32).ravel())
            k.value = 0


# ------------------------------------------------------------------ poses

def upd():
    bpy.context.view_layer.update()


def frame3(y, z):
    y = nrm(y)
    z = nrm(np.asarray(z, float) - y * np.dot(z, y))
    x = np.cross(y, z)
    return Matrix(np.stack([x, y, z], 1).tolist())


def aim(name, y, z, at=None):
    pb = RIG.pose.bones[name]
    M = frame3(y, z).to_4x4()
    M.translation = pb.matrix.translation if at is None else Vector(at)
    pb.matrix = M
    upd()


def turn(name, x=0, y=0, z=0):
    """Rotate about the bone's own head, in armature axes (degrees)."""
    pb = RIG.pose.bones[name]
    R = Matrix.Rotation(math.radians(z), 3, 'Z') @ Matrix.Rotation(math.radians(y), 3, 'Y') @ Matrix.Rotation(math.radians(x), 3, 'X')
    M = (R @ pb.matrix.to_3x3()).to_4x4()
    M.translation = pb.matrix.translation
    pb.matrix = M
    upd()


def arm(side, wrist, fingers, palm, pole=(1, .35, -.8), curl=0, thumb=0, stretch=1.):
    """Two-bone reach. Positions are for his left side and are mirrored for the right.
    Stretch opens the elbow joint a little (plain translation, so it survives glTF)."""
    S = '.L' if side > 0 else '.R'
    m = np.array([side, 1, 1])
    W, f, p, pole = (np.asarray(q, float) * m for q in (wrist, fingers, palm, pole))
    sh = np.array(RIG.pose.bones['upperarm' + S].head)
    l0 = np.linalg.norm(WRI - SHO) / 2
    l = l0 * stretch
    D = W - sh
    d = min(np.linalg.norm(D), 2 * l * .999)
    D = nrm(D)
    q = nrm(pole - D * np.dot(pole, D))
    e = sh + D * d / 2 + q * math.sqrt(l * l - d * d / 4)
    aim('upperarm' + S, e - sh, (0, -1, .001) if abs(nrm(e - sh)[1]) < .9 else (0, 0, 1))
    W = sh + D * d
    aim('forearm' + S, W - e, p, W - nrm(W - e) * l0)
    aim('hand' + S, f, p, W)
    pn = nrm(p - nrm(f) * np.dot(p, nrm(f)))
    if curl:
        c = math.radians(curl)
        aim('fingers' + S, nrm(f) * math.cos(c) + pn * math.sin(c), pn * math.cos(c) - nrm(f) * math.sin(c))
    if thumb:
        pb = RIG.pose.bones['thumb' + S]
        Y = np.array(pb.matrix.to_3x3().col[1])
        c = math.radians(thumb)
        aim('thumb' + S, Y * math.cos(c) + nrm(f) * math.sin(c), pn)


def tail(points, normal):
    P = crom(points, 60)
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]
    Q = np.stack([np.interp(np.linspace(0, s[-1], 7), s, P[:, k]) for k in range(3)], 1)
    normal = np.asarray(normal, float)
    for i in range(6):
        z = normal if normal.ndim == 1 else normal[0] * (1 - i / 5) + normal[1] * i / 5
        aim(f'tail{i + 1}', Q[i + 1] - Q[i], z)


def stand(side, out=0., turnout=10.):
    S = '.L' if side > 0 else '.R'
    aim('leg' + S, (side * (.05 + out), -.50, -.80), (0, -1, 0))
    a = math.radians(turnout)
    aim('foot' + S, (side * math.sin(a), -math.cos(a), 0), (0, 0, 1))


def face(**kw):
    """Morphs: smile, calm, open, upper(.L/.R), lower, billow, all 0..1."""
    for ob in PARTS.values():
        if ob.data.shape_keys:
            for k in ob.data.shape_keys.key_blocks[1:]:
                k.value = 0
    for nm in ('mouth',):
        for k in ('smile', 'calm'):
            PARTS[nm].data.shape_keys.key_blocks[k].value = kw.get(k, 0)
    for nm in ('mouth_open', 'tongue'):
        PARTS[nm].data.shape_keys.key_blocks['open'].value = kw.get('open', 0)
    for S in ('.L', '.R'):
        for which in ('upper', 'lower'):
            v = kw.get(which + S, kw.get(which, 0))
            other = 'lower' if which == 'upper' else 'upper'
            v = max(v, kw.get(other + S, kw.get(other, 0)) - .5)     # past half way the lids meet
            for nm in ('lid_' + which, 'lid_' + which + '_thread'):
                kb = PARTS[nm + S].data.shape_keys.key_blocks
                kb['half'].value = v * 2 if v < .5 else 2 - 2 * v
                kb['closed'].value = max(0, 2 * v - 1)
        for nm in ('membrane' + S, 'membrane' + S + '_fur'):
            PARTS[nm].data.shape_keys.key_blocks['billow'].value = kw.get('billow', 0)


TAIL_REST = [[0, .36, .42], [.22, 1.12, .30], [1.02, 1.68, .72], [1.56, 1.66, 1.50], [1.76, 1.46, 2.35], [2.16, 1.66, 3.10]]
TAIL_FACE = [(-.10, -1, .1), (-.50, -1, .15)]


def pose_rest():
    turn('chest', x=-2)
    turn('head', x=2, y=-3)
    for s in (1, -1):
        stand(s)
    # one mitt laid over the other, thumbs up: contented, and never a heart
    arm(1, (.86, -.76, 1.02), (-.90, -.40, .20), (-.40, .90, -.12), pole=(1, .1, -.35), curl=20)
    arm(-1, (.90, -.60, .80), (-.95, -.30, .06), (-.30, .95, -.05), pole=(1, .1, -.35), curl=16)
    tail(TAIL_REST, TAIL_FACE)
    face()


def pose_listening():
    turn('body', y=-3)
    turn('chest', y=-3)
    turn('head', y=13, x=1, z=-6)
    for s in (1, -1):
        stand(s)
    arm(1, (1.58, -.30, 2.06), (-.12, .02, 1.), (-.62, -.78, .0), pole=(1, .2, -1), curl=24, stretch=1.28)
    arm(-1, (.95, -.58, .89), (-.88, -.44, .05), (-.44, .88, -.05), pole=(1, .1, -.35), curl=20)
    turn('ear.L', y=-8, z=14)
    turn('ear.R', y=5)
    # the tail swings to the other side, so that the raised mitt has its own silhouette
    tail([[0, .36, .42], [-.26, 1.08, .32], [-1.12, 1.45, .62], [-1.62, 1.40, 1.32], [-1.74, 1.22, 2.12], [-2.14, 1.30, 2.82]], (.25, -1, .1))
    face(smile=.35)


def pose_gliding():
    turn('root', x=12)
    turn('head', x=-8, y=4)
    for s in (1, -1):
        S = '.L' if s > 0 else '.R'
        arm(s, (2.02, -.16, 1.80), (.90, -.10, .40), (.05, -1, .12), pole=(.3, .4, -1), curl=8, stretch=1.52)
        hip = np.array(RIG.pose.bones['leg' + S].head) + [s * .46, 0, -.04]
        aim('leg' + S, (s * .86, -.10, -.42), (0, -1, 0), hip)
        aim('foot' + S, (s * .62, -.42, -.66), (s * .3, -.80, .35))
        turn('ear' + S, y=s * 10, x=-14)
    turn('tuft', x=-22)
    tail([[0, .36, .42], [.02, 1.0, .20], [.10, 1.5, -.25], [.22, 1.75, -.9], [.42, 1.65, -1.6], [.75, 1.4, -2.2]], (0, -1, .35))
    face(smile=1, open=1, billow=1)


def pose_asking():
    turn('head', x=2, y=-6)
    for s in (1, -1):
        stand(s)
        arm(s, (1.24, -.50, 1.10), (.82, -.46, .34), (-.08, -.62, .78), pole=(.6, .5, -1), curl=12, stretch=1.06)
    tail([[0, .36, .42], [.24, 1.05, .36], [.92, 1.25, .85], [1.22, 1.2, 1.65], [1.42, 1.1, 2.45], [1.90, 1.0, 3.15]], (-.15, -1, .1))
    face(calm=1)


def pose_notch():
    turn('root', x=6)
    turn('chest', x=6)
    turn('head', x=-4, y=-9)
    for s in (1, -1):
        stand(s)
        arm(s, (.80, -.80, 1.33), (-.10, -.55, -.80), (0, .82, -.55), pole=(1, .3, .1), curl=20)
    tail(TAIL_REST, TAIL_FACE)
    face(smile=.5)


POSES = dict(rest=pose_rest, listening=pose_listening, gliding=pose_gliding, asking=pose_asking, notch=pose_notch)
FRAMES = {k: i * 10 + 1 for i, k in enumerate(POSES)}


def key_poses():
    sc = bpy.context.scene
    for name, fn in POSES.items():
        for pb in RIG.pose.bones:
            pb.matrix_basis = Matrix()
        upd()
        fn()
        f = FRAMES[name]
        for pb in RIG.pose.bones:
            pb.keyframe_insert('rotation_quaternion', frame=f)
            pb.keyframe_insert('location', frame=f)
        for ob in PARTS.values():
            if ob.data.shape_keys:
                for k in ob.data.shape_keys.key_blocks[1:]:
                    k.keyframe_insert('value', frame=f)
        sc.timeline_markers.new(name, frame=f)
    sc.frame_start, sc.frame_end = 1, max(FRAMES.values())


# ------------------------------------------------------------------ stage

def stage():
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.samples = int(ENV('TIP_SPP', 24 if SHOT else 80))
    sc.cycles.use_denoising = True
    sc.cycles.max_bounces = 6
    sc.cycles.diffuse_bounces = 3
    sc.cycles.transparent_max_bounces = 48
    sc.cycles.seed = 3
    sc.view_settings.view_transform = 'Standard'
    sc.view_settings.look = 'None'
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = 'PNG'
    sc.render.image_settings.color_mode = 'RGBA'
    w = bpy.data.worlds.new('Studio')
    sc.world = w
    w.use_nodes = True
    nt = w.node_tree
    bg = nt.nodes['Background']
    bg.inputs[1].default_value = .70
    # a plain sky-to-floor ramp: soft daylight from above, a little bounce from below
    tc, sx, mr = (nt.nodes.new(k) for k in ('ShaderNodeTexCoord', 'ShaderNodeSeparateXYZ', 'ShaderNodeValToRGB'))
    nt.links.new(tc.outputs['Generated'], sx.inputs[0])
    nt.links.new(sx.outputs[2], mr.inputs[0])
    mr.color_ramp.elements[0].color = lin('#B9C2D2')
    mr.color_ramp.elements[1].color = lin('#F4F8FF')
    nt.links.new(mr.outputs[0], bg.inputs[0])

    def area(name, loc, size, power, col, target=(0, 0, 1.6)):
        l = bpy.data.lights.new(name, 'AREA')
        l.shape, l.size, l.energy, l.color = 'DISK', size, power, lin(col)[:3]
        o = bpy.data.objects.new(name, l)
        o.location = loc
        o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat('-Z', 'Y').to_euler()
        o.visible_glossy = False        # the catch lights are modelled, so the eyes stay calm
        bpy.data.collections['Studio'].objects.link(o)
        return o
    area('Key', (4.2, -6.5, 7.0), 4.0, 760, '#FFF6EA')
    area('Fill', (-6.5, -5.0, 3.0), 5.0, 190, '#E4EEFF')
    # the rim only touches edges; without a shadow it leaves no streak on the floor
    area('Rim', (-3.0, 6.0, 5.5), 3.0, 330, '#FFFFFF').data.use_shadow = False
    me = bpy.data.meshes.new('Floor')
    me.from_pydata([(-20, -20, 0), (20, -20, 0), (20, 20, 0), (-20, 20, 0)], [], [[0, 1, 2, 3]])
    me.materials.append(plain('Floor', FOG, 1.).m)
    fl = bpy.data.objects.new('Floor', me)
    fl.is_shadow_catcher = True
    fl.visible_glossy = False
    bpy.data.collections['Studio'].objects.link(fl)
    cam = bpy.data.objects.new('Camera', bpy.data.cameras.new('Camera'))
    bpy.data.collections['Studio'].objects.link(cam)
    sc.camera = cam


def camera(target, az, el, dist, lens):
    c = bpy.context.scene.camera
    a, e = math.radians(az), math.radians(el)
    t = Vector(target)
    c.location = t + Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e))) * dist
    c.rotation_euler = (t - c.location).to_track_quat('-Z', 'Y').to_euler()
    c.data.lens = lens
    c.data.sensor_width = 36


#        pose, target, azimuth, elevation, distance, lens, floor
SHOTS = dict(
    hero=('rest', (.56, 0, 1.72), 22, 8, 15, 106, True),
    front=('rest', (.33, 0, 1.76), 0, 5, 15, 108, True),
    side=('rest', (.10, .38, 1.76), -90, 5, 15, 108, True),
    back=('rest', (.40, 0, 1.76), 180, 5, 15, 108, True),
    listening=('listening', (-.10, 0, 1.76), 0, 5, 15, 104, True),
    gliding=('gliding', (0, 0, 1.12), 0, -4, 13, 65, False),
    asking=('asking', (.02, 0, 1.76), 0, 6, 15, 98, True),
    notch=('notch', (.04, 0, 1.75), 0, 3, 15, 112, False),
    face=('rest', (0, -.8, 2.35), -14, 4, 15, 240, True),
    mitts=('rest', (0, -.8, 1.0), -14, 6, 15, 260, True),
    palm=('asking', (1.3, -.8, 1.2), 0, 6, 15, 300, True),
    small=('rest', (0, 0, 1.75), 0, 4, 15, 128, False),
)


def shoot(name, w, h, path=None, only=None):
    """Render a shot, return RGBA pixels (sRGB values, straight alpha), top row first."""
    sc = bpy.context.scene
    pose, tgt, az, el, dist, lens, floor = SHOTS[name]
    sc.frame_set(FRAMES[pose])
    camera(tgt, az, el, dist, lens)
    bpy.data.objects['Floor'].hide_render = not floor
    # the light rig follows the camera, so every view is lit the same way
    RIGL.rotation_euler = (0, 0, math.radians(az))
    sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = w, h, 100
    b = ENV('TIP_BORDER')
    if b and SHOT:
        x0, y0, x1, y1 = map(float, b.split(','))
        sc.render.use_border = sc.render.use_crop_to_border = True
        sc.render.border_min_x, sc.render.border_min_y, sc.render.border_max_x, sc.render.border_max_y = x0, y0, x1, y1
    if SHOT and ENV('TIP_FACE'):                           # test the lids: TIP_FACE="upper=1,lower=.4"
        if ENV('TIP_FACE'):
            for ob in PARTS.values():
                if ob.data.shape_keys:
                    ob.data.shape_keys.animation_data_clear()
        face(**{k: float(v) for k, v in (q.split('=') for q in ENV('TIP_FACE').split(','))})
    path = path or os.path.join(tempfile.gettempdir(), f'tip_plush_{os.getpid()}.png')
    for ob in PARTS.values():
        ob.is_holdout = bool(only) and not any(ob.name.startswith(k) for k in only)
        ob.hide_render = ob.is_holdout and ob.name.endswith('_fur') or bool(ENV('TIP_BLACK')) and ob.name.endswith('_fur')
    sc.render.filepath = path
    t = time.time()
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(path)
    W, H = im.size
    px = np.empty(W * H * 4, np.float32)
    im.pixels.foreach_get(px)
    bpy.data.images.remove(im)
    os.remove(path)
    print(f'shot {name} {W}x{H} {time.time() - t:.1f}s', flush=True)
    return px.reshape(H, W, 4)[::-1].astype(float)


def over(bg, fg, x=0, y=0, shadow=rgb('#27324E')):
    """Composite; black shadow-catcher pixels are tinted dusk so that shadows stay airy."""
    h, w = fg.shape[:2]
    H, W = bg.shape[:2]
    X0, Y0, X1, Y1 = max(x, 0), max(y, 0), min(x + w, W), min(y + h, H)
    f = fg[Y0 - y:Y1 - y, X0 - x:X1 - x]
    a = f[..., 3:]
    c = f[..., :3]
    dark = sstep(.06, .0, c.max(-1, keepdims=True)) * (a > 0)
    dark = np.maximum(dark, np.clip(1 - c.max(-1, keepdims=True) / .24, 0, 1) * (a < .998))   # fur edges over shadow
    c = c * (1 - dark) + shadow * dark
    # floor shadows fade out before the picture ends, so panels join without a step
    u = np.linspace(0, 1, w)[X0 - x:X1 - x]
    a = a * (1 - dark * (1 - sstep(0, .16, np.minimum(u, 1 - u)))[None, :, None])
    bg[Y0:Y1, X0:X1] = bg[Y0:Y1, X0:X1] * (1 - a) + c * a
    return bg


def fog(w, h):
    return np.ones((h, w, 1)) * rgb(FOG)


def save(path, px):
    h, w = px.shape[:2]
    im = bpy.data.images.new('out', w, h)
    im.pixels.foreach_set(np.dstack([np.clip(px, 0, 1), np.ones((h, w))])[::-1].astype(np.float32).ravel())
    im.filepath_raw, im.file_format = path, 'PNG'
    im.save()
    bpy.data.images.remove(im)
    print('wrote', path, flush=True)


def shrink(px, n):
    """Area filter with premultiplied alpha, square images."""
    H = px.shape[0]
    e = np.linspace(0, H, n + 1)
    W = np.clip(np.minimum(np.arange(1, H + 1)[None], e[1:, None]) - np.maximum(np.arange(H)[None], e[:-1, None]), 0, 1)
    W /= W.sum(1, keepdims=True)
    q = px.copy()
    q[..., :3] *= q[..., 3:]
    q = np.einsum('ai,ijc,bj->abc', W, q, W)
    q[..., :3] /= np.maximum(q[..., 3:], 1e-6)
    return q


def notch_sheet(scale=1):
    W, H = 1200 // scale, 500 // scale
    out = fog(W * 2, H * 2)                               # drawn at 2x for clean edges
    y, x = np.mgrid[0:H * 2, 0:W * 2] / (2 / scale) + .5
    cx, hw, bot, r = 380, 250, 338, 84
    dx = np.abs(x - cx) - (hw - r)
    dy = y - (bot - r)
    d = np.hypot(np.maximum(dx, 0), np.maximum(dy, 0)) + np.minimum(np.maximum(dx, dy), 0) - r
    # small concave shoulders where the hollow meets the top edge, like the real notch
    q = 26
    sh = (np.abs(x - cx) - hw < q) & (np.abs(x - cx) >= hw) & (y < q) & (np.hypot(np.abs(x - cx) - hw - q, y - q) > q)
    ins = (d < 0) | sh
    out[ins] = 0
    n = 620 // scale * 2
    full = shoot('notch', n, n)
    mitts = shoot('notch', n, n, only=('mitt', 'thumb', 'cuff', 'palm'))
    X, Y = int((cx - 310) / scale * 2), int((bot - 369) / scale * 2)
    clip = full.copy()
    yy, xx = np.mgrid[0:n, 0:n]
    yy, xx = np.clip(yy + Y, 0, H * 2 - 1), np.clip(xx + X, 0, W * 2 - 1)
    clip[..., 3] *= ins[yy, xx]
    over(out, clip, X, Y)
    over(out, mitts, X, Y)
    out = out.reshape(H, 2, W, 2, 3).mean((1, 3))
    s = shoot('small', 480, 480)
    for px, cx in ((64, 800), (120, 980)):
        n = px // scale
        over(out, shrink(s, n), int(cx / scale - n / 2), int(300 / scale - n))
    return out


# ------------------------------------------------------------------ main

for ob in list(bpy.data.objects):
    bpy.data.objects.remove(ob)
for c in list(bpy.data.collections):
    bpy.data.collections.remove(c)
for c in ('Tip', 'Fur shells', 'Studio'):
    bpy.context.scene.collection.children.link(bpy.data.collections.new(c))
make_rig()
build_head()
build_body()
build_mitts()
build_tail()
build_membrane()
key_poses()
stage()
RIGL = bpy.data.objects.new('LightRig', None)
bpy.data.collections['Studio'].objects.link(RIGL)
for k in ('Key', 'Fill', 'Rim'):
    bpy.data.objects[k].parent = RIGL
TRIS = sum(STATS.values())
DRAWN = TRIS + sum(sum(len(p.vertices) - 2 for p in o.data.polygons) for o in bpy.data.collections['Fur shells'].objects)
bpy.context.scene['tip_triangles'] = TRIS
bpy.context.scene['tip_triangles_with_shells'] = DRAWN
print(f'triangles {TRIS}, drawn with shells {DRAWN}, built in {time.time() - T0:.1f}s')
print({k: v for k, v in sorted(STATS.items(), key=lambda q: -q[1])[:14]}, flush=True)

if ENV('TIP_BLACK'):
    k = N('Silhouette')
    k.set(Base_Color=(0, 0, 0, 1), Specular_IOR_Level=0.)
    for ob in PARTS.values():
        if not ob.name.endswith('_fur'):
            ob.data.materials[0] = k.m
        else:
            ob.hide_render = True
if ENV('TIP_GLTF'):                                       # export check: skin and morphs, without shells
    bpy.ops.object.select_all(action='DESELECT')
    RIG.select_set(True)
    for ob in bpy.data.collections['Tip'].objects:
        ob.select_set(True)
    bpy.ops.export_scene.gltf(filepath=ENV('TIP_GLTF'), use_selection=True, export_attributes=True)
if SHOT:
    res = int(ENV('TIP_RES', 600))
    out = ENV('TIP_OUT', os.path.join(tempfile.gettempdir(), 'tip.png'))
    if SHOT == 'notchsheet':
        save(out, notch_sheet(2))
    else:
        P = [shoot(s, res, res) for s in SHOT.split(',')]
        save(out, np.concatenate([over(fog(p.shape[1], p.shape[0]), p) for p in P], 1))
else:
    bpy.context.scene.frame_set(1)
    camera(*SHOTS['hero'][1:6])
    bpy.context.preferences.filepaths.save_version = 0      # this session only: no .blend1
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, 'tip.blend'), compress=True)
    save(os.path.join(HERE, 'hero.png'), over(fog(1600, 1600), shoot('hero', 1600, 1600)))
    for sheet, names in (('poses', ('listening', 'gliding', 'asking')), ('turn', ('front', 'side', 'back'))):
        save(os.path.join(HERE, sheet + '.png'), np.concatenate([over(fog(800, 800), shoot(s, 800, 800)) for s in names], 1))
    save(os.path.join(HERE, 'notch.png'), notch_sheet())
