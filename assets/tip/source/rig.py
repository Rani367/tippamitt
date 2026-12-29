"""Tip in his bind pose: every part with its weights and shape keys, the skeleton, and the skinning used for checks.

The same numbers go into the glTF file and into Blender, so what is checked here is what the app draws.
"""
from dataclasses import dataclass, field
from shapes import *

HEAD = xf(np.eye(3), (0, -.05, 1.285))
TAIL_ROOT, TAIL_NODES = A(0, .24, .15), 10
TAIL_DIR = xf(rot('X', -42), TAIL_ROOT)                        # the straight tail leans back in the bind pose
JAW = A(0, -.12, -.20)
FINGERS = (.17, .36)                                            # where the mitt bends, along the hand
THUMB_ROOT = A(.10, 0, .17)
SIDES = ((1, 'L'), (-1, 'R'))
MITT_SCALE = .97

# Shape keys, as changes to the neutral face
KEYS = {
    'blink': dict(lid=(-30, -30), low=(-28, -28), tilt=(0, 0), lash=SHUT + .035),
    'half': dict(lid=(24, 24), tilt=(2, 2)),
    'happy': dict(lid=(-16, -16), low=(-14, -14), arc=(26, 26), tilt=(0, 0), lash=SHUT + .035),
    'wide': dict(lid=(67, 67), low=(-67, -67)),
    'browUp': dict(brow=(1.5, 1.5)),
    'worry': dict(btilt=(1., 1.), tilt=(-14, -14)),              # the outer ends of brow and lid go down: sorry, never cross
    'grin': dict(smile=1.35, mw=.130),
    'open': dict(open=.105, mw=.125, smile=1.3),
    'oh': dict(open=.070, mw=.052, smile=-.25),
    'sad': dict(smile=-.75, mw=.088),
}

SHUT_KEYS = ('blink', 'happy')

@dataclass
class Part:
    name: str
    layer: str                                                  # 'fur' or 'solid'
    m: M
    weights: dict                                               # joint -> weight per vertex
    keys: dict = field(default_factory=dict)                    # key -> change per vertex
    uv: tuple = None                                            # corner coordinates for quads and triangles
    lod: str = 'all'                                            # 'all', 'full' or 'light'

def joints():
    """name -> (parent, bind matrix in Tip's space). Only the eyes have a turn and a size."""
    T = lambda p: xf(np.eye(3), p); E = EYES; h = lambda p: T(ap(HEAD, A(*p)))
    out = {'root': (None, np.eye(4)), 'pelvis': ('root', T((0, 0, .08))), 'chest': ('pelvis', T((0, 0, .45))), 'head': ('chest', T((0, -.05, .90))),
           'jaw': ('head', h(JAW)), 'tuft': ('head', h((.02, -.05, .50)))}
    for i in range(TAIL_NODES): out[f'tail.{i}'] = (f'tail.{i - 1}' if i else 'pelvis', T(ap(TAIL_DIR, A(0, 0, TAIL_LENGTH * i / (TAIL_NODES - 1)))))
    for (s, k), F in zip(SIDES, E):
        f = A(s, 1, 1); hand = bind_hand(s)
        X = HEAD @ F @ np.diag([*ES, 1]); out['lid.' + k] = ('head', X); out['eye.' + k] = ('lid.' + k, X)
        out['ear.' + k] = ('head', h(A(s * .40, .045, .34)))
        out['armU.' + k] = ('chest', T(J['sh'] * f)); out['armF.' + k] = ('armU.' + k, T(J['el'] * f)); out['cuff.' + k] = ('armF.' + k, hand_xf(J['wr'] * f, (J['wr'] - J['el']) * f, (0, -.4, -1)))
        out['hand.' + k] = ('armF.' + k, hand)
        out['fingers1.' + k] = ('hand.' + k, hand @ T((0, 0, FINGERS[0]))); out['fingers2.' + k] = ('fingers1.' + k, hand @ T((0, 0, FINGERS[1])))
        out['thumb.' + k] = ('hand.' + k, hand @ T(THUMB_ROOT * A(-s, 1, 1)))
        out['leg.' + k] = ('pelvis', T(J['hip'] * f)); out['foot.' + k] = ('leg.' + k, xf(rot('Z', 20 * s), J['an'] * f + A(0, 0, .008)))
        for n, p in web_nodes(s).items(): out[f'web{n}.{k}'] = ('pelvis', T(p))
    return out

def bind_hand(s):
    f = A(s, 1, 1); return hand_xf(J['wr'] * f, (J['wr'] - J['el']) * f, (0, -.4, -1))

def web_nodes(s):
    """Middle of the skin, and the arm end, middle and leg end of its free edge."""
    f = A(s, 1, 1); P, U, W = bind_patch(s); nu, nv = U.shape; i, j = nu // 2, nv // 2
    return {'C': P[i, j], 'A': P[0, -1], 'M': P[i, -1], 'L': P[-1, -1]}

def bind_patch(s):
    m, u, v = membrane(s); nu, nv = 13, 9; g = (m.V[:nu * nv] + m.V[nu * nv:]) / 2
    return g.reshape(nu, nv, 3), u[:nu * nv].reshape(nu, nv), v[:nu * nv].reshape(nu, nv)

def jaw_weight(p):
    """p in head space. Everything below the upper lip follows the jaw a little."""
    return .9 * sstep(MZ - .012, MZ - .10, p[:, 2]) * sstep(-.02, -.30, p[:, 1])

def head_weights(p):
    w = jaw_weight(p); return {'head': 1 - w, 'jaw': w}

def face_space(X, m):
    """Fur made in eye space combs in world units, so its direction is taken out of the eye's size."""
    m.at['comb'] = m.at['comb'] / ES; return m

def parts():
    out = []; E = EYES; face = lambda c: {**NEUTRAL, **c}
    H = lambda m: placed(m, HEAD)
    mouth_keys = [k for k, c in KEYS.items() if 'smile' in c]
    # body
    b = build_body(); W = b.at.pop('_W'); out.append(Part('body', 'fur', b, {n: W[:, i] for i, n in enumerate(BONES)}, uv=box_uv(b, STRAND)))
    # head, twice: the light one is for small sizes
    for lod, grid in (('full', 23), ('light', 13)):
        m = head_mesh(NEUTRAL, grid); hw = head_weights(m.at['rest']); closed, m.at['normal'] = closed_skin(m)
        out.append(Part('head ' + lod, 'fur', H(m), hw, {**{k: closed - m.V for k in SHUT_KEYS}, **{k: head_mesh(face(KEYS[k]), grid).V - m.V for k in mouth_keys}}, uv=box_uv(M(m.at['rest'], m.Q), STRAND), lod=lod))
    t = tuft_mesh(); out.append(Part('tuft', 'fur', H(t), {'tuft': 1.}, uv=box_uv(t, STRAND)))
    names = ('mouth line', 'mouth', 'tongue', 'teeth'); base = mouth_meshes(NEUTRAL); keyed = {k: mouth_meshes(face(KEYS[k])) for k in mouth_keys}
    for i, n in enumerate(names):
        m = base[i]; m.at.clear(); w = head_weights(m.V) if n in ('mouth line', 'mouth') else ({'jaw': .8, 'head': .2} if n == 'tongue' else {'head': 1.})
        out.append(Part(n, 'solid', H(m), w, {k: v[i].V - m.V for k, v in keyed.items()}))
    out.append(Part('nose', 'solid', H(nose_mesh()), {'head': 1.}))
    for i, (s, k) in enumerate(SIDES):
        out.append(Part('eye.' + k, 'solid', eyeball((0, 0)), {'eye.' + k: 1.}))
        out.append(Part('glint.' + k, 'solid', join([cap_disc(-20 - 4 * s, 26, .30, .27, 1.03, 20, (.0, 1.)), cap_disc(18 - 8 * s, -17, .105, .095, 1.03, 12, (.0, 1.))]), {'lid.' + k: 1.}))
        for up, nm, wn in ((1, 'lid', 'lid'), (0, 'lowlid', 'low')):
            make = lambda e: lid(e[wn][i], e['tilt'][i], e['arc'][i], up, s, e.get('lash', 1.075) if up else 1.075)
            l, edge = make(NEUTRAL); kl = {n: make(face(c)) for n, c in KEYS.items() if 'tilt' in c or 'lid' in c}
            fl = .006 * sstep(.0, .30, np.repeat(np.linspace(0, 1, 8) - .125, 19)) if up else np.zeros(len(l.V))
            furry(l, CREAM, fl, (0, -.1, -.5 if up else .4), cream=np.full(len(l.V), 1.)); face_space(None, l)
            out.append(Part(f'{nm}.{k}', 'fur', l, {'lid.' + k: 1.}, {n: v[0].V - l.V for n, v in kl.items()}, uv=box_uv(l, STRAND * .18)))
            out.append(Part(f'{nm} line.{k}', 'solid', edge, {'lid.' + k: 1.}, {n: v[1].V - edge.V for n, v in kl.items()}))
        rim = rim_mesh(E[i], 32); under = (E[i][:3, 3] - rim.V) * .3; out.append(Part('rim.' + k, 'solid', H(rim), {'head': 1.}, {n: under for n in SHUT_KEYS}))
        br = brow_mesh(s, 0, 0); out.append(Part('brow.' + k, 'fur', H(br), {'head': 1.}, {n: brow_mesh(s, face(KEYS[n])['brow'][i], face(KEYS[n])['btilt'][i]).V - br.V for n in ('browUp', 'worry')}, uv=box_uv(br, STRAND)))
        X = xf(rot('Y', s * 24) @ rot('Z', s * 16) @ rot('X', -6), A(s * .455, .045, .455)); e = ear_mesh(s); out.append(Part('ear.' + k, 'fur', placed(e, HEAD @ X), {'ear.' + k: 1.}, uv=box_uv(e, STRAND)))
        # hands
        m = build_mitt(); uv = mitt_uv(m); x, y, z = m.V.T
        th = sstep(.05, .24, x - .25 * np.maximum(z - .28, 0)) * (1 - sstep(.40, .50, z)) * sstep(.06, .16, z)
        f2 = sstep(FINGERS[1] - .09, FINGERS[1] + .09, z); f1 = sstep(FINGERS[0] - .09, FINGERS[0] + .09, z) - f2
        m.at['base'] = MITT + (lin('#FFBC9F') - MITT) * (m.at['palm'] > 0)[:, None]
        if s > 0:
            uv = tuple(c[:, ::-1] * A(-1, 1) for c in uv); m = m.mirror()
        X = bind_hand(s) @ np.diag([MITT_SCALE] * 3 + [1])
        out.append(Part('mitt.' + k, 'solid', placed(m, X), {'thumb.' + k: th, 'fingers1.' + k: f1 * (1 - th), 'fingers2.' + k: f2 * (1 - th), 'hand.' + k: (1 - f1 - f2) * (1 - th)}, uv=uv))
        c = cuff_mesh(); a = np.arctan2(c.V[:, 1], c.V[:, 0]) / (2 * math.pi) * 3; cuv = np.stack([a, c.V[:, 2] / .25], -1)
        c.at['base'] = np.broadcast_to(CREAM, c.V.shape).copy(); out.append(Part('cuff.' + k, 'solid', placed(c, X), {'cuff.' + k: 1.}, uv=(unwrap(cuv[c.Q], 3), unwrap(cuv[c.T], 3))))
        ft = foot_mesh(); out.append(Part('foot.' + k, 'fur', placed(ft, xf(rot('Z', 20 * s) * 1.12, J['an'] * A(s, 1, 1) + A(0, 0, .008))), {'foot.' + k: 1.}, uv=box_uv(ft, STRAND * 1.12)))
        # the skin hangs on a net of 3 x 3 nodes
        g, u, v = membrane(s); hat = lambda t: (np.clip(1 - 2 * t, 0, 1), 1 - np.abs(2 * t - 1), np.clip(2 * t - 1, 0, 1))
        (a0, a1, a2), (o0, o1, o2) = hat(u), hat(v)
        out.append(Part('membrane.' + k, 'fur', g, {'chest': a0 * o0, 'pelvis': (a1 + a2) * o0, 'armU.' + k: a0 * o1, 'webC.' + k: a1 * o1, 'leg.' + k: a2 * o1, 'webA.' + k: a0 * o2, 'webM.' + k: a1 * o2, 'webL.' + k: a2 * o2}, uv=grid_uv(g, u, v)))
    tail, tuv = tail_mesh(); t = np.clip(tail.V[:, 2] / TAIL_LENGTH, 0, 1) * (TAIL_NODES - 1)
    uv = (tuv(tail.Q) * STRAND, tuv(tail.T) * STRAND)
    spline3 = lambda d: np.where(d < .5, .75 - d * d, np.where(d < 1.5, .5 * (1.5 - d) ** 2, 0))
    tw = np.stack([spline3(np.abs(t - i)) for i in range(TAIL_NODES)], 1); tw /= tw.sum(1, keepdims=True)
    out.append(Part('tail', 'fur', placed(tail, TAIL_DIR), {f'tail.{i}': tw[:, i] for i in range(TAIL_NODES)}, uv=uv))
    return out

STRAND = 105 / 26                                              # tiles of 26 strands, 105 strands to a unit

def grid_uv(m, u, v):
    uv = np.stack([v * .62, u * .62 + (np.arange(len(u)) >= len(u) // 2) * .3], -1) * STRAND; return uv[m.Q], uv[m.T]

def placed(m, X):
    m = m.copy(ap(X, m.V))
    if 'comb' in m.at: m.at['comb'] = m.at['comb'] @ unit(X[:3, :3].T)
    return m

# ------------------------------------------------------------------ skinning, as in the vertex shader
def pose_part(p, S, keys):
    """S: joint -> skin matrix. keys: key -> (left, right) weight."""
    V = p.m.V.copy(); left = np.ones(len(V), bool) if p.name.endswith('.L') else np.zeros(len(V), bool) if p.name.endswith('.R') else V[:, 0] > 0
    for k, d in p.keys.items():
        w = np.where(left, *keys.get(k, (0, 0)))[:, None]; V += w * d
    if p.name.startswith(('lid', 'lowlid')) and 'line' not in p.name:                    # a lid slides over the eye, it does not cut through it
        r = np.linalg.norm(p.m.V, axis=1, keepdims=True); V = V / np.linalg.norm(V, axis=1, keepdims=True) * r
    out = np.zeros_like(V); comb = np.zeros_like(V); total = 0
    for j, w in p.weights.items():
        w = np.broadcast_to(w, len(V))[:, None]; out += w * ap(S[j], V); total = total + w
        if 'comb' in p.m.at: comb += w * (p.m.at['comb'] @ S[j][:3, :3].T)
    m = p.m.copy(out / total)
    if 'comb' in m.at: m.at['comb'] = comb / total
    return m

def bind_skin(J_):
    """Skin matrices that leave everything where it was made."""
    return {n: (X if n.startswith(('eye', 'lid')) else np.eye(4)) for n, (_, X) in J_.items()}
