"""Pictures made from numbers. Row 0 is the bottom, as in Blender."""
import math
import numpy as np
from shapes import rng, sstep, unit

def strands(N=256, cells=26):
    """Tiling cells. R: distance to the strand's middle, G: its colour jitter, B: its length, A: soft clumps."""
    r = np.random.default_rng(3); g = (np.arange(cells) + .5) / cells; c = np.stack(np.meshgrid(g, g), -1).reshape(-1, 2) + r.uniform(-.42, .42, (cells * cells, 2)) / cells
    jit, length = r.uniform(size=len(c)), r.uniform(size=len(c)); y, x = (np.mgrid[0:N, 0:N] + .5) / N; best = np.full((N, N), 9.); who = np.zeros((N, N), int)
    for i, (cx, cy) in enumerate(c):
        dx = np.abs(x - cx); dy = np.abs(y - cy); d = np.hypot(np.minimum(dx, 1 - dx), np.minimum(dy, 1 - dy)); m = d < best; best[m] = d[m]; who[m] = i
    k = r.integers(-4, 5, (40, 2)); ph = r.uniform(0, 6.28, 40); clump = sum(np.cos(2 * math.pi * (a * x + b * y) + p) / (1 + math.hypot(a, b)) for (a, b), p in zip(k, ph))
    clump = .5 + .5 * clump / np.abs(clump).max(); return np.stack([np.clip(best * cells, 0, 1), jit[who], length[who], clump], -1)

def knit(N=256):
    """Stocking stitch: normal in RG, height in B."""
    H = knit_height(N * 2); H = H.reshape(N, 2, N, 2).mean((1, 3)); dx = (np.roll(H, -1, 1) - np.roll(H, 1, 1)) * N / 2; dy = (np.roll(H, -1, 0) - np.roll(H, 1, 0)) * N / 2
    n = unit(np.stack([-dx * .055, -dy * .055, np.ones_like(H)], -1)); return np.concatenate([n[..., :2] * .5 + .5, H[..., None]], -1)

def knit_height(N, cols=4, rows=4):
    y, x = np.mgrid[0:N, 0:N] / N; u = x * cols; H = np.zeros((N, N))
    for r in range(-1, rows + 2):
        for side in (-1, 1):
            cu = (u % 1) - .5 - side * .235; cv = y * rows - r - .5
            t = math.radians(24) * side; a = cu * math.cos(t) - cv * math.sin(t) * .8; b = cu * math.sin(t) + cv * math.cos(t)
            e = np.sqrt((a / .235) ** 2 + (b / .74) ** 2); ply = .06 * np.sin((b * 2.2 + a * 3.4 * side) * 2 * math.pi)
            H = np.maximum(H, np.sqrt(np.clip(1 - e ** 2, 0, 1)) * (.94 + ply))
    return H

def iris_pixels(N=512):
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
    col[:3, :3] = c3; return col
