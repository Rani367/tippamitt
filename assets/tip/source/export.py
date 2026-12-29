"""Pictures the native side needs, from the same model: the pointer, the menu bar poses and the app icon."""
import json, math, os, subprocess, tempfile
import bpy
import numpy as np
import look, rig, scene
from shapes import *

# ------------------------------------------------------------------ pictures as arrays, rows from the top, straight alpha
def picture(cam, coll_of, side, view, samples=48):
    coll = look.new_coll('export'); coll_of(coll); bpy.data.objects['floor'].hide_render = True; path = os.path.join(tempfile.gettempdir(), f'tip-export-{os.getpid()}.png')
    look.aim(cam, *view); look.render(path, side, side, samples); a = look.load(path); os.remove(path); look.drop(coll); return a

def smaller(a, k):
    """Averages whole blocks with their alpha, so that edges keep their colour."""
    p = np.dstack([a[..., :3] * a[..., 3:], a[..., 3]]); p = look.shrink(p, k); return np.dstack([p[..., :3] / np.maximum(p[..., 3:], 1e-4), p[..., 3]])

def blur(a, r):
    k = np.exp(-np.linspace(-2.2, 2.2, 2 * r + 1) ** 2 / 2); k /= k.sum(); a = np.apply_along_axis(np.convolve, 0, a, k, 'same'); return np.apply_along_axis(np.convolve, 1, a, k, 'same')

def grown(mask, r):
    """The mask, r pixels fatter, with a soft edge."""
    y, x = np.mgrid[-r:r + 1, -r:r + 1]; out = mask.copy(); h, w = mask.shape
    for dy, dx in zip(y.ravel(), x.ravel()):
        if (r - 1.5) ** 2 <= dx * dx + dy * dy <= r * r:
            s = np.zeros_like(mask); s[max(0, dy):h + min(0, dy), max(0, dx):w + min(0, dx)] = mask[max(0, -dy):h + min(0, -dy), max(0, -dx):w + min(0, -dx)]; out = np.maximum(out, s)
    return out

def stack(*layers):
    """Bottom to top."""
    out = np.zeros_like(layers[0])
    for l in layers:
        a = l[..., 3:] + out[..., 3:] * (1 - l[..., 3:]); out = np.dstack([(l[..., :3] * l[..., 3:] + out[..., :3] * out[..., 3:] * (1 - l[..., 3:])) / np.maximum(a, 1e-5), a])
    return out

def flat(colour, alpha): return np.dstack([np.broadcast_to(np.array([int(colour[i:i + 2], 16) / 255 for i in (1, 3, 5)]), (*alpha.shape, 3)), alpha])

# ------------------------------------------------------------------ the mitt as pointer
POINT = 64                                                     # points, square

def mitt(coll, parts, curl):
    hand = hand_xf((0, 0, 0), (-.34, -.10, 1.), (-.06, 1., .1)); names = [n for n in rig.joints() if n.endswith('.R')]; J_ = rig.joints(); B = rig.bind_hand(-1); X = hand @ np.linalg.inv(B); S = {n: X for n in names}
    about = lambda n, R: J_[n][1] @ xf(R) @ np.linalg.inv(J_[n][1])
    S['fingers1.R'] = X @ about('fingers1.R', rot('X', curl / 2)); S['fingers2.R'] = S['fingers1.R'] @ about('fingers2.R', rot('X', curl / 2)); S['thumb.R'] = X @ about('thumb.R', rot('Y', -6))
    scene.show(coll, parts, dict(joints={n: m[:3].ravel() for n, m in S.items()}, keys={}, prop=None, size=1), only=lambda n: n in ('mitt.R', 'cuff.R'))

def pointer(cam, parts, folder):
    os.makedirs(folder, exist_ok=True); over = 24; side = POINT * over // 2; hot = None
    for name, curl in (('mitt', 6), ('mitt-pat', 64)):
        a = picture(cam, lambda c: mitt(c, parts, curl), side, (0, 4, (-.02, 0, .27), .94)); a = np.repeat(np.repeat(a, 2, 0), 2, 1); alpha = a[..., 3]
        rim = blur(grown(alpha[::4, ::4], 8), 2); rim = np.repeat(np.repeat(rim, 4, 0), 4, 1)          # a light edge, so the mitt shows on any window
        shade = np.repeat(np.repeat(blur(np.roll(rim[::8, ::8], (5, 1), (0, 1)), 8), 8, 0), 8, 1) * .32
        whole = stack(flat('#1C2233', shade), flat('#FFFFFF', np.clip(rim * 1.15, 0, 1)), a)
        for k in (1, 2, 3): look.save(os.path.join(folder, name + ('' if k == 1 else f'@{k}x') + '.png'), smaller(whole, over // k))
        if hot is None:
            y, x = np.nonzero(rim > .5); top = y < y.min() + over * 2; hot = [round(float(x[top].mean()) / over, 1), round(float(y.min()) / over + 1.5, 1)]
    json.dump(dict(size=[POINT, POINT], hotSpot=hot, unit='points from the top left', files={'point': 'mitt', 'pat': 'mitt-pat'}, note='Both pictures share the hot spot. Show mitt-pat for the moment of the click.'), open(os.path.join(folder, 'pointer.json'), 'w'), indent=2)
    return hot

# ------------------------------------------------------------------ one-colour poses for the menu bar
def outline(mask, tidy):
    """Closed curves around everything above one half, as SVG path data in a box of 36."""
    h, w = mask.shape; m = np.pad(mask, 1); H, W = m.shape; edges = {}
    P = lambda a, b: tuple(np.round(np.add(a, np.subtract(b, a) * (.5 - m[a]) / (m[b] - m[a])), 4))
    for y, x in np.argwhere((np.maximum.reduce([m[:-1, :-1], m[1:, :-1], m[:-1, 1:], m[1:, 1:]]) > .5) & (np.minimum.reduce([m[:-1, :-1], m[1:, :-1], m[:-1, 1:], m[1:, 1:]]) <= .5)):
        c = [(y, x), (y, x + 1), (y + 1, x + 1), (y + 1, x)]; on = [m[p] > .5 for p in c]
        out = [P(c[i], c[(i + 1) % 4]) for i in range(4) if on[i] and not on[(i + 1) % 4]]; back = [P(c[i], c[(i + 1) % 4]) for i in range(4) if not on[i] and on[(i + 1) % 4]]
        for a, b in zip(back, out): edges[a] = b
    path = ''
    while edges:
        start, at = edges.popitem(); loop = [start]
        while at != start and at in edges: loop.append(at); at = edges.pop(at)
        L = (np.array(loop) - 1)[:, ::-1] * 36 / w
        area = abs(np.sum(L[:, 0] * np.roll(L[:, 1], -1) - L[:, 1] * np.roll(L[:, 0], -1))) / 2
        if area < .7: continue                                 # crumbs
        C = np.vstack([L, L[:1]]); run = np.r_[0, np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1))]; n = max(6, int(run[-1] / tidy)); u = np.linspace(0, run[-1], n, endpoint=False)
        Q = np.stack([np.interp(u, run, C[:, i]) for i in (0, 1)], -1); f = lambda p: f'{p[0]:.2f} {p[1]:.2f}'; path += 'M' + f(Q[0])
        for i in range(n):
            a, b, c, d = Q[i - 1], Q[i], Q[(i + 1) % n], Q[(i + 2) % n]; path += f'C{f(b + (c - a) / 6)} {f(c - (d - b) / 6)} {f(c)}'
        path += 'Z'
    return path

TRAY = {'perched': ('perched', (14, 5, (.02, 0, 1.10), 2.12), 'Tip looks over the edge of the hollow, both mitts on the rim.', ('head', 'ear', 'tuft', 'mitt', 'cuff')),
        'listening': ('cupping', (14, 5, (.14, 0, 1.30), 1.78), 'Head tilted, one mitt cupped to an ear.', ('head', 'ear', 'tuft', 'mitt.L', 'cuff.L')),
        'gliding': ('gliding', (13, 5, (0, 0, .80), 2.70), 'Arms and legs out, the skin between them open.', ('head', 'ear', 'tuft', 'mitt', 'cuff', 'body', 'foot', 'tail', 'membrane')),
        'mitts-up': ('mitts-up', (14, 5, (.02, 0, 1.27), 2.56), 'Both mitts up, palms out. Tip is waiting for the person.', ('head', 'ear', 'tuft', 'mitt', 'cuff'))}

def tray(cam, parts, poses, folder):
    os.makedirs(folder, exist_ok=True); N = 288
    for name, (pose, view, words, wanted) in TRAY.items():
        def mask(*starts):
            only = lambda n: n.startswith(starts) and 'line' not in n
            p = {**poses[pose], 'prop': None}; return blur(picture(cam, lambda c: scene.show(c, bare(parts), p, only=only), N, view, 8)[..., 3], 4)
        hands = tuple(w for w in wanted if w.startswith(('mitt', 'cuff'))); rest = tuple(w for w in wanted if w not in hands); H, B, E = mask(*hands), mask(*rest), mask('eye')
        cut = lambda under, over: np.maximum(np.clip(under - grown((over > .5).astype(float), 11), 0, 1), over)
        if name == 'gliding': a = np.maximum(cut(B, mask('head', 'ear', 'tuft')), H)
        else: a = np.clip(cut(B, H) - np.where(H > .5, 0, blur(E, 2)), 0, 1)
        a = blur(a, 3); d = outline(a, .75)
        open(os.path.join(folder, name + '.svg'), 'w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">\n  <!-- {words} Traced from the model. -->\n  <path fill-rule="evenodd" d="{d}"/>\n</svg>\n')
        big = picture_of(a); [look.save(os.path.join(folder, f'{name}{s}.png'), np.dstack([np.zeros((*x.shape, 3)), x])) for s, x in (('', look.shrink(big[..., None], 16)[..., 0]), ('@2x', look.shrink(big[..., None], 8)[..., 0]))]

def picture_of(a): return np.clip((a - .5) * 6 + .5, 0, 1)

def bare(parts):
    """Without fur, for clean outlines."""
    out = []
    for p in parts:
        m = p.m.copy()
        if 'flen' in m.at: m.at['flen'] = m.at['flen'] * 0
        out.append(rig.Part(p.name, p.layer, m, p.weights, p.keys, p.uv, p.lod))
    return out

# ------------------------------------------------------------------ app icon
def icon(cam, parts, poses, folder):
    """Tip leaning out of the hollow, which hangs from the top edge as it does from the notch."""
    N, W = 2048, 1648; view = (14, 5, (.02, 0, 1.13), 2.62); p = {**poses['icon'], 'prop': None}; tip = picture(cam, lambda c: scene.show(c, parts, p), N, view, 96)
    hands = picture(cam, lambda c: scene.show(c, parts, p, only=lambda n: n.startswith(('mitt', 'cuff'))), N, view, 96)
    y, x = (np.mgrid[0:N, 0:N] + .5 - N / 2) / (W / 2); tile = np.clip((1 - (np.abs(x) ** 5 + np.abs(y) ** 5) ** .2) * W / 2 + .5, 0, 1)
    r, half, rim = .36, .80, .375; qx, qy = np.abs(x) - half + r, y - rim + r; hollow = np.clip((r - np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) - np.minimum(np.maximum(qx, qy), 0)) * W / 2 + .5, 0, 1) * tile
    small = lambda a, k: np.repeat(np.repeat(a, k, 0), k, 1); shade = small(blur(np.roll(hands[::8, ::8, 3], (5, 0), (0, 1)), 7), 8) * .34 * tile * (1 - hollow); drop = small(blur(np.roll(tile[::8, ::8], (3, 0), (0, 1)), 5), 8) * .30
    inside = tip.copy(); inside[..., 3] *= hollow
    whole = stack(flat('#0C101C', drop), flat('#DCE5EF', tile), flat('#000000', hollow), inside, flat('#1C2233', shade), hands); os.makedirs(folder, exist_ok=True)
    sizes = {s: smaller(whole, N // s) for s in (1024, 512, 256, 128, 64, 32, 16)}; look.save(os.path.join(folder, 'icon-1024.png'), sizes[1024])
    with tempfile.TemporaryDirectory() as tmp:
        kit = os.path.join(tmp, 'icon.iconset'); os.makedirs(kit)
        for s in (16, 32, 128, 256, 512): look.save(os.path.join(kit, f'icon_{s}x{s}.png'), sizes[s]); look.save(os.path.join(kit, f'icon_{s}x{s}@2x.png'), sizes[s * 2])
        subprocess.run(['iconutil', '-c', 'icns', kit, '-o', os.path.join(folder, 'icon.icns')], check=True)
    look.save(os.path.join(folder, 'icon.png'), sizes[512])

def everything(poses, folder):
    look.materials(); cam = look.stage(); parts = rig.parts(); folder = os.path.normpath(folder)
    print('HOT SPOT', pointer(cam, parts, os.path.join(folder, 'pointer'))); tray(cam, parts, poses, os.path.join(folder, 'tray')); icon(cam, parts, poses, os.path.join(folder, 'icon'))
