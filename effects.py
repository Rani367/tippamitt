"""The small sounds of the app, from the same recordings as the band.

    python effects.py             every effect as wav and m4a, and effects.m4a with all of them in a row
    python effects.py sent wake   only these, without the sheet
    python effects.py check       measures the finished files

All of them happen in one place: the hollow, a very small wooden room. Tip wears knitted mittens, so nothing that he
touches has a hard edge: `mitten` takes the top off every tap. Notes come from d e f# a b, so that they fit any of the
music. Nothing is played through the speakers.
"""
import dataclasses
import functools
import pathlib
import subprocess
import sys

import numpy as np
import soundfile as sf
from scipy.signal import butter, oaconvolve, sosfilt

import band
from band import SR, amp, db, pitch_of, ramp

HERE = pathlib.Path(__file__).parent
OUT = HERE / "effects"

# The screen is small and near: everybody moves to the middle, and nobody is late.
for _name, _i in list(band.INST.items()):
    band.INST[_name] = dataclasses.replace(_i, pan=_i.pan * 0.3, human=0)

# Some tongues of the kalimba start flat and rise into their note, which matters when only the start is played.
# Two takes that waver are left out, and the others are helped by this many cents, by recorded key.
band.bank()["kalimba"]["zones"] = [z for z in band.bank()["kalimba"]["zones"] if z["key"] not in ("kalimba-0-71-2.npy", "kalimba-0-63-7.npy")]
HELP = {66: 6, 68: 7, 71: 8}

# ------------------------------------------------------------------------------------------- playing


class Take:
    """One effect while it is being played. Times are in seconds from its start, loudness in dB (0 is f, -15 is pp)."""

    LEAD = 0.5  # room for what begins before its beat, cut off again at the end

    def __init__(self, seconds, seed=1):
        self.seconds = seconds
        self.rng = np.random.default_rng(seed)
        self.dry = np.zeros((2, int((seconds + self.LEAD) * SR)))

    def add(self, y, at):
        a = int(round((at + self.LEAD) * SR))
        b = max(0, -a)
        n = min(y.shape[1] - b, self.dry.shape[1] - a - b)
        if n > 0:
            self.dry[:, a + b : a + b + n] += y[:, b : b + n]

    def player(self, name):
        return band.Player(name, self.seconds + self.LEAD, self.rng, tight=True)

    def note(self, at, name, pitch, level, until=None, damp=0.09, mitten=3200, take=0):
        """One struck or plucked note. until: when the hand comes back on it. take: which of several recordings."""
        p = self.player(name)
        q = pitch_of(pitch)
        if name == "kalimba":
            q += HELP.get(self.player(name).zone(q, level)["root"], 0) / 100
        for _ in range(take):
            p.zone(q, level)
        if at < 0.003:  # on the first beat everybody touches at once, instead of being loudest at once: no delay after a click
            twin = self.player(name)
            for _ in range(take):
                twin.zone(q, level)
            z = twin.zone(q, level)
            at += max(0.0, z["there"] / SR / 2 ** ((q - z["root"]) / 12) - 0.003)
        p.strike(at + self.LEAD, q, level, None if until is None else until + self.LEAD, damp)
        self.dry += cover(p.out, mitten)

    def wood(self, at, what, level, tune=None, shift=0, until=None, damp=0.03, mitten=2600, take=0):
        """Something small to tap. tune: the note that it should sound."""
        p = self.player("wood")
        for _ in range(take):
            p.zone(60, level, "wood/" + what)
        t = None if until is None else until + self.LEAD
        p.strike(at + self.LEAD, 60 + shift, level, t, damp, name="wood/" + what, tune=pitch_of(tune) if tune else None)
        self.dry += cover(p.out, mitten)

    def line(self, name, notes, loud, mitten=None):
        """Slurred notes: (start, end, pitch). loud: points of (time, dB)."""
        p = self.player(name)
        t, v = np.array(loud, float).T
        p.line([(a + self.LEAD, b + self.LEAD, pitch_of(q), 0, 0) for a, b, q in notes], lambda s: np.interp(s - self.LEAD, t, v))
        self.dry += cover(p.out, mitten)

    def say(self, name, at, tune, loud, open_, root=None):
        """Tip's voice: one breath of a clarinet or a flute that bends like speech, with a mitten in front of the bell.

        tune: points of (time, note number or name). loud: (time, dB). open_: (time, 0 covered .. 1 open)."""
        inst = band.INST[name]
        n = int((max(t for t, _ in loud) + 0.02) * SR)
        s = np.arange(n) / SR
        notes = curve(s, [(t, pitch_of(q) if isinstance(q, str) else q) for t, q in tune])
        level = curve(s, loud)
        p = self.player(name)
        z = p.zone(float(np.median(notes)) if root is None else pitch_of(root), float(level.max()))
        rate = 2 ** ((notes - z["root"]) / 12)
        first = z["entry"] if z["natural"] else z["there"]
        y = band.read(band.sound(z["key"]), first + np.concatenate([[0], np.cumsum(rate)[:-1]]))
        y = p.colour(y, z, np.clip(level, -20, 0))
        o = curve(s, open_)
        y = cover(y, 750) * (1 - o) * 1.25 + cover(y, 3800) * o
        y = y * amp(level + inst.level) * ramp(s / 0.012) * (1 - ramp((s - s[-1] + 0.03) / 0.03))
        self.add(np.stack([y[0] + y[1], y[0] - y[1]]), at)

    def air(self, at, seconds, what, level, shape, speed=1.0, centre=((0, 1000),), wide=1.0):
        """Breath and rustling: many short pieces of the noise of instruments, one over the other, and nothing else.

        shape: points of (time, dB). centre: (time, Hz) of the band that is let through. wide: its width in octaves."""
        n = int(seconds * SR)
        s = np.arange(n) / SR
        y = band_pass(grains(n, what, speed, self.rng), centre, wide)
        ref = np.sqrt((band.k_weight(y[0]) ** 2).mean() + 1e-12)
        self.add(y * band.REF / ref * amp(curve(s, shape) + level) * ramp(s / 0.01) * (1 - ramp((s - s[-1] + 0.03) / 0.03)), at)

    def done(self, loud, room=1.0, floor=-62):
        """In the hollow, trimmed to its first sound, at its loudness."""
        x = hollow(self.dry, room)
        x = sosfilt(butter(2, 70 / (SR / 2), "high", output="sos"), x, axis=1)
        e = np.sqrt(np.maximum(band.smooth((x**2).sum(0), 0.001), 0))
        a = max(0, int(np.argmax(e > e.max() * amp(-34))) - int(0.0015 * SR))
        slow = band.smooth((x**2).sum(0), 0.02)
        live = np.flatnonzero(10 * np.log10(slow + 1e-14) > 10 * np.log10(slow.max()) + floor)
        b = min(x.shape[1], int(live[-1]) + int(0.03 * SR))
        b = max(b, a + int(0.5 * SR))
        x = np.pad(x, ((0, 0), (0, max(0, b - x.shape[1]))))[:, a:b]
        x[:, : int(0.001 * SR)] *= ramp(np.arange(int(0.001 * SR)) / (0.001 * SR))
        f = min(int(0.12 * SR), x.shape[1] // 3)
        x[:, -f:] *= 1 - ramp(np.arange(f) / f)
        x = x * amp(loud - loudest(x))
        return band.limit(x, -3.0)


def curve(s, points):
    """A smooth line through the points."""
    from scipy.interpolate import PchipInterpolator

    t, v = np.array(points, float).T
    if len(t) == 1:
        return np.full(len(s), v[0])
    return PchipInterpolator(t, v)(np.clip(s, t[0], t[-1]))


def cover(y, hz):
    """A mitten between the sound and the ear: the top falls away gently, 12 dB for each octave."""
    if not hz:
        return y
    return sosfilt(butter(1, hz / (SR / 2), output="sos"), sosfilt(butter(1, hz * 1.6 / (SR / 2), output="sos"), y, axis=-1), axis=-1)


def band_pass(y, centre, wide, size=1024, wrap=False):
    """Lets through a soft band that may move while it sounds."""
    h = size // 4
    w = np.sqrt(np.hanning(size + 1)[:-1])
    n = y.shape[1]
    x = np.concatenate([y[:, -size:], y, y[:, : 2 * size]], 1) if wrap else np.pad(y, ((0, 0), (size, 2 * size)))
    k = (x.shape[1] - size) // h
    at = (np.arange(k) * h + size / 2 - size) / SR
    t, hz = np.array(centre, float).T
    c = 2 ** np.interp(at, t, np.log2(hz))
    f = np.maximum(np.fft.rfftfreq(size, 1 / SR), 20)
    d = (np.log2(f)[None] - np.log2(c)[:, None]) / wide
    g = np.exp(-0.5 * d**2)
    out = np.zeros_like(x)
    for ch in range(2):
        fr = np.lib.stride_tricks.sliding_window_view(x[ch], size)[::h][:k] * w
        fr = np.fft.irfft(np.fft.rfft(fr, axis=1) * g, size, axis=1) * w / 2
        for j in range(4):  # every fourth frame does not touch the next
            fj = fr[j::4]
            out[ch, j * h : j * h + fj.size] += fj.ravel()
    return out[:, size : size + n]


@functools.lru_cache(32)
def breath(root):
    """The player's breath alone: a long flute note without its tones."""
    z = next(z for z in band.bank()["flute"]["zones"] if z["root"] == root)
    y = band.sound(z["key"])[0][z["sus"] + int(0.3 * SR) : z["rel"] - int(0.3 * SR)].astype(float)
    size, h = 4096, 1024
    w = np.sqrt(np.hanning(size + 1)[:-1])
    k = (len(y) - size) // h
    fr = np.fft.rfft(np.lib.stride_tricks.sliding_window_view(y, size)[::h][:k] * w, axis=1)
    f = np.fft.rfftfreq(size, 1 / SR)
    f0 = 440 * 2 ** ((root - 69) / 12)
    order = np.maximum(1, np.round(f / f0))
    off = abs(f - order * f0)
    keep = ramp((off - 40 - 0.006 * f) / 30)
    keep[f < f0 * 0.7] = 0
    fr = np.fft.irfft(fr * keep, size, axis=1) * w / 2
    out = np.zeros(len(y))
    for j in range(k):
        out[j * h : j * h + size] += fr[j]
    out = out[size:-2 * size]
    return (out / np.sqrt(band.smooth(out**2, 0.3) + 1e-14)).astype(np.float32)


def noise_of(what, rng):
    """A recording to cut a piece out of, and which part of it is noise."""
    if what == "breath":
        y = breath([60, 64, 69][rng.integers(3)])
        return y, 0, len(y)
    zones = band.bank()["wood/" + what]["zones"]
    z = zones[rng.integers(len(zones))]
    y = band.sound(z["key"])[0]
    return y, int(0.01 * SR), y.shape[0] - int(0.05 * SR)


def grains(n, what, speed, rng, wrap=False, long=0.22):
    """Noise that never repeats, laid from short pieces of recordings. Left and right have their own pieces."""
    what = what if isinstance(what, tuple) else (what,)
    out = np.zeros((2, n))
    for side in range(2):
        t = 0 if wrap else -long * SR
        while t < n:
            y, a, b = noise_of(what[rng.integers(len(what))], rng)
            v = speed * rng.uniform(0.85, 1.18)
            m = int(min(long * SR * rng.uniform(0.7, 1.3), (b - a) / v - 4))
            g = band.read(y, a + rng.uniform(0, max(1, b - a - m * v - 2)) + np.arange(m) * v)[0]
            g = g / (np.sqrt((g**2).mean()) + 1e-9) * np.sin(np.pi * (np.arange(m) + 0.5) / m)
            k = int(t)
            if wrap:
                np.add.at(out[side], (k + np.arange(m)) % n, g)
            else:
                i, j = max(0, -k), min(m, n - k)
                if j > i:
                    out[side, k + i : k + j] += g[i:j]
            t += m * rng.uniform(0.2, 0.34)
    mid = 0.8 * out + 0.45 * out[::-1]
    return mid


# ------------------------------------------------------------------------------------------- the place


@functools.lru_cache(1)
def walls():
    """A hollow tree: the first reflections of the band's room, and a tail that is gone in a third of a second."""
    t = np.arange(int(0.5 * SR)) / SR
    tail = band.hall_tail()[:, : len(t)] * 10 ** (-3 * t * (1 / 0.33 - 1 / 1.1)) * (1 - ramp((t - 0.4) / 0.1))
    return band.to_level(band.early(0.0, 0.05)), band.to_level(tail)


def hollow(x, room=1.0, wrap=False):
    if not room:
        return x
    first, tail = walls()
    mono = np.stack([0.7 * x[0] + 0.3 * x[1], 0.3 * x[0] + 0.7 * x[1]])
    out = x.copy()
    for c in range(2):
        for h, g in ((first[c], -13), (tail[c], -15.5)):
            y = oaconvolve(mono[c], h) * amp(g) * room
            n = x.shape[1]
            if wrap:
                y = np.pad(y, (0, -len(y) % n)).reshape(-1, n).sum(0)
            out[c] += y[:n]
    return out


def loudest(x):
    """The loudest 0.4 s in LUFS: what counts for a sound that is shorter than the ear's patience."""
    y = np.pad(x, ((0, 0), (int(0.4 * SR), int(0.4 * SR))))
    e = np.cumsum(sum(band.k_weight(c) ** 2 for c in y))
    n = int(0.4 * SR)
    return float(-0.691 + 10 * np.log10((e[n:] - e[:-n]).max() / n + 1e-12))


# ------------------------------------------------------------------------------------------- the effects

EFFECTS = {}


def effect(loud, *names, **how):
    """names: more than one for a sound with variations; the function gets the number."""

    def keep(f):
        for i, name in enumerate(names or [f.__name__.replace("_", "-")]):
            EFFECTS[name] = (f, i if names else None, loud, how)
        return f

    return keep


def six(name, count):
    return [f"{name}-{i + 1}" for i in range(count)]


# While he works -----------------------------------------------------------------------------------------------


@effect(-21.5)
def listening():
    """An ear goes up: d, a. It stays open, because a question follows."""
    t = Take(0.8)
    for at, low, high, v, end in ((0, "d4", "d5", -12, 0.09), (0.105, "a4", "a5", -9, 0.2)):
        t.note(at, "kalimba", high, v, until=end, damp=0.045)
        t.note(at, "marimba", low, v - 2, until=end, damp=0.045)
    return t


@effect(-25)
def heard():
    """A nod. The a of the ear comes home to d."""
    t = Take(0.9)
    t.note(0, "kalimba", "d5", -12, until=0.2, damp=0.09, mitten=2400)
    t.note(0, "marimba", "d4", -9, until=0.26, damp=0.1)
    t.wood(0, "drumsoft", -13, tune="d3", mitten=900)
    return t


@effect(-29.5)
def thinking():
    """Three notes that wonder, and an acorn that is turned over between two mittens."""
    t = Take(5.2, 3)
    for at, q, end in ((0, "a4", 1.3), (0.62, "b4", 1.9), (2.05, "e5", 3.5)):
        t.note(at, "marimba", q, -13, until=end, damp=0.3)
        t.note(at, "kalimba", q, -17, until=end, damp=0.3, mitten=2400)
        t.note(at, "harp", q, -21, until=end, damp=0.3, mitten=1800)
    for at in (1.02, 1.32, 2.9):
        t.air(at, 0.24, "beads", -23, ((0, -14), (0.1, 0), (0.24, -20)), 0.6, ((0, 1100), (0.24, 1700)), 0.6)
    return t


@effect(-29.5, *six("step", 6))
def step(i):
    """One pat of the mitten. Six of them, never quite the same."""
    t = Take(0.6, 10 + i)
    q = ["d5", "a4", "b4", "d5", "f#4", "a4"][i]
    t.note(0, "balafon", q, -13, until=0.05, damp=0.028, mitten=[1500, 1700, 1350, 1250, 1800, 1400][i], take=i % 2)
    t.wood([0, 0.004, 0, 0.006, 0.002, 0][i], "drumsoft", [-12, -10, -13, -11, -12, -10][i], shift=[0, 2, -2, 3, 1, -1][i], until=0.07, mitten=800, take=i // 2 % 2)
    return t


@effect(-23)
def heads_up():
    """Two seconds of breath: a, b, e. It leans on what comes next, which is `sent`, or a hand that stops it."""
    t = Take(2.6, 4)
    t.wood(0, "drumsoft", -19, tune="d3", until=0.08, mitten=900)
    t.note(0, "kalimba", "a4", -15, until=0.7, damp=0.3, mitten=2200)
    t.line("clarinet", [(0.06, 0.82, "a4"), (0.82, 1.42, "b4"), (1.42, 1.97, "e5")], [(0, -19), (0.4, -19), (0.8, -15.5), (1.4, -11), (1.85, -6), (2.0, -9)], 2600)
    t.note(1.42, "harp", "e4", -23, until=2.0, damp=0.1)
    t.note(0.82, "harp", "b4", -24, until=1.45, damp=0.1)
    t.air(0.0, 2.1, "breath", -17, ((0, -24), (1.0, -10), (1.75, 0), (1.98, -4), (2.1, -26)), 1.0, ((0, 700), (1.9, 2400)), 0.7)
    return t


@effect(-21.5)
def sent():
    """It is done: one clap in mittens, and the chord opens."""
    t = Take(1.9)
    t.wood(0, "drumsoft", -9, tune="d3", mitten=1300)
    for at, q, v in ((0, "d4", -8), (0.05, "a4", -9), (0.105, "d5", -9), (0.17, "f#5", -7.5)):
        t.note(at, "harp", q, v, until=0.75, damp=0.22, mitten=4200)
    t.note(0, "kalimba", "d5", -15, until=0.6, damp=0.2)
    t.note(0.17, "kalimba", "f#5", -12, until=0.7, damp=0.22)
    t.note(0, "marimba", "d4", -11, until=0.7, damp=0.2)
    return t


@effect(-20.5)
def needs_you():
    """The third in which people call each other by name: a, f#. Somebody stands at the door and waits."""
    t = Take(2.6)
    for at, low, q, high in ((0, "a3", "a4", "a5"), (0.34, "d4", "f#4", "f#5")):
        end = 0.33 if at == 0 else 1.25
        t.note(at, "harp", q, -6, until=end + 0.1, damp=0.22, mitten=4200)
        t.note(at, "marimba", low, -10, until=end + 0.1, damp=0.2)
        t.note(at, "kalimba", high, -17, until=end, damp=0.2)
        t.wood(at, "log", -15, tune="d3", until=at + 0.1, mitten=1200)
    t.line("clarinet", [(0.03, 0.34, "a4"), (0.34, 1.15, "f#4")], [(0, -19), (0.3, -14), (0.6, -12), (1.15, -21)], 2000)
    return t


@effect(-22.5)
def stopped():
    """A soft hand on the strings."""
    t = Take(0.8)
    for at, q in ((0, "a4"), (0.014, "f#4"), (0.03, "d4")):
        t.note(at, "harp", q, -8, until=0.115, damp=0.03, mitten=3000)
    t.wood(0.12, "drumsoftlow", -9, tune="a2", until=0.24, damp=0.05, mitten=700)
    t.wood(0.12, "drumsoft", -14, tune="d3", until=0.22, damp=0.05, mitten=1000)
    return t


@effect(-23)
def stuck():
    """The acorn slips out of the mittens, and somebody sighs. He does not blame anybody."""
    t = Take(2.2, 2)
    for at, v in ((0, -13), (0.15, -18), (0.235, -22)):
        t.note(at, "balafon", "a4", v, until=at + 0.05, damp=0.03, mitten=1800)
        t.wood(at, "drumsoft", v - 3, until=at + 0.07, mitten=800)
    t.line("viola", [(0.33, 0.82, "b3"), (0.82, 1.5, "a3")], [(0.3, -15), (0.7, -9), (1.0, -12), (1.5, -20)], 2600)
    t.line("clarinet", [(0.35, 0.82, "b4"), (0.82, 1.45, "a4")], [(0.3, -21), (0.7, -15), (1.0, -18), (1.45, -25)], 1800)
    t.note(0.84, "harp", "d3", -15, until=1.5, damp=0.2)
    return t


# Coming and going -----------------------------------------------------------------------------------------------


@effect(-24)
def waking():
    """He stretches: d, a, e, and the eyes are open on f#."""
    t = Take(2.6, 5)
    for at, q, v in ((0, "d4", -10), (0.2, "a4", -10), (0.38, "e5", -10)):
        t.note(at, "harp", q, v, until=1.2, damp=0.25, mitten=3600)
    t.note(0, "kalimba", "d4", -14, until=1.1, damp=0.25, mitten=2400)
    t.note(0.54, "kalimba", "f#5", -10, until=1.25, damp=0.25, mitten=2800)
    t.note(0.54, "marimba", "d5", -14, until=1.2, damp=0.25)
    t.air(0, 0.6, "breath", -23, ((0, -20), (0.42, 0), (0.6, -24)), 1.0, ((0, 800), (0.5, 2200)), 0.6)
    return t


@effect(-26.5)
def sleeping():
    """The same steps down, each a little later than the last, and one long breath out."""
    t = Take(3.8, 6)
    for at, q, v in ((0, "e5", -10), (0.3, "a4", -11.5), (0.72, "f#4", -13), (1.28, "d4", -15)):
        t.note(at, "kalimba", q, v, until=2.1, damp=0.4, mitten=2000)
        t.note(at, "harp", q, v - 6, until=2.1, damp=0.4, mitten=2000)
    t.note(1.28, "harp", "d3", -23, until=2.4, damp=0.4, mitten=2200)
    t.note(1.28, "marimba", "a3", -21, until=2.3, damp=0.4)
    t.air(1.35, 1.35, "breath", -22, ((0, -30), (0.3, 0), (1.35, -30)), 1.0, ((0, 1700), (1.35, 600)), 0.6)
    return t


@effect(-25)
def memory():
    """An acorn drops into the store, b, d, and a mitten pats it down."""
    t = Take(1.4, 7)
    t.wood(0, "log", -9, tune="d3", until=0.12, damp=0.05, mitten=1500)
    t.note(0, "balafon", "b4", -14, until=0.05, damp=0.03, mitten=2200)
    t.note(0.075, "kalimba", "b4", -13, until=0.17, damp=0.06, mitten=2600)
    t.note(0.165, "kalimba", "d5", -9, until=0.52, damp=0.12, mitten=2600)
    t.note(0.165, "marimba", "d4", -12, until=0.52, damp=0.12)
    t.wood(0.46, "drumsoft", -21, tune="d3", until=0.56, mitten=800)
    return t


# Things that are touched ------------------------------------------------------------------------------------------


@effect(-27.5)
def tick():
    """Two strokes of a pencil: a short one down, and a small bright one up."""
    t = Take(0.6, 8)
    t.air(0, 0.05, "beads", -14, ((0, -4), (0.015, 0), (0.05, -20)), 0.8, ((0, 2600), (0.05, 1700)), 0.5)
    t.note(0.055, "balafon", "a5", -11, until=0.1, damp=0.04, mitten=2600)
    t.note(0.055, "kalimba", "a5", -15, until=0.13, damp=0.05, mitten=2600)
    return t


@effect(-26.5)
def button():
    t = Take(0.6)
    t.note(0, "balafon", "d5", -9, until=0.045, damp=0.03, mitten=2300)
    t.wood(0, "drumsoft", -11, tune="d3", until=0.07, mitten=1100)
    return t


@effect(-27, "switch-on", "switch-off")
def switch(i):
    t = Take(0.6)
    for at, q in zip((0, 0.062), ("a4", "d5") if i == 0 else ("d5", "a4")):
        t.note(at, "balafon", q, -12 if at else -14, until=at + 0.045, damp=0.03, mitten=2100)
        t.wood(at, "drumsoft", -12 if at else -15, shift=0 if q == "a4" else 4, until=at + 0.05, mitten=1000)
    return t


# The tour ----------------------------------------------------------------------------------------------------------


@effect(-26, "page-up", "page-down")
def page(i):
    """Three steps on tiptoe, and the leaves he brushes past."""
    t = Take(1.3, 20 + i)
    for at, q, v in zip((0, 0.085, 0.18), ("d4", "f#4", "a4") if i == 0 else ("a4", "f#4", "d4"), (-12, -11, -9) if i == 0 else (-10, -11, -11)):
        t.note(at, "viola.pizz", q, v, until=at + 0.22, damp=0.08, mitten=2600)
        t.note(at, "marimba", q, v - 3, until=at + 0.2, damp=0.08)
    way = ((0, 1100), (0.4, 2600)) if i == 0 else ((0, 2600), (0.4, 1100))
    t.air(0, 0.42, ("shells", "beads"), -22, ((0, -14), (0.14, 0), (0.42, -26)), 0.55, way, 0.55)
    return t


@effect(-29, *six("paw", 4))
def paw(i):
    """A small foot on wood and moss."""
    t = Take(0.6, 30 + i)
    t.wood(0, "drumsoft", -9, shift=[2, 5, 3, 6][i], until=0.08, mitten=[900, 1100, 800, 1000][i], take=i % 2)
    t.note(0, "marimba", ["d4", "a4", "f#4", "b4"][i], -13, until=0.06, damp=0.04, mitten=1200)
    t.air(0.012, 0.1, "beads", -21, ((0, -12), (0.02, 0), (0.1, -22)), 0.6, ((0, 1500 + 150 * i),), 0.6)
    return t


@effect(-28.5, *six("bark", 6))
def bark(i):
    """A mitten takes hold of the bark: a short rub, and the hold."""
    t = Take(0.6, 40 + i)
    n = [0.075, 0.06, 0.09, 0.07, 0.085, 0.065][i]
    hz = [1500, 1900, 1300, 1700, 1400, 2000][i]
    t.air(0, n, ("beads", "shells"), -13, ((0, -8), (n * 0.35, 0), (n, -16)), 0.6, ((0, hz * 0.8), (n, hz * 1.3)), 0.5)
    t.wood(n * 0.75, "log", -12, shift=[7, 10, 5, 9, 12, 6][i], until=n + 0.05, damp=0.03, mitten=1100)
    t.wood(n * 0.75, "drumsoft", -14, shift=[3, 5, 1, 4, 6, 2][i], until=n + 0.05, mitten=900, take=i % 2)
    return t


@effect(-23.5)
def leap():
    """He pushes off, spreads the skin between wrist and ankle, and is gone after 1.25 s."""
    t = Take(1.8, 9)
    t.wood(0, "drumsoftlow", -11, tune="d3", until=0.12, mitten=900)
    t.wood(0, "log", -13, shift=5, until=0.1, mitten=1200)
    for k, (q, v) in enumerate((("d4", -20), ("a4", -18), ("d5", -17), ("f#5", -16), ("a5", -16))):
        t.note(0.05 + 0.068 * k, "harp", q, v, until=0.95, damp=0.2, mitten=3200)
    t.air(0.02, 1.3, ("breath", "drumhand", "breath"), -9, ((0, -24), (0.16, -8), (0.5, 0), (0.85, -7), (1.3, -38)), 0.8, ((0, 450), (0.55, 1500), (1.3, 2600)), 0.75)
    t.air(0.0, 0.35, ("shells", "beads"), -20, ((0, -6), (0.08, 0), (0.35, -24)), 0.55, ((0, 1800),), 0.6)
    return t


@effect(-22)
def landing():
    """Two feet in the hollow, the whole tree hums d, and a leaf settles."""
    t = Take(2.0, 11)
    t.wood(0, "drumsoftlow", -8, tune="d3", until=0.2, damp=0.06, mitten=900)
    t.wood(0, "log", -10, tune="d3", until=0.25, damp=0.08, mitten=1500)
    t.wood(0.045, "drumsoft", -14, mitten=900)
    for at, q, v in ((0.0, "d4", -10), (0.02, "a4", -11), (0.05, "f#5", -14)):
        t.note(at, "harp", q, v, until=0.7, damp=0.22, mitten=3200)
    t.note(0.0, "kalimba", "d5", -12, until=0.6, damp=0.2, mitten=2600)
    t.note(0, "marimba", "d4", -10, until=0.7, damp=0.2)
    t.air(0.05, 0.6, ("shells", "beads"), -21, ((0, -6), (0.07, 0), (0.28, -14), (0.36, -9), (0.6, -28)), 0.5, ((0, 2300), (0.6, 1300)), 0.6)
    return t


@effect(-29, *six("leaf", 3))
def leaf(i):
    """One leaf turns over on its way down."""
    t = Take(1.1, 50 + i)
    beats = [((0, 0), (0.17, -5), (0.36, -11)), ((0, -3), (0.12, 0), (0.33, -8)), ((0, 0), (0.22, -4))][i]
    for at, v in beats:
        n = 0.13 + 0.05 * t.rng.random()
        hz = 2300 * 2 ** (-at * 1.6) * t.rng.uniform(0.9, 1.1)
        t.air(at, n, ("shells", "beads"), -12 + v, ((0, -10), (n * 0.3, 0), (n, -20)), 0.5, ((0, hz), (n, hz * 0.7)), 0.45)
    return t


# Tip's own voice -----------------------------------------------------------------------------------------------------


@effect(-24)
def tip_hello():
    """Two syllables, the second one higher and longer, with a smile at the end."""
    t = Take(1.0, 60)
    t.say("clarinet", 0, ((0, "f#4"), (0.1, "a4"), (0.17, "a4"), (0.27, "e5"), (0.38, "f#5"), (0.6, "d5")),
          ((0, -9), (0.07, -6), (0.16, -17), (0.26, -6), (0.42, -5), (0.62, -28)),
          ((0, 0.1), (0.08, 0.6), (0.17, 0.0), (0.3, 0.9), (0.45, 0.6), (0.62, 0.1)), "a4")
    return t


@effect(-24.5)
def tip_curious():
    """Hm? Down a little, and up with the ears."""
    t = Take(1.0, 61)
    t.say("clarinet", 0, ((0, "b4"), (0.16, "a4"), (0.26, "b4"), (0.42, "e5"), (0.5, 76.6)),
          ((0, -10), (0.1, -7), (0.24, -8), (0.4, -6), (0.52, -28)),
          ((0, 0.05), (0.2, 0.1), (0.4, 0.75), (0.52, 0.9)), "a4")
    return t


@effect(-24)
def tip_pleased():
    """A laugh behind a mitten, on the flute: three little ones, and the last one sinks back."""
    t = Take(1.1, 62)
    t.say("flute", 0, ((0, "d5"), (0.09, "f#5"), (0.15, "e5"), (0.24, "a5"), (0.31, 79.5), (0.4, "a5"), (0.62, "f#5")),
          ((0, -11), (0.07, -7), (0.145, -19), (0.23, -6), (0.305, -18), (0.4, -6), (0.5, -9), (0.66, -30)),
          ((0, 0.2), (0.08, 0.8), (0.15, 0.1), (0.24, 1), (0.31, 0.2), (0.42, 0.9), (0.66, 0.1)), "e5")
    return t


@effect(-25.5)
def tip_sorry():
    """Oh. The head goes down, and the mitten closes."""
    t = Take(1.2, 63)
    t.say("clarinet", 0, ((0, "a4"), (0.1, "b4"), (0.3, "a4"), (0.45, "f#4"), (0.62, "f#4"), (0.8, "e4")),
          ((0, -11), (0.12, -7), (0.34, -10), (0.52, -10), (0.82, -30)),
          ((0, 0.2), (0.12, 0.7), (0.4, 0.3), (0.82, 0.0)), "a4")
    return t


@effect(-28.5)
def tip_asleep():
    """One breath in, one out, and a very small hum in the middle of it."""
    t = Take(3.4, 64)
    t.air(0, 0.95, "breath", -14, ((0, -12), (0.55, 0), (0.95, -26)), 1.0, ((0, 900), (0.9, 1900)), 0.55)
    t.air(1.06, 1.56, "breath", -14, ((0, -34), (0.28, 0), (1.5, -32)), 1.0, ((0, 1500), (1.5, 550)), 0.55)
    t.say("clarinet", 1.14, ((0, "f#4"), (0.3, "e4"), (1.0, "d4")), ((0, -20), (0.22, -14), (0.6, -17), (1.05, -34)), ((0, 0.25), (0.3, 0.2), (1.05, 0)), "f#4")
    return t


# The night -------------------------------------------------------------------------------------------------------------

NIGHT = 48.0


def night_forest():
    """Forty-eight seconds that close into a circle: air that comes and goes, single leaves, a branch that gives a
    little, and no tune at all."""
    n = int(NIGHT * SR)
    rng = np.random.default_rng(12)
    grid = np.linspace(0, NIGHT, 385)

    def wind(late=0.0):
        """0 still .. 1 a breath of wind. Waves that all fit into the circle."""
        u = (grid - late) / NIGHT * 2 * np.pi
        w = np.sin(2 * u + 0.4) + 0.75 * np.sin(3 * u + 2.1) + 0.5 * np.sin(7 * u + 4.0) + 0.3 * np.sin(11 * u + 1.0)
        return ramp(0.5 + w / 4.2)

    def level(y):
        return y * band.REF / np.sqrt((band.k_weight(y[0]) ** 2).mean())

    def wave(points):
        return np.interp(np.arange(n) / SR, grid, points)

    out = np.zeros((2, n))
    w = wind()
    # The air between the trunks, low and nearly still.
    y = grains(n, "breath", 0.5, rng, True, 0.5)
    out += level(band_pass(y, np.stack([grid, 260 * 2 ** (0.5 * w)], 1), 0.5, wrap=True)) * amp(wave(-10 + 3 * w))
    # Two breaths of wind that rise in pitch as they rise in strength, one on each side, one after the other.
    for side, late in ((0, 0.0), (1, 2.6)):
        w = wind(late)
        y = level(band_pass(grains(n, "breath", 0.8, rng, True, 0.4), np.stack([grid, 480 * 2 ** (1.0 * w)], 1), 0.33, wrap=True))
        out += y * np.array([[1.0], [0.45]] if side == 0 else [[0.45], [1.0]]) * amp(wave(-13 + 5 * w))
    # The leaves are heard one by one: many when the wind is there, hardly any when it is not.
    w = wind(0.9)
    at = 0.0
    while at < NIGHT:
        here = float(np.interp(at, grid, w))
        what = ("shells", "beads")[rng.integers(2)]
        y, a, b = noise_of(what, rng)
        v = rng.uniform(0.32, 0.6)
        m = int(rng.uniform(0.05, 0.16) * SR)
        g = band.read(y, a + rng.uniform(0, max(1, b - a - m * v - 2)) + np.arange(m) * v)[0]
        g = g / (np.sqrt((g**2).mean()) + 1e-9) * ramp(np.arange(m) / (0.3 * m)) * (1 - ramp(np.arange(m) / m)) ** 1.3
        g = cover(np.pad(g, (0, 2400)), rng.uniform(1900, 3600)) * band.REF * amp(-8.5 + 6 * here + rng.normal(0, 3))
        pan = rng.uniform(-0.8, 0.8)
        k = (int(at * SR) + np.arange(len(g))) % n
        for c in (0, 1):
            np.add.at(out[c], k, g * np.cos((pan + 1) * np.pi / 4 - c * np.pi / 2))
        at += rng.exponential(1 / (1.2 + 26 * here**2))
    # Now and then, far away: a branch gives a little (the pedal of the old piano), something small drops.
    for at, what, v, shift in ((6.5, "pedaldown", -14, -3), (19.2, "pedalup", -15, -2), (33.8, "pedaldown", -15, -5), (42.1, "pedalup", -16, -4),
                               (12.3, "log", -23, 3), (27.6, "block", -27, -14), (27.95, "block", -31, -13), (38.4, "log2", -23, 5)):
        t = Take(3.0, int(at * 10))
        t.wood(0, what, v, shift=shift, mitten=900)
        y, a = t.dry, rng.uniform(-0.6, 0.6)
        y = np.stack([y[0] * np.cos((a + 1) * np.pi / 4), y[1] * np.sin((a + 1) * np.pi / 4)]) * 1.4
        y *= 1 - ramp((np.arange(y.shape[1]) - y.shape[1] + SR // 2) / (SR // 2))
        np.add.at(out, (slice(None), (int(at * SR) + np.arange(y.shape[1])) % n), y)
    out = hollow(out, 1.6, wrap=True)
    # Filtered as a circle, so that the end meets the beginning.
    f = np.fft.rfftfreq(n, 1 / SR)
    out = np.fft.irfft(np.fft.rfft(out, axis=1) * (f / 90) ** 2 / np.sqrt(1 + (f / 90) ** 4), n, axis=1)
    return out * amp(-29.5 - band.lufs(np.concatenate([out, out], 1)))


# ------------------------------------------------------------------------------------------- files

SHEET = [
    ["listening"], ["heard"], ["thinking"], six("step", 6), ["heads-up", "sent"], ["heads-up", "stopped"], ["sent"], ["needs-you"], ["stopped"], ["stuck"],
    ["waking"], ["sleeping"], ["memory"], ["tick"], ["button"], ["switch-on"], ["switch-off"],
    ["page-up"], ["page-down"], six("paw", 4), six("bark", 6), ["leap", "landing"], ["landing"], ["leaf-1"], ["leaf-2"], ["leaf-3"],
    ["tip-hello"], ["tip-curious"], ["tip-pleased"], ["tip-sorry"], ["tip-asleep"], ["night-forest"],
]
# How far apart the members of a row are: as they follow each other in the app.
APART = {"step-1": 0.62, "paw-1": 0.3, "bark-1": 0.34, "heads-up": 2.0, "leap": 1.25}


def make(name):
    if name == "night-forest":
        return night_forest()
    f, i, loud, how = EFFECTS[name]
    return (f() if i is None else f(i)).done(loud, **how)


def encode(wav, m4a, rate=160000):
    if not pathlib.Path("/usr/bin/afconvert").exists():
        return  # Only a Mac makes the m4a files. The wav files are what counts here.
    subprocess.run(["/usr/bin/afconvert", "-f", "m4af", "-d", "aac", "-b", str(rate), "-q", "127", "-s", "2", str(wav), str(m4a)], check=True)


def read_wav(name):
    x, rate = sf.read(OUT / f"{name}.wav", always_2d=True)
    assert rate == SR
    return x.T


def sheet():
    """Everything in a row with a second in between. Says when each one comes."""
    now, parts, rows = 0.5, [], []
    for row in SHEET:
        rows.append((now, row))
        if row == ["heads-up", "stopped"]:  # somebody says no after 1.2 s
            x = read_wav("heads-up")[:, : int(1.24 * SR)]
            x[:, -int(0.04 * SR) :] *= 1 - ramp(np.arange(int(0.04 * SR)) / (0.04 * SR))
            pieces = [(0, x), (1.2, read_wav("stopped"))]
        elif row == ["night-forest"]:
            x = read_wav("night-forest")
            x = np.concatenate([x[:, -10 * SR :], x[:, : 10 * SR]], 1)  # across the seam
            x = x * ramp(np.arange(20 * SR) / SR) * (1 - ramp((np.arange(20 * SR) - 18.5 * SR) / (1.5 * SR)))
            pieces = [(0, x)]
        else:
            pieces = [(k * APART.get(row[0], 0), read_wav(name)) for k, name in enumerate(row)]
        for at, x in pieces:
            parts.append((now + at, x))
        now = max(now + at + x.shape[1] / SR for at, x in pieces) + 1.0
    out = np.zeros((2, int(now * SR)))
    for at, x in parts:
        a = int(at * SR)
        out[:, a : a + x.shape[1]] += x
    return out, rows


def stamp(s):
    return f"{int(s) // 60}:{s % 60:04.1f}"


def main():
    what = sys.argv[1:]
    if what == ["check"]:
        return check()
    OUT.mkdir(exist_ok=True)
    names = what or [*EFFECTS, "night-forest"]
    for name in names:
        x = make(name)
        band.write(OUT / f"{name}.wav", x)
        encode(OUT / f"{name}.wav", OUT / f"{name}.m4a")
        print(f"{name:14s} {x.shape[1] / SR:5.2f} s, loudest {loudest(x):.1f} LUFS, peak {db(band.true_peak(x)):.1f} dB", flush=True)
    if not what:
        x, rows = sheet()
        tmp = band.SCRATCH / "effects-sheet.wav"
        band.write(tmp, x)
        encode(tmp, HERE / "effects.m4a", 192000)
        for at, row in rows:
            print(f"| {stamp(at)} | {', '.join(row)} |")


def check():
    print(f"{'':14s}  length  loudest  whole   peak  first  body  end")
    for path in sorted(OUT.glob("*.wav")):
        x = read_wav(path.stem)
        e = db(np.sqrt(np.maximum(band.smooth((x**2).sum(0), 0.001), 1e-14)))
        first, body = (np.argmax(e > e.max() - k) / SR * 1000 for k in (40, 12))
        print(f"{path.stem:14s} {x.shape[1] / SR:5.2f} s {loudest(x):7.1f} {band.lufs(x):7.1f} {db(band.true_peak(x)):6.1f} {first:5.1f} {body:6.1f} {e[-48:].max() - e.max():5.0f}")


if __name__ == "__main__":
    main()
