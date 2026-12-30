"""The small sounds of the app, from the same recordings as the band.

    python effects.py             every WAV, the listening tests and both MP3 previews
    python effects.py sent waking   only these, without the sheet
    python effects.py previews    rebuild the scenes and MP3s from saved WAVs
    python effects.py check       measures the finished files

All of them happen in one place: the hollow, a very small wooden room. Tip wears knitted mittens, so nothing that he
touches has a hard edge: `mitten` takes the top off every tap. Notes come from f g a c d, which
belong to every key of the music: F major, D minor and B flat major. Nothing is played through the speakers.
"""
import dataclasses
import functools
import pathlib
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
HELP = {66: 6, 68: 7, 71: 8, 78: -8}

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

    def done(self, loud, room=0.76, floor=-62, duration=None):
        """In the hollow, trimmed to its first sound, at its loudness."""
        x = hollow(self.dry, room)
        x = sosfilt(butter(2, 70 / (SR / 2), "high", output="sos"), x, axis=1)
        e = np.sqrt(np.maximum(band.smooth((x**2).sum(0), 0.001), 0))
        a = max(0, int(np.argmax(e > e.max() * amp(-34))) - int(0.0015 * SR))
        slow = band.smooth((x**2).sum(0), 0.02)
        live = np.flatnonzero(10 * np.log10(slow + 1e-14) > 10 * np.log10(slow.max()) + floor)
        b = min(x.shape[1], int(live[-1]) + int(0.03 * SR))
        b = max(b, a + int(0.5 * SR))
        if duration is not None:
            b = a + round(duration * SR)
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


@effect(-21.5, duration=0.35)
def listening():
    """An ear goes up: f, c. It stays open, because a question follows."""
    t = Take(0.8)
    for at, low, high, v, end in ((0, "f4", "f5", -12, 0.09), (0.119, "c5", "c6", -10, 0.185)):
        t.note(at, "kalimba", high, v - 5, until=end, damp=0.035, mitten=1950)
        t.note(at, "marimba", low, v, until=end, damp=0.04, mitten=1900)
    return t


@effect(-25)
def heard():
    """A nod. The c of the ear comes home to f."""
    t = Take(0.9)
    t.note(0, "kalimba", "f5", -12, until=0.2, damp=0.09, mitten=2400)
    t.note(0, "marimba", "f4", -9, until=0.26, damp=0.1)
    t.wood(0, "drumsoft", -13, tune="f3", mitten=900)
    return t


@effect(-29.5)
def thinking():
    """Two close thoughts, then a pause before the third. Quiet strings keep the space between them alive."""
    t = Take(4.2, 3)
    for at, q, end, v in ((0, "d5", 1.06, -14), (0.49, "a4", 2.04, -15), (1.9, "c5", 2.78, -16)):
        t.note(at, "marimba", q, v, until=end, damp=0.24, mitten=1550)
        t.note(at, "harp", q, v - 3, until=end, damp=0.23, mitten=1550)
    t.line("viola", [(0.09, 2.74, "a3")], [(0, -32), (1.17, -22), (1.8, -24), (2.7, -33)], 1200)
    for at, v in ((1.18, -24), (1.32, -28)):
        t.wood(at, "log", v, shift=-4, until=at + 0.05, mitten=1200)
    return t


@effect(-29.5, *six("step", 6))
def step(i):
    """Knitted cuff first, then the pad of the thumb."""
    t = Take(0.6, 10 + i)
    shift = [0, 2, -2, 3, 1, -1][i]
    t.wood(0, "drumsoftlow", -17, shift=shift, until=0.055, damp=0.022, mitten=850)
    delay = [0.008, 0.005, 0.01, 0.006, 0.012, 0.007][i]
    t.wood(delay, "log", -10, shift=shift + 11, until=0.048, damp=0.018,
           mitten=[1250, 1100, 1400, 1000, 1300, 1050][i])
    t.air(0, 0.085, "beads", -26, ((0, -10), (0.018, 0), (0.085, -24)), 0.58, ((0, 1250),), 0.9)
    return t


@effect(-23, duration=2.0)
def heads_up():
    """Leave the fifth and ninth in the air. Two seconds from the first touch, including the release."""
    t = Take(2.4, 4)
    t.wood(0, "drumsoft", -18, tune="f3", until=0.07, mitten=800)
    for at, q, end, v in ((0, "c4", 1.18, -13), (0.73, "d4", 1.55, -12), (1.36, "g4", 1.85, -11)):
        t.note(at, "harp", q, v, until=end, damp=0.19, mitten=2200)
        t.note(at + 0.016, "marimba", q, v - 5, until=end, damp=0.16, mitten=1500)
    t.line("clarinet", [(0.14, 0.75, "c5"), (0.75, 1.38, "d5"), (1.38, 1.89, "g5")],
           [(0, -32), (0.7, -29), (1.36, -24), (1.7, -26), (1.9, -31)], 1350)
    t.air(0, 2, "breath", -36, ((0, -26), (1, -8), (1.74, 0), (2, -18)), 0.82, ((0, 650), (1.9, 1450)), 1.15)
    return t


@effect(-21.5)
def sent():
    """The g resolves by one step. Let the thumb fall first and the top string sing."""
    t = Take(1.8)
    t.wood(0, "drumsoft", -13, tune="f3", until=0.12, mitten=1050)
    for at, q, v in ((0, "f3", -13), (0.024, "c4", -15), (0.055, "a4", -14), (0.105, "f5", -9)):
        t.note(at, "harp", q, v, until=0.65, damp=0.21, mitten=2500)
    t.note(0, "marimba", "f4", -12, until=0.57, damp=0.16)
    t.note(0.105, "kalimba", "f5", -19, until=0.5, damp=0.17, mitten=1750)
    return t


@effect(-20.5)
def needs_you():
    """One tentative touch and a lifted end to a single breath."""
    t = Take(2)
    t.note(0, "harp", "c4", -13, until=0.55, damp=0.19, mitten=1900)
    t.note(0, "marimba", "c5", -18, until=0.22, damp=0.08, mitten=1400)
    t.say("clarinet", 0.03, ((0, "a4"), (0.19, "c5"), (0.32, "c5"), (0.56, "d5"), (0.87, "d5")),
          ((0, -24), (0.16, -14), (0.33, -16), (0.52, -12), (0.7, -15), (0.95, -36)),
          ((0, 0.15), (0.54, 0.39), (0.82, 0.05)), "a4")
    t.air(0.02, 0.75, "breath", -36, ((0, -9), (0.4, 0), (0.75, -18)), 0.86)
    t.note(0.41, "harp", "g4", -19, until=0.83, damp=0.2, mitten=1600)
    return t


@effect(-22.5)
def stopped():
    """Palm down, no upstroke."""
    t = Take(0.7)
    t.wood(0, "drumsoftlow", -13, tune="f3", until=0.1, damp=0.035, mitten=750)
    t.wood(0.084, "log2", -11, shift=-4, until=0.12, mitten=1000)
    t.note(0.014, "harp", "f4", -11, until=0.105, damp=0.035, mitten=1100)
    t.air(0, 0.15, "beads", -19, ((0, -8), (0.04, 0), (0.15, -24)), 0.52, ((0, 1350), (0.15, 600)))
    return t


@effect(-23)
def stuck():
    """The acorn slips out of the mittens, and somebody sighs. He does not blame anybody."""
    t = Take(2.2, 2)
    for at, v in ((0, -13), (0.15, -18), (0.235, -22)):
        t.note(at, "balafon", "c5", v, until=at + 0.05, damp=0.03, mitten=1800)
        t.wood(at, "drumsoft", v - 3, until=at + 0.07, mitten=800)
    t.line("viola", [(0.28, 0.67, "d4"), (0.67, 1.24, "c4")], [(0.28, -25), (0.58, -20), (0.8, -22), (1.24, -30)], 1250)
    t.note(0.26, "harp", "d4", -16, until=0.62, damp=0.15, mitten=1600)
    t.note(0.67, "harp", "c4", -15, until=1.17, damp=0.2)
    return t


# Coming and going -----------------------------------------------------------------------------------------------


@effect(-24)
def waking():
    """He stretches: f, c, g, and the eyes are open on a."""
    t = Take(2.6, 5)
    for at, q, v in ((0, "f4", -10), (0.2, "c5", -10), (0.38, "g5", -10)):
        t.note(at, "harp", q, v, until=1.2, damp=0.25, mitten=3600)
    t.note(0, "kalimba", "f4", -14, until=1.1, damp=0.25, mitten=2400)
    t.note(0.54, "kalimba", "a5", -15, until=1.25, damp=0.25, mitten=2800)
    t.note(0.54, "marimba", "f5", -11, until=1.2, damp=0.25)
    t.air(0, 0.6, "breath", -35, ((0, -20), (0.42, 0), (0.6, -24)), 1.0, ((0, 800), (0.5, 2200)), 0.6)
    return t


@effect(-26.5)
def sleeping():
    """Fold the waking gesture down over an open fifth. The low string stays behind."""
    t = Take(4, 6)
    for at, q, v in ((0, "d5", -14), (0.29, "c5", -15), (0.69, "a4", -16), (1.23, "f4", -15)):
        t.note(at, "harp", q, v, until=1.95, damp=0.35, mitten=1800)
        t.note(at, "kalimba", q, v - 6, until=1.8, damp=0.25, mitten=1750)
    t.note(0, "harp", "f3", -14, until=2.25, damp=0.33, mitten=1400)
    t.note(1.23, "marimba", "f3", -14, until=2.1, damp=0.3)
    t.line("cello", [(0.12, 2.32, "c4")], [(0, -32), (0.83, -24), (1.55, -23), (2.3, -34)], 1100)
    t.air(1.16, 1.24, "breath", -37, ((0, -30), (0.33, 0), (1.24, -30)), 0.85, ((0, 1250), (1.24, 600)), 1.05)
    return t


@effect(-25)
def memory():
    """An acorn drops into the store, d, f, and a mitten pats it down."""
    t = Take(1.4, 7)
    t.wood(0, "log", -9, tune="f3", until=0.12, damp=0.05, mitten=1500)
    t.note(0, "balafon", "d5", -14, until=0.05, damp=0.03, mitten=2200)
    t.note(0.075, "kalimba", "d5", -13, until=0.17, damp=0.06, mitten=2600)
    t.note(0.165, "kalimba", "f5", -9, until=0.52, damp=0.12, mitten=2600)
    t.note(0.165, "marimba", "f4", -12, until=0.52, damp=0.12)
    t.wood(0.46, "drumsoft", -21, tune="f3", until=0.56, mitten=800)
    return t


# Things that are touched ------------------------------------------------------------------------------------------


@effect(-27.5)
def tick():
    """Two strokes of a pencil: a short one down, and a small bright one up."""
    t = Take(0.6, 8)
    t.air(0, 0.05, "beads", -11, ((0, -4), (0.015, 0), (0.05, -20)), 0.8, ((0, 2600), (0.05, 1700)), 0.5)
    t.note(0.055, "balafon", "f5", -11, until=0.1, damp=0.04, mitten=2600)
    t.note(0.055, "kalimba", "f5", -16, until=0.13, damp=0.05, mitten=2600)
    return t


@effect(-26.5)
def button():
    t = Take(0.6)
    t.wood(0, "block3", -12, shift=-8, until=0.055, mitten=1600)
    t.note(0.018, "marimba", "f4", -13, until=0.088, damp=0.034, mitten=1100)
    return t


@effect(-27, "switch-on", "switch-off")
def switch(i):
    """The pin and the catch. Leave time to hear which way it travelled."""
    t = Take(0.6)
    for at, q in zip((0, 0.105), ("c4", "f5") if i == 0 else ("f5", "f4")):
        t.note(at, "marimba", q, -11, until=at + 0.039, damp=0.026, mitten=1750)
        t.wood(at, "block" if q == "f5" else "log2", -19, shift=-5, until=at + 0.045, mitten=1300)
    return t


# The tour ----------------------------------------------------------------------------------------------------------


@effect(-26, "page-up", "page-down")
def page(i):
    """Three steps on tiptoe, and the leaves he brushes past."""
    t = Take(1.3, 20 + i)
    for at, q, v in zip((0, 0.092, 0.197), ("f4", "a4", "c5") if i == 0 else ("c5", "a4", "f4"), (-12, -11, -9) if i == 0 else (-10, -11, -11)):
        t.note(at, "viola.pizz", q, v, until=at + 0.22, damp=0.08, mitten=2600)
        t.note(at, "marimba", q, v - 3, until=at + 0.2, damp=0.08)
    way = ((0, 1100), (0.4, 2600)) if i == 0 else ((0, 2600), (0.4, 1100))
    t.air(0, 0.42, ("shells", "beads"), -25, ((0, -14), (0.14, 0), (0.42, -26)), 0.55, way, 0.55)
    return t


@effect(-29, *six("paw", 4))
def paw(i):
    """Weight comes first, then a little give underfoot."""
    t = Take(0.6, 30 + i)
    t.wood(0, "drumsoftlow", -13, shift=[1, -2, -1, 3][i], until=0.065, damp=0.036, mitten=750)
    t.note(0.018, "marimba", ["g4", "a4", "g4", "f4"][i], -14, until=0.066, damp=0.03, mitten=950)
    t.air(0.012, 0.14, "beads", -23, ((0, -12), (0.055, 0), (0.14, -22)), 0.45, ((0, 950 + 80 * i),), 1.0)
    return t


@effect(-28.5, *six("bark", 6))
def bark(i):
    """A mitten takes hold of the bark: a short rub, and the hold."""
    t = Take(0.6, 40 + i)
    n = [0.115, 0.09, 0.12, 0.1, 0.105, 0.085][i]
    hz = [1500, 1900, 1300, 1700, 1400, 2000][i]
    t.air(0, n, ("beads", "shells"), -20, ((0, -8), (n * 0.35, 0), (n, -16)), 0.7, ((0, hz * 0.8), (n, hz * 1.3)), 0.95)
    t.wood(n * 0.75, "log", -12, shift=[7, 10, 5, 9, 12, 6][i], until=n + 0.05, damp=0.03, mitten=1100)
    t.wood(n * 0.75, "drumsoft", -14, shift=[3, 5, 1, 4, 6, 2][i], until=n + 0.05, mitten=900, take=i % 2)
    return t


@effect(-23.5)
def leap():
    """He pushes off, spreads the skin between wrist and ankle, and is gone after 1.25 s."""
    t = Take(1.8, 9)
    t.wood(0, "drumsoftlow", -11, tune="f3", until=0.12, mitten=900)
    t.wood(0, "log", -13, shift=6, until=0.1, mitten=1200)
    for k, (q, v) in enumerate((("f4", -20), ("c5", -18), ("f5", -20), ("a5", -23))):
        t.note(0.05 + 0.068 * k, "harp", q, v, until=0.95, damp=0.2, mitten=3200)
    t.air(0.02, 1.3, "breath", -19, ((0, -24), (0.16, -8), (0.5, 0), (0.85, -7), (1.3, -38)), 0.8, ((0, 450), (0.55, 1190), (1.3, 2150)), 1.18)
    t.air(0.0, 0.35, ("shells", "beads"), -23, ((0, -6), (0.08, 0), (0.35, -24)), 0.55, ((0, 1800),), 0.6)
    return t


@effect(-22)
def landing():
    """Two feet in the hollow, the whole tree hums f, and a leaf settles. The c lies low, to keep the
    chord darker than that of `sent`."""
    t = Take(2.0, 11)
    t.wood(0, "drumsoftlow", -8, tune="f3", until=0.2, damp=0.06, mitten=900)
    t.wood(0, "log", -10, tune="f3", until=0.25, damp=0.08, mitten=1500)
    t.wood(0.097, "drumsoft", -8, mitten=900)
    for at, q, v in ((0.0, "f4", -10), (0.02, "c4", -11), (0.05, "a4", -15)):
        t.note(at, "harp", q, v, until=0.7, damp=0.22, mitten=3200)
    t.note(0.0, "kalimba", "f5", -16, until=0.6, damp=0.2, mitten=2600)
    t.note(0, "marimba", "f4", -12, until=0.7, damp=0.2)
    t.air(0.05, 0.6, ("shells", "beads"), -26, ((0, -6), (0.07, 0), (0.28, -14), (0.36, -9), (0.6, -28)), 0.5, ((0, 2300), (0.6, 1300)), 0.6)
    return t


@effect(-29, *six("leaf", 3))
def leaf(i):
    """One leaf turns over on its way down."""
    t = Take(1.1, 50 + i)
    beats = [((0, 0), (0.17, -5), (0.36, -11)), ((0, -3), (0.12, 0), (0.33, -8)), ((0, 0), (0.22, -4))][i]
    for at, v in beats:
        n = 0.22 + 0.07 * t.rng.random()
        hz = 2040 * 2 ** (-at * 1.6) * t.rng.uniform(0.9, 1.1)
        t.air(at, n, ("shells", "beads", "breath"), -12 + v, ((0, -10), (n * 0.3, 0), (n, -20)), 0.6, ((0, hz), (n, hz * 0.7)), 0.86)
    return t


# Tip's own voice -----------------------------------------------------------------------------------------------------


@effect(-24)
def tip_hello():
    """Two syllables, a little breath between them."""
    t = Take(1.0, 60)
    t.say("clarinet", 0, ((0, "g4"), (0.1, "a4"), (0.17, "a4"), (0.26, "c5"), (0.36, "d5"), (0.55, "c5")),
          ((0, -15), (0.08, -10), (0.17, -25), (0.27, -11), (0.36, -9), (0.57, -35)),
          ((0, 0.1), (0.08, 0.55), (0.17, 0.0), (0.3, 0.8), (0.55, 0.05)), "a4")
    t.air(0, 0.45, "breath", -30, ((0, -10), (0.18, 0), (0.45, -26)), 0.8)
    return t


@effect(-24.5)
def tip_curious():
    """Hm? Down a little, and up with the ears."""
    t = Take(1.0, 61)
    t.say("clarinet", 0, ((0, "a4"), (0.16, "g4"), (0.26, "a4"), (0.42, "d5"), (0.5, 74.35)),
          ((0, -10), (0.1, -7), (0.24, -8), (0.4, -6), (0.52, -28)),
          ((0, 0.05), (0.2, 0.1), (0.4, 0.75), (0.52, 0.7)), "a4")
    t.air(0, 0.45, "breath", -31, ((0, -6), (0.1, 0), (0.45, -20)), 0.9)
    return t


@effect(-24)
def tip_pleased():
    """A soft chuckle. The third pulse barely escapes."""
    t = Take(1.1, 62)
    t.say("flute", 0, ((0, "c5"), (0.075, "d5"), (0.15, "c5"), (0.24, "d5"), (0.32, "c5"), (0.43, "c5"), (0.59, "a4")),
          ((0, -15), (0.07, -9), (0.15, -25), (0.235, -12), (0.33, -23), (0.41, -17), (0.6, -35)),
          ((0, 0.2), (0.08, 0.8), (0.15, 0.1), (0.24, 1), (0.31, 0.2), (0.42, 0.5), (0.6, 0.1)), "d5")
    t.air(0, 0.55, "breath", -27, ((0, -8), (0.09, 0), (0.17, -12), (0.26, 0), (0.34, -12), (0.43, -3), (0.55, -25)))
    return t


@effect(-25.5)
def tip_sorry():
    """Oh. The head goes down, and the mitten closes."""
    t = Take(1.2, 63)
    t.say("clarinet", 0, ((0, "a4"), (0.09, 69.4), (0.29, "g4"), (0.49, "f4"), (0.76, "d4")),
          ((0, -11), (0.12, -7), (0.34, -10), (0.52, -10), (0.82, -30)),
          ((0, 0.2), (0.12, 0.6), (0.4, 0.28), (0.82, 0.0)), "g4")
    t.air(0.19, 0.64, "breath", -28, ((0, -12), (0.28, 0), (0.64, -20)), 0.64)
    return t


@effect(-28.5)
def tip_asleep():
    """One breath in, one out, and a very small hum in the middle of it."""
    t = Take(3.4, 64)
    t.air(0, 0.95, "breath", -24, ((0, -12), (0.55, 0), (0.95, -26)), 0.8, ((0, 800), (0.9, 1450)), 1.18)
    t.air(1.06, 1.56, "breath", -23, ((0, -34), (0.28, 0), (1.5, -32)), 0.74, ((0, 1000), (1.5, 600)), 1.25)
    t.say("clarinet", 1.14, ((0, "a4"), (0.3, "g4"), (1.0, "f4")), ((0, -20), (0.22, -10), (0.6, -13), (1.05, -34)), ((0, 0.25), (0.3, 0.2), (1.05, 0)), "a4")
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
    y = grains(n, "breath", 0.39, rng, True, 0.46)
    out += level(band_pass(y, np.stack([grid, 190 * 2 ** (0.18 * w)], 1), 1.12, wrap=True)) * amp(wave(-24 + 8 * w))
    # Two breaths of wind that rise in pitch as they rise in strength, one on each side, one after the other.
    for side, late in ((0, 0.0), (1, 2.6)):
        w = wind(late)
        y = level(band_pass(grains(n, "breath", 0.9, rng, True, 0.25), np.stack([grid, 1900 * 2 ** (0.25 * w)], 1), 0.82, wrap=True))
        out += y * np.array([[1.0], [0.45]] if side == 0 else [[0.45], [1.0]]) * amp(wave(-33 + 9 * w))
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
        g = cover(np.pad(g, (0, 2400)), rng.uniform(1900, 3600)) * band.REF * amp(-28 + 4 * here + rng.normal(0, 1.8))
        pan = rng.uniform(-0.8, 0.8)
        k = (int(at * SR) + np.arange(len(g))) % n
        for c in (0, 1):
            np.add.at(out[c], k, g * np.cos((pan + 1) * np.pi / 4 - c * np.pi / 2))
        at += rng.exponential(1 / (0.32 + 4 * here**2))
    # Now and then, far away: a branch gives a little (the pedal of the old piano), something small drops.
    for at, what, v, shift in ((6.5, "pedaldown", -14, -3), (19.2, "pedalup", -15, -2), (33.8, "pedaldown", -15, -5), (42.1, "pedalup", -16, -4),
                               (12.3, "log", -23, 3), (27.6, "block", -27, -14), (27.95, "block", -31, -13), (38.4, "log2", -23, 5)):
        t = Take(3.0, int(at * 10))
        t.wood(0, what, v - 5 if what.startswith("pedal") else v, shift=shift, mitten=900)
        y, a = t.dry, rng.uniform(-0.6, 0.6)
        y = np.stack([y[0] * np.cos((a + 1) * np.pi / 4), y[1] * np.sin((a + 1) * np.pi / 4)]) * 1.4
        y *= 1 - ramp((np.arange(y.shape[1]) - y.shape[1] + SR // 2) / (SR // 2))
        np.add.at(out, (slice(None), (int(at * SR) + np.arange(y.shape[1])) % n), y)
    # Insect calls cut from flute air. Each has a different pace and place in the canopy.
    for centre, side, pace, start in ((3100, 0.35, 0.27, 2), (4050, 0.72, 0.17, 7), (2480, 0.52, 0.38, 11)):
        pulse = np.zeros(n)
        at = start
        while at < NIGHT:
            for _ in range(rng.integers(3, 8)):
                m = round(SR * pace * rng.uniform(0.29, 0.54))
                u = np.arange(m) / m
                env = np.sin(np.pi * u) ** 1.6 * (0.76 + 0.24 * np.cos(2 * np.pi * 6 * u))
                pulse[(round(at * SR) + np.arange(m)) % n] += env * rng.uniform(0.6, 1)
                at += pace * rng.uniform(0.92, 1.08)
            at += rng.uniform(2.4, 6.7)
        y = band_pass(grains(n, "breath", 1.2, rng, True), [(0, centre)], 0.042, wrap=True)
        out += level(y) * pulse * amp(-14) * np.array([[1 - side], [side]])
    # Two low, distant calls made by covering the flute. Leave long gaps.
    for at, pitch, pan in ((14.8, 62, 0.7), (36.1, 57, 0.32)):
        call = Take(2)
        call.say("flute", 0, ((0, pitch - 0.5), (0.16, pitch), (0.45, pitch), (0.72, pitch - 0.55)),
                 ((0, -34), (0.15, -11), (0.4, -13), (0.72, -39)), ((0, 0.06),), "d4")
        y = call.dry * np.array([[pan], [1 - pan]])
        out[:, round(at * SR):round(at * SR) + y.shape[1]] += y
    out = hollow(out, 0.7, wrap=True)
    # Filtered as a circle, so that the end meets the beginning.
    f = np.fft.rfftfreq(n, 1 / SR)
    out = np.fft.irfft(np.fft.rfft(out, axis=1) * (f / 90) ** 2 / np.sqrt(1 + (f / 90) ** 4), n, axis=1)
    return out * amp(-29.5 - loudest(np.concatenate([out, out[:, :int(0.4 * SR)]], 1)))


# ------------------------------------------------------------------------------------------- files

ORDER = [
    "listening", "heard", "thinking", *six("step", 6), "heads-up", "sent", "needs-you", "stopped", "stuck",
    "waking", "sleeping", "memory", "tick", "button", "switch-on", "switch-off", "page-up", "page-down",
    *six("bark", 6), *six("paw", 4), "leap", "landing", *six("leaf", 3), "night-forest",
    "tip-hello", "tip-curious", "tip-pleased", "tip-sorry", "tip-asleep",
]


def make(name):
    if name == "night-forest":
        return night_forest()
    f, i, loud, how = EFFECTS[name]
    return (f() if i is None else f(i)).done(loud, **how)


def read_wav(name):
    x, rate = sf.read(OUT / f"{name}.wav", always_2d=True)
    assert rate == SR
    return x.T


def previews():
    """Make the listening scenes from the actual WAVs, then encode the two previews."""
    folder = HERE / "scratch"
    folder.mkdir(exist_ok=True)
    sounds = {name: read_wav(name) for name in ORDER}

    def scene(name, *events):
        parts = [(round(t * SR), x) for t, x in events]
        out = np.zeros((2, max(a + x.shape[1] for a, x in parts)))
        for a, x in parts:
            out[:, a:a + x.shape[1]] += x
        sf.write(folder / f"{name}.wav", out.T, SR, subtype="PCM_24")
        return out

    def encode(name, x):
        sf.write(HERE / f"{name}.mp3", x.T, SR, compression_level=0.05, bitrate_mode="VARIABLE")

    def fade_bed(x):
        y = x.copy()
        y[:, :2 * SR] *= ramp(np.linspace(0, 1, 2 * SR))
        y[:, -SR:] *= ramp(np.linspace(1, 0, SR))
        return y

    # Vary the interval and gain independently. No neighbouring steps use the same take.
    order = [1, 4, 2, 5, 3, 6, 4, 3, 1, 2, 5, 6, 3, 1, 4, 6, 2, 5, 4, 3]
    times = np.cumsum([.3, .42, .45, .6, .64, .47, .8, .62, .51, .4, .41, .43, .6, .8, .7, .4, .46, .9, .5, .52])
    scene("steps", *((t, sounds[f"step-{i}"] * amp(1.5 * np.sin(j * .56)))
                     for j, (t, i) in enumerate(zip(times, order))))

    warning = sounds["heads-up"]
    scene("finish", (0, warning), (2, sounds["sent"]))
    cut = warning[:, :round(1.24 * SR)].copy()
    n = round(.04 * SR)
    cut[:, -n:] *= ramp(np.linspace(1, 0, n))
    scene("cancel", (0, cut), (1.2, sounds["stopped"]))
    scene("ask", (2.6, sounds["needs-you"]))
    task = scene("task", (0, sounds["heard"]), (1.23, sounds["step-3"]), (1.79, sounds["step-1"]),
                 (2.65, sounds["step-5"]), (3.14, sounds["step-2"]), (4.05, warning), (6.05, sounds["sent"]))
    encode("task", task)

    bed = sounds["night-forest"]
    join = np.concatenate([bed[:, -5 * SR:], bed[:, :5 * SR]], axis=1)
    scene("tour", (0, fade_bed(join)), (2, sounds["page-up"]), (3, sounds["bark-4"]),
          (3.39, sounds["bark-5"]), (3.73, sounds["bark-1"]), (4.18, sounds["paw-3"]),
          (4.53, sounds["paw-2"]), (6.4, sounds["tip-hello"]))
    scene("flight", (0, sounds["leap"]), (1.25, sounds["landing"]))

    # Exact frame offsets, including the entire forest. Fade only the audition copy.
    sounds["night-forest"] = fade_bed(bed)
    gap = np.zeros((2, SR))

    def sequence(names, pause):
        pieces = []
        for name in names:
            pieces.extend((sounds[name], pause))
        return np.concatenate(pieces[:-1], axis=1)

    words = [name for name in ORDER if name.startswith("tip-")]
    scene("words", (0, sequence(words, gap[:, :round(.32 * SR)])))
    encode("all", sequence(ORDER, gap))


def main():
    what = sys.argv[1:]
    if what == ["check"]:
        return check()
    if what == ["previews"]:
        return previews()
    OUT.mkdir(exist_ok=True)
    for name in what or ORDER:
        x = make(name)
        band.write(OUT / f"{name}.wav", x)
        print(f"{name:14s} {x.shape[1] / SR:5.2f} s, loudest {loudest(x):.1f} LUFS", flush=True)
    if not what:
        check()
        previews()


def check():
    """Check level, timing and endpoints on disk, including the join of the bed."""
    if len(ORDER) != 44 or set(ORDER) != {*EFFECTS, "night-forest"} or set(ORDER) != {p.stem for p in OUT.glob("*.wav")}:
        raise ValueError("The 44 WAV names must match the cue sheet and the renderer")
    print(f"{'':14s}  length  loudest  whole   peak  first  body  end")
    for name in ORDER:
        info = sf.info(OUT / f"{name}.wav")
        if (info.samplerate, info.channels, info.subtype) != (48000, 2, "PCM_24"):
            raise ValueError(f"{name}: expected 48 kHz stereo PCM24")
        x = read_wav(name)
        e = db(np.sqrt(np.maximum(band.smooth((x**2).sum(0), 0.001), 1e-14)))
        first, body = (np.argmax(e > e.max() - k) / SR * 1000 for k in (40, 12))
        end = e[-48:].max() - e.max()
        peak = db(band.true_peak(x))
        if name == "night-forest":
            target, duration = -29.5, NIGHT
            level = loudest(np.concatenate([x, x[:, :round(.4 * SR)]], axis=1))
            if np.any(abs(x[:, 0] - x[:, -1]) > 6 * np.std(np.diff(x, axis=1), axis=1)):
                raise ValueError("Unusual jump at forest seam")
        else:
            _, _, target, how = EFFECTS[name]
            duration = how.get("duration")
            level = loudest(x)
            if end > -65:
                raise ValueError(f"{name}: tail still audible")
        if duration is not None and info.frames != round(duration * SR):
            raise ValueError(f"{name}: wrong frame count")
        if first > 5 or peak >= 0 or not (-30 <= level <= -20 and abs(level - target) < 0.05):
            raise ValueError(f"{name}: check onset, peak or loudness")
        print(f"{name:14s} {info.duration:5.2f} s {level:7.1f} {band.lufs(x):7.1f} {peak:6.1f} {first:5.1f} {body:6.1f} {end:5.0f}")


if __name__ == "__main__":
    main()
