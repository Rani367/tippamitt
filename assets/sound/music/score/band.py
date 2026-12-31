"""The band: a small group of recorded instruments in one warm wooden room.

    python band.py bank                     prepare the recordings (once, about two minutes)
    python band.py render song.txt out.wav  play a score into a file (never through the speakers)
    python band.py balance song.txt         how loud each part is in each bar, in dB under the loudest
    python band.py list                     what is in the bank

Every sound is a recording of a real instrument from VSCO 2 CE or VCSL (both CC0). See README.md for the
score format. Folders: BAND_SAMPLES holds the recordings, BAND_BANK the prepared ones.
"""
import dataclasses
import fractions
import functools
import json
import os
import pathlib
import re
import sys

import numpy as np
import soundfile as sf
from scipy.signal import butter, fftconvolve, lfilter, oaconvolve, resample_poly, sosfilt, sosfiltfilt

SCRATCH = pathlib.Path(__file__).resolve().parent
SAMPLES = pathlib.Path(os.environ.get("BAND_SAMPLES", SCRATCH / "samples"))
BANK = pathlib.Path(os.environ.get("BAND_BANK", SCRATCH / "bank"))
SR = 48000
REF = 0.05  # every prepared recording has this K-weighted loudness, so that instruments start out equal

# ------------------------------------------------------------------------------------------- instruments


@dataclasses.dataclass
class Inst:
    """One instrument. `layers`: how it was recorded, softest first, as (pattern, loudness in dB on the scale
    of the dynamic marks). kind: long (blown or bowed) or struck (hit or plucked)."""

    kind: str
    lib: str
    layers: list
    low: int
    high: int
    pan: float = 0.0  # -1 left .. 1 right
    far: float = 0.3  # 0 close .. 1 back wall
    level: float = 0.0  # dB, balance in the group
    octave: int = 0  # how the library counts octaves
    drop: str = r"^$"  # recordings that are not good enough
    partials: int = 4  # how many partials carry the pitch
    damp: float = 0.0  # seconds to fall silent when let go; 0 rings on
    slope: float = 0.0  # dB per octave, natural lift to the treble
    width: float = -9.0  # dB, how much of the recorded stereo to keep
    glide: float = 0.03  # seconds between slurred notes
    short: str = ""  # the instrument used for staccato
    human: float = 1.0  # how loose the timing is
    sing: float = 0.0  # how much slower a struck note dies than it did on the day: 0.3 is a third of the fall in dB
    short_note: bool = False  # a blown staccato: its pitch is read from the middle of a quarter second


V, C = "VSCO-2-CE", "VCSL"

K = r"Upright Piano, Knight/Sustains/Player_vl"
INST = {
    "piano": Inst("struck", C, [(K + "1", -12), (K + "2", -1)], 31, 101, -0.18, 0.28, -2, 12, r"vl1_rr1_(D#4|G4)", partials=3, damp=0.11, width=-8, sing=0.42),
    "harp": Inst("struck", C, [(r"Concert Harp/.*_(mf|p)\d", -9), (r"Concert Harp/.*_f\d", 1)], 33, 98, 0.42, 0.35, -1, 0, r"G1_mp|F7_f|F4_mf", 3, width=-9, sing=0.2),
    "violin": Inst("long", V, [(r"Arco Vib/.*_p", -12), (r"Arco Vib/.*_f", 2)], 55, 94, -0.34, 0.3, -2, width=-12, glide=0.055, short="violin.pizz"),
    "violin.pizz": Inst("struck", V, [(r"Solo Violin/Pizz", -9)], 57, 93, -0.34, 0.3, -3, drop=r"G3_p|A3_p|C7_f|A5_p_RR1", partials=2, width=-10),
    "viola": Inst("long", V, [(r"Viola Section/susvib/.*_v1", -12), (r"Viola Section/susvib/.*_v2", 4)], 48, 88, 0.16, 0.42, -3, 12, width=-7, glide=0.06, short="viola.pizz"),
    "viola.pizz": Inst("struck", V, [(r"Viola Section/pizz", -9)], 48, 86, 0.16, 0.42, -3, 12, r"B2_v1_rr1|G2_v1_rr1|E2_v1", partials=2, width=-8),
    "cello": Inst("long", V, [(r"Cello Section/susvib/.*_v1", -12), (r"Cello Section/susvib/.*_v3", 4)], 36, 79, 0.34, 0.38, -2, 12, width=-7, glide=0.07, short="cello.pizz"),
    "cello.pizz": Inst("struck", V, [(r"Cello Section/pizz", -9)], 36, 76, 0.34, 0.38, -2, 12, r"E1_v1", partials=3, width=-8),
    "bass": Inst("struck", V, [(r"Contrabass/Pizz", -9)], 28, 60, 0.12, 0.4, 1, 12, partials=4, width=-14),
    "flute": Inst("long", V, [(r"Flute/susvib", -5)], 60, 98, -0.12, 0.42, -2, 12, slope=0.6, width=-11, glide=0.022, short="flute.short"),
    "flute.short": Inst("struck", V, [(r"Flute/stac", -8)], 67, 98, -0.12, 0.42, -3, 12, partials=3, slope=0.6, width=-11, short_note=True),
    "clarinet": Inst("long", V, [(r"susLong/.*_v1", -11), (r"susLong/.*_v2", -4)], 50, 89, 0.1, 0.45, -2, 12, r"D2_v1|F#5", width=-11, glide=0.02, short="clarinet.short"),
    "clarinet.short": Inst("struck", V, [(r"Clarinet/stac/.*_v1", -8)], 50, 90, 0.1, 0.45, -3, 12, partials=3, width=-11, short_note=True),
    "oboe": Inst("long", V, [(r"Oboe/Vib/.*_v1", -10), (r"Oboe/Vib/.*_v3", -3)], 58, 91, 0.0, 0.5, -4, 12, width=-11, glide=0.02, short="oboe.short"),
    "oboe.short": Inst("struck", V, [(r"Oboe/Stacc", -8)], 58, 91, 0.0, 0.5, -5, 12, width=-11, short_note=True),
    "bassoon": Inst("long", V, [(r"Bassoon/vib", -6)], 41, 72, 0.24, 0.5, -3, 12, r"C4_v1", width=-11, glide=0.022, short="bassoon.short"),
    "bassoon.short": Inst("struck", V, [(r"Bassoon/stac", -6)], 40, 74, 0.24, 0.5, -3, 12, width=-11, short_note=True),
    "glock": Inst("struck", C, [(r"Glockenspiel/glock_soft", -10), (r"Glockenspiel/glock_medium", -2)], 77, 108, 0.3, 0.55, -4, 12, partials=1, width=-10),
    "marimba": Inst("struck", C, [(r"Marimba/.*_soft", -11), (r"Marimba/.*_med", -4)], 41, 98, -0.38, 0.45, -1, 12, r"(F5|C6)_soft|F1_med", partials=1, width=-10),
    "kalimba": Inst("struck", C, [(r"Kalimba, Kenya", -4)], 56, 85, -0.05, 0.2, -1, 12, r"_B4_k15", partials=1, width=-10),
    "balafon": Inst("struck", C, [(r"Balafon/.*_vl1", -10), (r"Balafon/.*_vl2", -4)], 58, 92, 0.38, 0.4, -2, 12, partials=1, width=-10),
}
# Small things to tap and shake, by name. (pattern, loudness in dB) for each layer; several files are taken in turn.
S = "Struck Idiophones/"
WOOD = {
    "claves": [(S + r"Claves/Claves1_Hit_v1", -10), (S + r"Claves/Claves1_Hit_v2", -5), (S + r"Claves/Claves1_Hit_v3", 0)],
    "claves2": [(S + r"Claves/Claves2_Hit_v1", -10), (S + r"Claves/Claves2_Hit_v2", -5), (S + r"Claves/Claves2_Hit_v3", 0)],
    "stick": [(S + r"Claves/Legacy/claves_pp1", -12), (S + r"Claves/Legacy/claves_mp", -7), (S + r"Claves/Legacy/claves_mf", -2)],
    "block": [(S + r"Woodblock/wood_click_pp", -12), (S + r"Woodblock/wood_click_mp", -6), (S + r"Woodblock/wood_click_f_", -1)],
    "block2": [(S + r"Woodblock/wood_click2_mp", -6)],
    "block3": [(S + r"Woodblock/wood_click3_vl1", -8), (S + r"Woodblock/wood_click3_vl2", -2)],
    "log": [(S + r"Slit Drum/LogDrumHi_MedM_v1", -10), (S + r"Slit Drum/LogDrumHi_MedM_v2", -5), (S + r"Slit Drum/LogDrumHi_MedM_v3", 0)],
    "log2": [(S + r"Slit Drum/LogDrumLo_MedM_v1", -10), (S + r"Slit Drum/LogDrumLo_MedM_v2", -5), (S + r"Slit Drum/LogDrumLo_MedM_v3", 0)],
    "shaker": [(S + r"Shaker, Small/Mid_ShakerLowFaster", -6)],
    "shakerslap": [(S + r"Shaker, Small/Mid_Shaker_Slap", -6)],
    "shells": [(S + r"Shaker, Large/LShaker_Shake", -6)],
    "shellhit": [(S + r"Shaker, Large/LShaker_Hit", -6)],
    "beads": [(S + r"Cabasa/Cabasa1_Rub_v1", -9), (S + r"Cabasa/Cabasa1_Rub_v2", -3)],
    "beadhit": [(S + r"Cabasa/Cabasa1_Hit", -6)],
    "drum": [(r"Frame Drum/HDrumS_Hit_v2", -6)],
    "drumlow": [(r"Frame Drum/HDrumL_Hit_v2", -6)],
    "drumsoft": [(r"Frame Drum/HDrumS_HitMuted_v2", -6)],
    "drumsoftlow": [(r"Frame Drum/HDrumL_HitMuted_v2", -6)],
    "drumhand": [(r"Frame Drum/HDrumS_Hand", -6)],
    "drumhandlow": [(r"Frame Drum/HDrumL_Hand", -6)],
    "belltree": [(S + r"Bell Tree/Stroke", -6)],
    "pedaldown": [(r"Knight/Pedal/On", -6)],
    "pedalup": [(r"Knight/Pedal/Off", -6)],
}
WOOD_SEAT = Inst("struck", C, [], 0, 127, 0.05, 0.3, -4, width=-9)
MARKS = {"ppp": -20.0, "pp": -15.0, "p": -10.0, "mp": -6.5, "mf": -3.0, "f": 0.0, "ff": 2.5}

# ------------------------------------------------------------------------------------------- small tools


def db(x):
    return 20 * np.log10(np.maximum(x, 1e-9))


def amp(d):
    return 10 ** (np.asarray(d) / 20)


def hann(seconds, rate=SR):
    w = np.hanning(max(3, int(seconds * rate)) + 2)[1:-1]
    return w / w.sum()


def smooth(x, seconds, rate=SR):
    """A moving average that does not fall off at the ends."""
    w = hann(seconds, rate)
    pad = len(w)
    y = np.concatenate([np.full(pad, x[0]), x, np.full(pad, x[-1])])
    return (oaconvolve if len(y) > 20 * pad else fftconvolve)(y, w, "same")[pad:-pad]


@functools.lru_cache(64)
def _sinc(cut):
    taps, phases = 32, 512
    t = np.arange(taps) - (taps // 2 - 1) - np.arange(phases + 1)[:, None] / phases
    w = np.kaiser(4097, 9.0)
    win = np.interp(t / (taps / 2), np.linspace(-1, 1, 4097), w, 0, 0)
    h = cut * np.sinc(cut * t) * win
    return (h / h.sum(1, keepdims=True)).astype(np.float32)


def read(x, pos):
    """The recording x at the given fractional positions: this is how a note changes its pitch. x is (channels, n)."""
    x = np.atleast_2d(x)
    step = (pos[-1] - pos[0]) / max(1, len(pos) - 1)
    table = _sinc(round(min(1.0, 1 / max(step, 1e-6)) * 50) / 50)
    padded = np.pad(x, ((0, 0), (16, 17)))
    out = np.empty((x.shape[0], len(pos)), np.float32)
    for a in range(0, len(pos), 65536):
        p = pos[a : a + 65536]
        i = np.floor(p).astype(np.int64)
        f = (p - i) * 512
        k = f.astype(np.int64)
        f = (f - k).astype(np.float32)[:, None]
        h = table[k] * (1 - f) + table[np.minimum(k + 1, 512)] * f
        ok = (i >= -1) & (i < x.shape[1])
        idx = np.clip(i, -1, x.shape[1] - 1)[:, None] + 1 + np.arange(32)
        for c in range(x.shape[0]):
            out[c, a : a + 65536] = np.where(ok, (padded[c][idx] * h).sum(1), 0)
    return out


def k_weight(x, rate=SR):
    """The ear's weighting of ITU-R BS.1770, at any rate."""
    f0, g, q = 1681.974450955533, 3.999843853973347, 0.7071752369554196
    k = np.tan(np.pi * f0 / rate)
    vh, vb = 10 ** (g / 20), 10 ** (g / 20 * 0.4996667741545416)
    a0 = 1 + k / q + k * k
    x = lfilter([(vh + vb * k / q + k * k) / a0, 2 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0], [1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0], x)
    f0, q = 38.13547087602444, 0.5003270373238773
    k = np.tan(np.pi * f0 / rate)
    a0 = 1 + k / q + k * k
    return lfilter([1, -2, 1], [1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0], x)


def lufs(x):
    """Integrated loudness of (2, n) at SR, with both gates."""
    y = np.stack([k_weight(c.astype(float)) for c in x])
    e = np.cumsum(np.concatenate([[0], (y**2).sum(0)]))
    n, h = int(0.4 * SR), int(0.1 * SR)
    if y.shape[1] <= n:
        return -0.691 + 10 * np.log10(e[-1] / max(1, y.shape[1]) + 1e-12)
    s = np.arange(0, y.shape[1] - n, h)
    p = (e[s + n] - e[s]) / n
    l = -0.691 + 10 * np.log10(p + 1e-12)
    keep = l > -70
    if not keep.any():
        return -70.0
    rel = -0.691 + 10 * np.log10(p[keep].mean()) - 10
    return float(-0.691 + 10 * np.log10(p[keep & (l > rel)].mean()))


THIRDS = 1000 * 2.0 ** (np.arange(-14, 14) / 3)  # 40 Hz .. 20 kHz


def spectrum(m, rate=SR):
    """Third-octave levels in dB."""
    n = 1 << int(np.ceil(np.log2(len(m))))
    p = np.abs(np.fft.rfft(m * np.hanning(len(m)), n)) ** 2
    f = np.fft.rfftfreq(n, 1 / rate)
    e = np.cumsum(np.concatenate([[0], p]))
    a, b = np.searchsorted(f, THIRDS * 2 ** (-1 / 6)), np.searchsorted(f, THIRDS * 2 ** (1 / 6))
    return 10 * np.log10((e[b] - e[a]) / len(m) + 1e-14)


@functools.lru_cache(512)
def shape_filter(curve):
    """A short filter without pre-ringing that has the given third-octave curve in dB."""
    n = 2048
    f = np.fft.rfftfreq(n, 1 / SR)
    mag = np.interp(np.log2(np.maximum(f, 20)), np.log2(THIRDS), curve) * np.log(10) / 20
    c = np.fft.irfft(mag, n)
    c[1 : n // 2] *= 2
    c[n // 2 + 1 :] = 0
    h = np.fft.irfft(np.exp(np.fft.rfft(c)), n)[:512]
    return h * np.concatenate([np.ones(384), np.hanning(256)[128:]])


# ------------------------------------------------------------------------------------------- the bank

STEP = dict(c=0, d=2, e=4, f=5, g=7, a=9, b=11)


def pitch_name(n):
    return ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"][n % 12] + str(n // 12 - 1)


def pitch_of(name):
    m = re.fullmatch(r"([a-g])([#b]*)(-?\d)", name.lower())
    if not m:
        raise ValueError(f"not a note: {name}")
    return STEP[m[1]] + m[2].count("#") - m[2].count("b") + 12 * (int(m[3]) + 1)


def beating(m, rate):
    """How much a dying note throbs, in dB around its smooth fall."""
    e = db(envelope(m, rate, 0.06))[int(0.15 * rate) : int(2.2 * rate) : 100]
    if len(e) < 200:
        return 0.0
    t = np.linspace(0, 1, len(e))
    return float(np.std(e - np.polyval(np.polyfit(t, e, 3), t)))


def gather(x, rate, struck=False):
    """Two spaced microphones to a centre and a side that add up well.

    Spaced microphones hear one note at slightly different times, which hollows out the sum. So the later one is
    moved back first. Where the two still do not agree, the clearer one is used alone."""
    if x.shape[1] == 1:
        return x[:, 0], np.zeros(len(x))
    l, r = x[:, 0], x[:, 1]
    k = np.argmax(smooth(l**2 + r**2, 0.02, rate))
    a, b = max(0, k - int(0.05 * rate)), min(len(l), k + int(1.2 * rate))
    p, q = l[a:b], r[a:b]
    n = 1 << int(np.ceil(np.log2(2 * len(p))))
    c = np.fft.irfft(np.fft.rfft(p, n) * np.conj(np.fft.rfft(q, n)), n)
    w = int(0.0012 * rate)
    lags = np.arange(-w, w + 1)
    c = c[lags] / (np.sqrt((p**2).sum() * (q**2).sum()) + 1e-12)
    best = int(np.argmax(c - 0.02 * abs(lags) / w))
    if c[best] < 0.35:
        return (l, np.zeros(len(l))) if (p**2).sum() > (q**2).sum() else (r, np.zeros(len(l)))
    r = np.roll(r, lags[best])
    g = np.sqrt((p**2).sum() / (q**2).sum())
    g = np.clip(g, 0.5, 2)
    l, r = l / np.sqrt(g), r * np.sqrt(g)
    if struck:  # one microphone alone, if the note sings more steadily there; the other gives the width
        both, one, two = beating((l + r) / 2, rate), beating(l, rate), beating(r, rate)
        if min(one, two) < both - 0.6:
            return (l, r * 0.35) if one < two else (r, -l * 0.35)
    return (l + r) / 2, (l - r) / 2


def quieten(chs, rate, noise_from):
    """Takes out the steady hiss of the recording, at most 12 dB, learned from where nobody plays."""
    n, h = 2048, 512
    w = np.sqrt(np.hanning(n + 1)[:-1])
    out = []
    for x in chs:
        y = np.pad(x, (n, n + h))
        k = (len(y) - n) // h
        fr = np.lib.stride_tricks.sliding_window_view(y, n)[::h][:k] * w
        z = np.fft.rfft(fr, axis=1)
        p = abs(z) ** 2
        a = min(k - 6, (noise_from + n) // h + 2)
        noise = np.median(p[a : k - 5], 0) / 0.69 if k - 5 - a >= 4 else None
        if noise is None or noise.mean() < 1e-14:
            out.append(x)
            continue
        noise = np.convolve(noise, np.ones(5) / 5, "same")
        s = np.cumsum(np.pad(p, ((3, 2), (0, 0))), 0)
        s = (s[5:] - s[:-5]) / 5
        s = (s[:, :-2] + 2 * s[:, 1:-1] + s[:, 2:]) / 4
        s = np.pad(s, ((0, 0), (1, 1)), "edge")
        s = np.pad(s, ((0, max(0, len(p) - len(s))), (0, 0)), "edge")[: len(p)]
        g = np.maximum(0.25, 1 - 1.6 * noise / (s + 1e-20)) ** 0.8
        fr = np.fft.irfft(z * g, n, axis=1) * w
        y = np.zeros(len(y) + n)
        for j in range(k):
            y[j * h : j * h + n] += fr[j] / 2
        out.append(y[n : n + len(x)])
    return out


def soften_ticks(chs, rate):
    """Tiny ticks (a hair of the bow, a key) lose their top for two thousandths of a second. The tone is untouched."""
    sos = butter(4, 7000 / (rate / 2), "high", output="sos")
    tops = [sosfiltfilt(sos, x) for x in chs]
    j = abs(np.diff(tops[0], 2, append=[0, 0]))
    q = j / (np.sqrt(np.maximum(smooth(j**2, 0.05, rate), 0)) + 1e-9)
    hit = np.zeros(len(j))
    hit[q > 7] = 1
    if not hit.any():
        return chs
    n = int(0.002 * rate)
    hit = np.convolve(hit, np.ones(2 * n + 1), "same") > 0
    mask = np.clip(fftconvolve(hit.astype(float), hann(0.0015, rate), "same"), 0, 1)
    return [x - t * mask * 0.85 for x, t in zip(chs, tops)]


def pitch_track(m, rate, f0, ks):
    """The pitch over time in cents from f0, and how much sound it was read from."""
    t = np.arange(len(m)) / rate
    w = hann(max(0.03, 4 / f0), rate)
    num, den = 0, 1e-15
    for k in range(1, ks + 1):
        if k * f0 > rate / 2.3:
            break
        z = fftconvolve(m * np.exp(-2j * np.pi * k * f0 * t), w, "same")
        d = z[1:] * np.conj(z[:-1])
        num, den = num + np.angle(d) * abs(d) / k, den + abs(d)
    cents = 1200 * np.log2(np.clip(1 + num / den * rate / 2 / np.pi / f0, 0.5, 2))
    return np.append(cents, cents[-1]), np.append(den, den[-1])


def still_pitch(m, rate, f0, ks, reach=60):
    """The pitch of a plucked, struck or very short note in cents from f0, and how far three ways to read it differ:
    the peaks of its partials, the centre of their energy, and the period of the wave while it is loudest."""
    n = 1 << 19
    x = abs(np.fft.rfft(m * np.hanning(len(m)), n))
    peaks, centres, w = [], [], []
    for k in range(1, ks + 1):
        if f0 * k > rate / 2.4:
            break
        a, b = (int(f0 * k * 2 ** (c / 1200) * n / rate) for c in (-reach, reach))
        q = x[a:b] ** 2
        q = np.where(q > q.max() * 0.02, q, 0)
        to_cents = 1200 * np.log2(np.arange(a, b) * rate / n / f0 / k)
        peaks.append(to_cents[int(np.argmax(q))])
        centres.append((q * to_cents).sum() / q.sum())
        w.append(np.sqrt(q.sum()) / k**0.7)

    def middle(c):
        order = np.argsort(c)
        return float(np.array(c)[order][np.searchsorted(np.cumsum(np.array(w)[order]), sum(w) / 2)])

    peak, centre = middle(peaks), middle(centres)
    if ks == 1:  # bars and tines have no regular overtones, so the wave has no clear period
        return centre, abs(peak - centre) / 2
    period = rate / f0
    k = max(1, round(0.004 * rate / period))
    size = int(max(6 * period, 0.03 * rate))
    lags = np.arange(int(k * period * 2 ** (-reach / 1200)) - 1, int(k * period * 2 ** (reach / 1200)) + 3)
    got, how = [], []
    # (after the first 50 ms, in which every plucked string is a little sharp)
    first = int(0.05 * rate) if len(m) > 0.4 * rate else 0
    for a in range(first, min(len(m), int(0.65 * rate)) - size - lags[-1], int(0.01 * rate)):
        u = m[a : a + size]
        v = np.lib.stride_tricks.sliding_window_view(m[a + lags[0] : a + lags[-1] + size], size)
        c = v @ u / np.sqrt((u @ u) * (v**2).sum(1) + 1e-20)
        i = int(np.argmax(c))
        if 0 < i < len(c) - 1 and c[i] > 0.8:
            d = 0.5 * (c[i - 1] - c[i + 1]) / (c[i - 1] - 2 * c[i] + c[i + 1])
            got.append(1200 * np.log2(k * period / (lags[i] + d)))
            how.append(np.sqrt(u @ u))
    if len(got) < 3:
        return centre, abs(peak - centre) / 2
    three = [peak, centre, float(np.average(got, weights=how))]
    return (centre + float(np.median(three))) / 2, float(np.std(three))


def envelope(m, rate, seconds):
    return np.sqrt(np.maximum(smooth(m**2, seconds, rate), 1e-18))


def prepare(path, inst, root, tuned=True):
    """One recording: centred, cleaned, in tune, even. Returns the sound (2, n) and what is known about it."""
    x, rate = sf.read(path, always_2d=True)
    x = x - x.mean(0)
    m, s = gather(x, rate, inst.kind == "struck")
    lowest = 440 * 2 ** ((root - 69) / 12) if tuned else 60
    sos = butter(2, min(0.6 * lowest, 200) / (rate / 2), "high", output="sos")
    m, s = sosfiltfilt(sos, m), sosfiltfilt(sos, s)
    fast = envelope(m, rate, 0.02)
    peak = fast.max()
    info = {}
    f0 = 440 * 2 ** ((root - 69) / 12)
    if inst.kind == "long":
        body = db(fast) > db(np.percentile(fast, 75)) - 10
        first, rel = int(np.argmax(body)), int(len(body) - 1 - np.argmax(body[::-1]))
        m, s = quieten((m, s), rate, min(len(m) - 1, rel + int(0.45 * rate)))
        m, s = soften_ticks((m, s), rate)
        # In tune: the average, and most of the slow drift. The vibrato stays as it was played.
        cents, weight = pitch_track(m, rate, f0, 5)
        weight = weight * (fast > 0.2 * np.median(fast[first:rel]))
        weight[: first] = 0
        weight[rel:] = 0
        slow = smooth(cents * weight, 0.9, rate) / np.maximum(smooth(weight, 0.9, rate), 1e-9 * weight.max())
        a, b = first + int(0.15 * rate), rel - int(0.1 * rate)
        mean = (cents * weight)[a:b].sum() / weight[a:b].sum()
        slow = np.where(np.arange(len(slow)) < a, slow[a], np.where(np.arange(len(slow)) > b, slow[b], slow))
        bend = mean + 0.8 * (np.clip(slow - mean, -30, 30))
        info["was"] = round(float(mean), 1)
        info["vibrato"] = round(float(np.std((cents - slow)[a:b])), 1)
        # Even: slow swells are mostly flattened, so that the score decides about loudness.
        even = envelope(k_weight(m, rate), rate, 0.4)
        mid = np.median(even[first:rel])
        gain = np.clip(mid / even, amp(-12), amp(12)) ** 0.88
        gain = np.where(np.arange(len(gain)) > rel - int(0.2 * rate), gain[max(0, rel - int(0.2 * rate))], gain)
        gain = smooth(gain, 0.1, rate)
        m, s = m * gain, s * gain
        where = np.interp(np.arange(int(len(m) * SR / rate)) * rate / SR, np.arange(len(m)), bend)
        pos = np.concatenate([[0], np.cumsum(2 ** (-where / 1200) * rate / SR)[:-1]])
        pos = pos[pos < len(m) - 1]
        y = read(np.stack([m, s]), pos)
        fast = envelope(y[0], SR, 0.02)
        k = envelope(k_weight(y[0].astype(float)), SR, 0.1)
        body = db(fast) > db(np.percentile(fast, 75)) - 10
        first, rel = int(np.argmax(body)), int(len(body) - 1 - np.argmax(body[::-1]))
        level = float(np.median(k[first:rel]))
        # Where to come in: at the player's own start if it speaks at once, else where the slow swell has arrived.
        d = db(fast) - db(np.median(fast[first:rel]))
        start = int(np.argmax(d > -30))
        there = start + int(np.argmax(d[start:] > -5))
        natural = there - start < int(0.13 * SR)
        entry = max(0, start - int(0.008 * SR)) if natural else start + int(np.argmax(d[start:] > -11))
        # New strokes of the bow inside the recording are other good places to come in.
        dip = d - db(1) - smooth(d, 0.6) < -8
        strokes = []
        i = first + int(0.6 * SR)
        while i < rel - int(1.2 * SR):
            if dip[i] and inst.glide > 0.05:
                j = i + int(np.argmin(d[i : i + int(0.25 * SR)]))
                strokes.append(j)
                i = j + int(1.0 * SR)
            i += 48
        info.update(entry=int(entry), natural=bool(natural), there=int(max(there, entry)), sus=int(max(there, entry) + 0.12 * SR), rel=int(rel), strokes=strokes)
        a = info["sus"]
        info["spectrum"] = spectrum(y[0][a : min(rel, a + int(1.6 * SR))]).round(2).tolist()
    else:
        d = db(fast)
        noise_from = int(len(m) * 0.93)
        if d[-int(0.05 * rate)] < d.max() - 30 and len(m) > rate:
            m, s = quieten((m, s), rate, noise_from)
        on = int(np.argmax(abs(m) > 0.02 * abs(m).max()))
        on = max(0, on - int(0.004 * rate))
        m, s = m[on:], s[on:]
        cents = 0.0
        if tuned:
            loud = envelope(m, rate, 0.006)
            a = int(np.argmax(loud > loud.max() * 0.45)) + int(0.012 * rate)
            b = min(len(m), a + int((0.22 if inst.short_note else 0.75) * rate))
            cents, spread = still_pitch(m[a:b], rate, f0, inst.partials)
            info["spread"] = round(spread, 1)
            info["was"] = round(cents, 1)
        pos = np.arange(0, len(m) - 1, 2 ** (-cents / 1200) * rate / SR)
        y = read(np.stack([m, s]), pos)
        if inst.sing:
            for _ in range(2):  # unison strings that throb against each other: fill the hollows of the throb
                e = db(envelope(k_weight(y[0].astype(float)), SR, 0.05))
                line = smooth(e, 0.9)
                line = np.maximum(line, smooth(np.maximum(e, line), 0.9))
                fill = np.clip(line - e, -2, 10) * ramp((np.arange(len(e)) / SR - 0.1) / 0.15) * ramp((e - e.max() + 55) / 12)
                y = y * amp(smooth(fill, 0.03) * 0.8).astype(np.float32)
            fall = db(envelope(k_weight(y[0].astype(float)), SR, 0.25))
            top = int(np.argmax(fall[: SR // 2]))
            fall = np.where(np.arange(len(fall)) < top, 0, np.minimum.accumulate(fall) - fall[top])
            live = fall > -38  # no more lifting where only the room is left
            lift = np.minimum(-fall * inst.sing, 12)
            lift = np.where(live, lift, lift[live][-1] if live.any() else 0)
            y = y * amp(smooth(lift, 0.3) - smooth(lift, 0.3)[0]).astype(np.float32)
        k = envelope(k_weight(y[0].astype(float)), SR, 0.3)
        level = float(k.max())
        d = db(envelope(y[0], SR, 0.006))
        there = int(np.argmax(d > d.max() - 7))
        # The end: fade out where the sound sinks into the noise.
        slow = db(envelope(y[0], SR, 0.15))
        floor = np.median(slow[-int(0.1 * SR) :])
        step = db(2**-15) + 9 if sf.info(path).subtype == "PCM_16" else -120  # below this only the steps of the file are left
        live = np.flatnonzero(slow > max(floor + 7, slow.max() - 66, step))
        end = min(len(slow), int(live[-1]) + int(0.05 * SR)) if len(live) else len(slow)
        fade = min(int(0.6 * SR), end // 3)
        y = y[:, :end]
        y[:, -fade:] *= np.cos(np.linspace(0, np.pi / 2, fade)) ** 2
        y[:, : int(0.001 * SR)] *= np.linspace(0, 1, int(0.001 * SR))
        info.update(entry=0, there=there, rel=end, sus=there, strokes=[], natural=True)
        info["spectrum"] = spectrum(y[0][there : there + int(0.5 * SR)]).round(2).tolist()
    side = db(np.sqrt((y[1] ** 2).mean())) - db(np.sqrt((y[0] ** 2).mean()))
    y[1] *= min(1.0, amp(inst.width - side))
    y *= REF / level
    info.update(level=round(float(db(level)), 2), side=round(float(side), 1), seconds=round(y.shape[1] / SR, 2))
    # Clicks: a jump far beyond what the sound does around it.
    j = abs(np.diff(sosfilt(butter(4, 9000 / (SR / 2), "high", output="sos"), y[0]), 2))
    a = info["sus"] + int(0.1 * SR)
    j = j[a : info["rel"] - int(0.05 * SR)]
    if len(j) > SR // 2:
        loc = np.sqrt(np.maximum(smooth(j**2, 0.05), 0)) + 1e-7
        info["click"] = round(float((j / loc).max()), 1)
    return y.astype(np.float32), info


def build_bank():
    BANK.mkdir(parents=True, exist_ok=True)
    files = sorted(p.relative_to(SAMPLES).as_posix() for p in SAMPLES.rglob("*.wav"))
    bank = {}
    jobs = [(name, i, i.layers, True) for name, i in INST.items()]
    jobs += [("wood/" + name, WOOD_SEAT, layers, False) for name, layers in WOOD.items()]
    for name, inst, layers, tuned in jobs:
        zones = []
        for li, (rx, at) in enumerate(layers):
            for f in files:
                if not f.startswith(inst.lib + "/") or not re.search(rx, f) or re.search(inst.drop, f):
                    continue
                m = re.search(r"_([A-G])(#?)(-?\d)(?=[_.])", f.rsplit("/", 1)[1])
                root = STEP[m[1].lower()] + len(m[2]) + 12 * (int(m[3]) + 1) + inst.octave if tuned else 60
                y, info = prepare(SAMPLES / f, inst, root, tuned)
                key = f"{name.replace('/', '-')}-{li}-{root}-{len(zones)}.npy"
                np.save(BANK / key, y)
                if not tuned:
                    info["hz"] = main_pitch(y[0])
                zones.append(dict(file=f, key=key, root=root, layer=li, at=at, **info))
        # Leave out takes that do not settle on one pitch, as long as another take is close by.
        for z in sorted(zones, key=lambda z: -z.get("spread", 0)):
            near = [y for y in zones if y is not z and abs(y["root"] - z["root"]) <= (1 if z["spread"] < 9 else 4)] if z.get("spread", 0) > 6 else []
            if near and min(y["spread"] for y in near) < z["spread"]:
                zones.remove(z)
                print(f"  left out ({z['spread']} cents of doubt): {z['file'].rsplit('/', 1)[1]}")
        if not zones:
            raise SystemExit(f"no recordings for {name}")
        bright = brightness(zones, len(layers))
        if tuned and inst.partials > 1:  # bars and tines are nearly pure tones, there is nothing to even out
            even_tone(zones, bright)
        bank[name] = dict(zones=zones, bright=bright)
        print(f"{name:16s} {len(zones):3d} recordings, clicks up to {max(z.get('click', 0) for z in zones)}", flush=True)
    # The real sound of a key coming up, kept at its true loudness beside the soft notes.
    ups = []
    for f in files:
        m = re.search(r"Knight/Releases/Player_rel_rr1_([A-G])(#?)(-?\d)", f)
        if m:
            root = STEP[m[1].lower()] + len(m[2]) + 12 * (int(m[3]) + 1) + 12
            y, info = prepare(SAMPLES / f, INST["piano"], root, False)
            near = min((z for z in bank["piano"]["zones"] if z["layer"] == 0), key=lambda z: abs(z["root"] - root))
            y *= amp(info["level"] - near["level"])
            key = f"piano-up-{root}.npy"
            np.save(BANK / key, y)
            ups.append(dict(key=key, root=root, under=round(info["level"] - near["level"], 1)))
    bank["piano"]["ups"] = ups
    (BANK / "bank.json").write_text(json.dumps(bank))


def main_pitch(m):
    a = m[int(0.004 * SR) : int(0.15 * SR)]
    n = 1 << 17
    p = abs(np.fft.rfft(a * np.hanning(len(a)), n)) * (np.fft.rfftfreq(n, 1 / SR) > 90)
    return round(float(np.argmax(p) * SR / n), 1)


def even_tone(zones, bright):
    """A curve for each recording that brings its brightness closer to a straight line over the range, so that a
    melody does not change its colour at every key. The loud recordings are led to where the soft ones arrive when
    they are played louder, so that the change from one to the other cannot be heard."""
    rule, w = np.array(bright), ear()

    def centre(c):
        e = 10 ** ((c + w) / 10)
        return np.log2((e * THIRDS).sum() / e.sum()) * 12

    tilt = np.clip(np.log2(THIRDS / 1000), -2.5, 3)
    t = np.linspace(-6, 6, 241)
    line = None
    for layer in sorted({z["layer"] for z in zones}):
        zs = [z for z in zones if z["layer"] == layer]
        r = np.array([z["root"] for z in zs])
        if len(set(r)) < 4 and line is None:
            return
        at = zs[0]["at"]
        meet = at if line is None else (at + line[1]) / 2
        spec = [np.array(z["spectrum"]) + rule * np.clip((meet - at) / 10, -1.1, 0.9) for z in zs]
        c = np.array([centre(x) for x in spec])
        if line is None:
            keep = np.ones(len(r), bool)
            for _ in range(3):
                fit = np.polyfit(r[keep], c[keep], 1)
                off = abs(c - np.polyval(fit, r))
                keep = off < max(2.0, 1.8 * np.std(off[keep]))
            goal, part = np.polyval(fit, r), 0.75
        else:
            goal, part = np.polyval(line[0], r) + line[2] * (meet - line[1]) / 10, 0.9
        for z, x, have, want in zip(zs, spec, c, c + part * (goal - c)):
            got = np.array([centre(x + k * tilt) for k in t])
            z["even"] = (tilt * t[int(np.argmin(abs(got - want)))]).round(2).tolist()
        if line is None:  # where this line goes when the notes are played 10 dB louder
            up = np.mean([centre(x + np.array(z["even"]) + rule * 0.5) - centre(x + np.array(z["even"])) for z, x in zip(zs, spec)]) * 2
            line = (fit, at, up)


def brightness(zones, layers):
    """How the sound opens up for each 10 dB of loudness: measured between soft and loud recordings of the same
    note. Instruments with one layer get a mild general rule."""
    rule = np.clip(1.5 * np.log2(THIRDS / 700), -1.5, 7)
    if layers < 2:
        return rule.round(2).tolist()
    diffs = []
    top = max(z["layer"] for z in zones)
    for z in zones:
        for y in zones:
            if z["layer"] == 0 and y["layer"] == top and abs(z["root"] - y["root"]) <= 1:
                d = np.array(y["spectrum"]) - z["spectrum"] - (y["level"] - z["level"])
                d = d / (y["at"] - z["at"]) * 10
                loud = np.array(y["spectrum"]) > max(y["spectrum"]) - 55
                diffs.append(np.where(loud, d, np.nan))
    if len(diffs) < 3:
        return rule.round(2).tolist()
    import warnings

    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        d = np.nanmedian(np.array(diffs), 0)
    d = np.where(np.isnan(d), rule, d)
    d = np.convolve(np.pad(d, 3, "edge"), np.hanning(9)[1:-1] / np.hanning(9).sum(), "valid")
    return np.clip(d, -1, 14).round(2).tolist()


@functools.lru_cache(1)
def bank():
    return json.loads((BANK / "bank.json").read_text())


@functools.lru_cache(48)
def sound(key):
    return np.load(BANK / key, mmap_mode="r")


# ------------------------------------------------------------------------------------------- one player


class Player:
    """Plays one part, note by note, into a stereo track."""

    def __init__(self, name, seconds, rng, tight=False):
        self.name, self.rng, self.tight = name, rng, tight
        self.wood = name == "wood"
        self.inst = WOOD_SEAT if self.wood else INST[name]
        self.out = np.zeros((2, int(seconds * SR)), np.float32)
        self.at = {}  # the loudness layer in use, kept as long as it fits
        self.last = {}  # which recordings were used lately, so that no two notes in a row are the same one

    # choosing a recording ------------------------------------------------------------------------------

    def zone(self, pitch, level, name=None):
        name = name or self.name
        zones = bank()[name]["zones"]
        ats = sorted({z["at"] for z in zones})

        def cost(z):
            shift = abs(z["root"] - pitch) if not name.startswith("wood/") else 0
            c = shift + max(0, shift - 3) * 2 + abs(z["at"] - level) * (0.42 if len(ats) > 1 else 0)
            c -= 1.6 if len(ats) > 1 and self.at.get(name) == z["at"] else 0
            used = self.last.get(z["key"], 99)
            return c + (3.2 if used == 0 else 1.2 if used == 1 else 0)

        z = min(zones, key=cost)
        for k in list(self.last):
            self.last[k] += 1
        self.last[z["key"]] = 0
        self.at[name] = z["at"]
        return z

    def colour(self, y, z, levels, name=None):
        """Opens or closes the sound to fit the loudness. `levels` is one number, or a curve as long as y."""
        rule = np.array(bank()[name or self.name]["bright"])
        lo, hi = float(np.min(levels)), float(np.max(levels))

        def at(level):
            c = rule * np.clip((level - z["at"]) / 10, -1.1, 0.9) + np.array(z.get("even", 0))
            if abs(c).max() < 0.4:
                return y
            # The loudness itself is set elsewhere, so the filter must not change it.
            s = np.array(z["spectrum"]) + ear()
            c = c - 10 * np.log10((10 ** ((s + c) / 10)).sum() / (10 ** (s / 10)).sum())
            h = shape_filter(tuple(np.clip(c, -24, 12).round(1)))
            return fftconvolve(y, h[None], axes=1)[:, : y.shape[1]].astype(np.float32)

        if hi - lo < 1.0:
            return at((lo + hi) / 2)
        w = ((levels - lo) / (hi - lo)).astype(np.float32)
        return at(lo) * (1 - w) + at(hi) * w

    def seat(self, y, at, pan=None):
        """Puts centre and side into the stereo track. The nearer side is a hair earlier, but so little that both
        sides still add up on a single loudspeaker."""
        pan = self.inst.pan if pan is None else pan
        angle = (pan * 0.8 + 1) * np.pi / 4
        for c, (g, sign) in enumerate(((np.cos(angle), 1), (np.sin(angle), -1))):
            late = int(max(0, pan * (1 if c == 0 else -1)) * 0.0001 * SR)
            v = (y[0] + sign * y[1]) * g * 1.414
            a = at + late
            b0 = max(0, -a)
            n = min(len(v) - b0, self.out.shape[1] - a - b0)
            if n > 0:
                self.out[c, a + b0 : a + b0 + n] += v[b0 : b0 + n]

    def gain(self, pitch):
        return self.inst.level + self.inst.slope * (pitch - 72) / 12

    # struck and plucked --------------------------------------------------------------------------------

    def strike(self, t, pitch, level, until=None, damp=None, name=None, ups=False, tune=None):
        """tune: the note that a block or a clave should sound, from its own strongest tone. until: when the sound is stopped, None if it rings to its end."""
        name = name or self.name
        inst = INST.get(name, self.inst)
        z = self.zone(pitch, level, name)
        cents = 0 if self.tight else self.rng.normal(0, 0.8)
        rate = 2 ** ((pitch - z["root"] + cents / 100) / 12)
        if tune is not None:
            rate = float(np.clip(440 * 2 ** ((tune - 69) / 12) / z["hz"], 0.5, 2))
        n = int(z["rel"] / rate)
        begin = int(t * SR - z["there"] / rate)
        damp = damp or inst.damp or 0.09
        if until is not None:
            n = min(n, max(int(0.02 * SR), int((until + damp * 5) * SR) - begin))
        y = read(sound(z["key"]), np.arange(n) * rate)
        y = self.colour(y, z, level, name)
        y = y * amp(level + inst.level + inst.slope * (pitch - 72) / 12)
        y[:, -min(n, 240) :] *= np.linspace(1, 0, min(n, 240))
        if until is not None:
            k = np.arange(n) + begin - until * SR
            low = 1.0 + max(0, (55 - pitch) / 24)  # long strings take longer to stop
            y = y * np.where(k < 0, 1, np.exp(-np.maximum(k, 0) / (damp * low * SR))) ** (1 - np.exp(-np.maximum(k, 0) / (0.02 * SR)))
        pan = inst.pan
        if name == "piano":
            pan += np.clip((pitch - 62) / 40, -0.7, 0.7) * 0.22
        self.seat(y, begin, pan)
        if ups and until is not None and until - t < 6:
            u = min(bank()["piano"]["ups"], key=lambda u: abs(u["root"] - pitch))
            fall = amp(-6 * max(0, until - t))
            v = np.array(sound(u["key"])) * amp(min(level, -7) + inst.level - 10) * fall
            self.seat(v, int((until + 0.004) * SR), pan)

    # blown and bowed -----------------------------------------------------------------------------------

    def line(self, notes, level_at):
        """A slurred group. notes: (start, end, pitch, extra dB, cents). level_at(times) gives dB."""
        inst = self.inst
        plan = []
        for i, (t0, t1, pitch, extra, cents) in enumerate(notes):
            mid = float(level_at(np.array([(t0 + t1) / 2]))[0]) + extra
            z = self.zone(pitch, mid)
            rate = 2 ** ((pitch - z["root"] + cents / 100) / 12)
            need = (t1 - t0 + 0.1) * SR * rate
            if i == 0:
                spots = [z["entry"]] + z["strokes"]
                ends = z["strokes"] + [z["rel"]]
                fit = [s for s, e in zip(spots, ends) if e - s > need] or [z["entry"]]
                begin = fit[int(self.rng.integers(len(fit)))]
                own = begin == z["entry"] and z["natural"]
                rise = (z["there"] - z["entry"]) / rate if begin == z["entry"] else 0.05 * SR
                rise = np.clip(rise, 0, 0.12 * SR)
            else:
                room = z["rel"] - z["sus"] - need
                begin = z["sus"] + (self.rng.random() * min(room, 0.5 * SR) if room > 0 else 0)
                own, rise = False, 0
            plan.append((z, rate, begin, own, rise))
        for i, (t0, t1, pitch, extra, cents) in enumerate(notes):
            z, rate, begin, own, rise = plan[i]
            step = abs(pitch - notes[i - 1][2]) if i else 0
            x_in = (0.05 + inst.glide * 0.8) if i else 0
            nxt = notes[i + 1] if i + 1 < len(notes) else None
            x_out = (0.05 + inst.glide * 0.8) if nxt else 0
            a = int(t0 * SR - (x_in / 2 * SR if i else rise))
            b = int((t1 + x_out / 2) * SR)
            n = max(b - a, int(0.03 * SR))
            tt = (np.arange(n) + a) / SR
            # The pitch path: a small, quick slide at each slurred step, shared by both notes.
            bend = np.zeros(n)
            reach = 0.55 if inst.glide > 0.04 else 0.35
            if i and step:
                d = np.clip(notes[i - 1][2] - pitch, -reach, reach)
                bend += d * (1 - ramp((tt - t0) / inst.glide + 0.5))
            if nxt and nxt[2] != pitch:
                d = np.clip(nxt[2] - pitch, -reach, reach)
                bend += d * ramp((tt - t1) / inst.glide + 0.5)
            pos = begin + np.concatenate([[0], np.cumsum(rate * 2 ** (bend / 12))[:-1]])
            y = self.hold(z, pos)
            fall = None
            if not nxt and self.name != "clarinet":
                y, fall = self.let_go(z, y, pos, rate)
                n = y.shape[1]
                tt = (np.arange(n) + a) / SR
            # Loudness: the phrase from the score, and a slight life inside each long note.
            lev = level_at(np.minimum(tt, t1)) + extra
            u = np.clip((tt - t0) / max(t1 - t0, 1e-3), 0, 1)
            long = np.clip((t1 - t0 - 0.7) / 1.5, 0, 1)
            lev = lev + long * (1.3 * np.sin(np.pi * u**0.8) - 1.6 * u**3)
            y = self.colour(y, z, lev)
            env = amp(lev + self.gain(pitch))
            k = np.arange(n) / SR
            if i:
                env *= np.sin(ramp(k / x_in) * np.pi / 2)
            else:
                env *= ramp(k / 0.004) if own else ramp(k / max(0.045, inst.glide * 1.3)) ** 0.8
            if nxt:
                env *= np.cos(ramp((k - (n / SR - x_out)) / x_out) * np.pi / 2)
            elif fall is None:
                env *= 1 - ramp((k - (n / SR - 0.09)) / 0.09)
            self.seat(y * env.astype(np.float32), a)

    def hold(self, z, pos):
        """Reads a long note. If it must last longer than the player held it, he quietly takes it up again."""
        snd = sound(z["key"])
        end = z["rel"] - 0.1 * SR
        if pos[-1] <= end:
            return read(snd, pos)
        x = int(0.3 * SR)
        cut = int(np.searchsorted(pos, end))
        if cut < x + 10:
            return read(snd, pos)
        back = z["sus"] + int(0.5 * SR)
        a = np.array(snd[0][int(pos[cut - x]) : int(pos[cut - x]) + 4096])
        look = np.array(snd[0][back : back + 4096 + 2400])
        back += int(np.argmax(np.correlate(look, a, "valid")))
        first = read(snd, pos[:cut])
        rest = self.hold(z, pos[cut - x :] - pos[cut - x] + back)
        w = ramp(np.arange(x) / x)
        out = np.zeros((2, len(pos)), np.float32)
        out[:, :cut] = first
        out[:, cut - x : cut] *= np.cos(w * np.pi / 2)
        rest[:, :x] *= np.sin(w * np.pi / 2)
        out[:, cut - x :] += rest
        return out

    def let_go(self, z, y, pos, rate):
        """Joins the player's own ending to the note, in step with the wave."""
        snd = sound(z["key"])
        x = int(0.035 * SR)
        n = y.shape[1]
        if n < x + 100:
            return y, None
        want = z["rel"] - int(0.02 * SR)
        probe = y[0][n - x :]
        near = read(np.array(snd[0][want - 2400 : want + 2400 + 2 * x]), np.arange(0, 2400 + x) * rate)[0]
        c = np.correlate(near, probe, "valid")
        e = np.sqrt(np.convolve(near**2, np.ones(x), "valid")[: len(c)]) + 1e-9
        j = int(np.argmax(c / e))
        start = want - 2400 + j * rate
        m = int((snd.shape[1] - start) / rate) - 2
        # Trim bow resets. The clarinet fades before its noisy key release.
        release = {"cello": 0.25, "viola": 0.26}.get(self.name, 1.6)
        m = min(m, int(release * SR))
        tail = read(snd, start + np.arange(m) * rate)
        g = np.sqrt((probe**2).mean() / ((tail[0][:x] ** 2).mean() + 1e-12))
        tail *= np.clip(g, 0.35, 2.0)
        w = ramp(np.arange(x) / x)
        out = np.zeros((2, n - x + m), np.float32)
        out[:, :n] = y
        out[:, n - x : n] *= 1 - w
        tail[:, :x] *= w
        fade = min(m // 2, int(0.15 * SR))
        tail[:, -fade:] *= 1 - ramp(np.arange(fade) / fade)
        out[:, n - x :] += tail
        return out, True


def ramp(u):
    u = np.clip(u, 0, 1)
    return u * u * (3 - 2 * u)


@functools.lru_cache(1)
def ear():
    """The K-weighting as a curve over the third octaves."""
    x = np.zeros(8192)
    x[0] = 1
    h = 20 * np.log10(abs(np.fft.rfft(k_weight(x))))
    return np.interp(THIRDS, np.fft.rfftfreq(8192, 1 / SR), h)


# ------------------------------------------------------------------------------------------- the score


@dataclasses.dataclass
class Note:
    beat: float
    beats: float
    pitches: list
    mark: float = 0.0  # dB from the dynamics
    slur: int = -1
    phrase: int = 0
    flags: str = ""
    art: str = ""
    roll: int = 0
    graces: list = dataclasses.field(default_factory=list)
    breath: bool = False
    where: str = ""


@dataclasses.dataclass
class Part:
    name: str
    inst: str
    opts: dict
    notes: list = dataclasses.field(default_factory=list)
    marks: list = dataclasses.field(default_factory=list)  # (beat, dB)
    pedal: list = dataclasses.field(default_factory=list)  # (beat, down?)
    beats: float = 0.0


@dataclasses.dataclass
class Score:
    head: dict
    parts: list
    beats_in_bar: float
    pickup: float


def number(text):
    return float(fractions.Fraction(text))


TOKEN = re.compile(
    r"\s*(?:(?P<bar>\|)|(?P<slur>[()])|(?P<breath>,)|(?P<hair>[<>])|(?P<pedal>&0?)|@(?P<art>\w+)"
    r"|(?P<mark>ppp|pp|p|mp|mf|ff|f)(?=[\s|()<>,&]|$)|\{(?P<grace>[^}]*)\}"
    r"|(?P<roll>[/\\])?\[(?P<chord>[^\]]*)\](?P<ce>[*!?=~]*)(?P<cd>:[\d./]+)?(?P<cf>[*!?=~]*)"
    r"|(?P<tie>_|r)(?P<td>:[\d./]+)?(?=[\s|()<>,&]|$)"
    r"|(?P<note>[a-g][#b]*-?\d|[a-z]+\d?(?:=[a-g][#b]*\d|[+-]\d+)?)(?P<ne>[*!?=~]*)(?P<nd>:[\d./]+)?(?P<nf>[*!?=~]*))"
)


def parse(text, where="score"):
    head = dict(title="", tempo="1=72", meter="4/4", lead="", room="1", life="1", seed="1", lufs="-18", ride="0.35", pickup="0", tail="3", rubato="1", lockbars="0")
    parts, part, state = [], None, None
    for no, raw in enumerate(text.splitlines(), 1):
        line = re.sub(r"(^|\s)#.*", "", raw).strip()
        if not line:
            continue
        m = re.fullmatch(r"\[(([a-z]+)(?:\.[a-z]+)?\d?)\]\s*(.*)", line)
        if m:
            inst = m[1].rstrip("0123456789")  # [piano.left] and [flute2] are the piano and the flute
            inst = inst if inst in INST else m[2]
            if inst != "wood" and inst not in INST:
                raise SystemExit(f"{where}:{no}: no instrument called {inst}")
            opts = {k: float(v) for k, v in (o.split("=") for o in m[3].split())}
            part = Part(m[1], inst, opts)
            parts.append(part)
            state = dict(beat=0.0, dur=1.0, mark=MARKS["mp"], slur=-1, slurs=0, phrase=0, art="", graces=[], bar=1, start=0.0, hair=None)
            continue
        if part is None:
            k, _, v = line.partition(" ")
            if k not in head:
                raise SystemExit(f"{where}:{no}: {k!r} is not a setting")
            head[k] = v.strip()
            continue
        try:
            parse_line(line, part, state, head, f"{where}:{no}")
        except (ValueError, IndexError) as e:
            raise SystemExit(f"{where}:{no}: {e}")
    num, den = head["meter"].split("/")
    return Score(head, [p for p in parts], int(num) * 4 / int(den), number(head["pickup"]))


def parse_line(line, part, s, head, where):
    num, den = head["meter"].split("/")
    full, pickup = int(num) * 4 / int(den), number(head["pickup"])
    i = 0
    while i < len(line):
        if line[i:].strip() == "":
            break
        m = TOKEN.match(line, i)
        if not m:
            raise SystemExit(f"{where}: cannot read {line[i:].split()[0]!r}")
        i = m.end()
        g = m.groupdict()
        if g["bar"]:
            have = s["beat"] - s["start"]
            want = pickup if s["bar"] == 1 and pickup else full
            if abs(have - want) > 1e-6 and have > 0:
                raise SystemExit(f"{where}: bar {s['bar'] - (1 if pickup else 0)} of {part.name} has {have:g} beats, not {want:g}")
            if have > 0:
                s["bar"] += 1
                s["start"] = s["beat"]
        elif g["slur"]:
            if g["slur"] == "(":
                s["slurs"] += 1
                s["slur"] = s["slurs"]
            else:
                s["slur"] = -1
        elif g["breath"]:
            s["phrase"] += 1
            if part.notes:
                part.notes[-1].breath = True
        elif g["hair"]:
            s["hair"] = (s["beat"], s["mark"], g["hair"])
            part.marks.append((s["beat"], s["mark"]))
        elif g["mark"]:
            new = MARKS[g["mark"]]
            if not s["hair"] and part.marks:
                part.marks.append((s["beat"] - 1e-3, s["mark"]))
            part.marks.append((s["beat"], new))
            s["mark"], s["hair"] = new, None
        elif g["pedal"]:
            part.pedal.append((s["beat"], g["pedal"] == "&"))
        elif g["art"]:
            s["art"] = "" if g["art"] in ("arco", "long") else g["art"]
        elif g["grace"] is not None:
            s["graces"] = [pitch_of(x) for x in g["grace"].split()]
        else:
            dur = g["cd"] or g["td"] or g["nd"]
            if dur:
                s["dur"] = number(dur[1:])
            d = s["dur"]
            if g["tie"] == "_":
                part.notes[-1].beats += d
            elif g["tie"] == "r":
                if d >= 1:
                    s["phrase"] += 1
            else:
                if g["chord"] is not None:
                    pitches = [pitch_of(x) if part.inst != "wood" else x for x in g["chord"].split()]
                elif part.inst == "wood":
                    pitches = [g["note"]]
                else:
                    pitches = [pitch_of(g["note"])]
                for q in pitches:
                    if part.inst == "wood":
                        if re.match(r"[a-z]+\d?", q)[0] not in WOOD:
                            raise SystemExit(f"{where}: no sound called {q}")
                    elif not INST[part.inst].low <= q <= INST[part.inst].high:
                        raise SystemExit(f"{where}: {pitch_name(q)} is outside the {part.inst}")
                part.notes.append(Note(s["beat"], d, pitches, s["mark"], s["slur"], s["phrase"], "".join(g[k] or "" for k in ("ce", "cf", "ne", "nf")), s["art"], {"/": 1, "\\": -1}.get(g["roll"], 0), s["graces"], False, where))
                s["graces"] = []
            s["beat"] += d
            part.beats = max(part.beats, s["beat"])


class Clock:
    """Turns beats into seconds: the tempo curve of the score, and the breathing of the phrases."""

    def __init__(self, score, length):
        self.grid = np.arange(0, length + 8, 1 / 32)
        bar, pick = score.beats_in_bar, score.pickup

        def beat(text):
            b = float(text)
            return max(0.0, (b - 1) * bar + pick) if b >= 1 else 0.0

        pts = []
        extra = np.zeros(len(self.grid))
        for item in score.head["tempo"].split():
            if m := re.fullmatch(r"([\d.]+)([=~])([\d.]+)", item):
                b, v = beat(m[1]), float(m[3])
                if m[2] == "=" and pts:
                    pts.append((b - 1e-6, pts[-1][1]))
                pts.append((b, v))
            elif m := re.fullmatch(r"([\d.]+)\+([\d.]+)", item):  # a hold, in seconds
                extra[min(len(extra) - 1, int(beat(m[1]) * 32))] += float(m[2])
            else:
                raise SystemExit(f"tempo: cannot read {item!r}")
        bpm = np.interp(self.grid, [p[0] for p in pts], [p[1] for p in pts])
        # Breathing: a phrase moves on a little and settles at its end.
        lead = next((p for p in score.parts if p.name == score.head["lead"]), score.parts[0] if score.parts else None)
        push = np.ones(len(self.grid))
        r = float(score.head["rubato"])
        if lead and r:
            for ph in sorted({n.phrase for n in lead.notes}):
                ns = [n for n in lead.notes if n.phrase == ph]
                a, b = ns[0].beat, ns[-1].beat + ns[-1].beats
                if b - a < 2:
                    continue
                u = np.clip((self.grid - a) / (b - a), 0, 1)
                inside = (self.grid >= a) & (self.grid < b)
                u = np.clip(u, 0, 1)
                push[inside] *= (1 + r * (0.035 * np.sin(np.pi * u**0.9) - 0.075 * np.maximum(0, (u - 0.75) / 0.25) ** 1.5))[inside]
        w = np.hanning(33)
        push = np.convolve(np.pad(push, 16, "edge"), w / w.sum(), "valid")
        self.sec = np.concatenate([[0], np.cumsum(60 / (bpm * push) / 32 + extra)[:-1]])
        if r and int(score.head["lockbars"]):
            # Borrow time only within a bar. Return it at the next cue point.
            nominal = np.concatenate([[0], np.cumsum(60 / bpm / 32 + extra)[:-1]])
            edges = np.unique(np.r_[0., np.arange(pick, self.grid[-1], bar), self.grid[-1]])
            played = np.interp(edges, self.grid, self.sec)
            target = np.interp(edges, self.grid, nominal)
            self.sec = np.interp(self.sec, played, target)

    def __call__(self, beat):
        return np.interp(beat, self.grid, self.sec)


def perform(score, only=None, tight=False):
    """Every part as a stereo track, without the room: {name: (sound, part)}, and the length in seconds."""
    seconds, parts = players(score, only, tight)
    return {part.name: (out, part) for out, part in parts}, seconds


def players(score, only=None, tight=False):
    """The parts one after the other, so that only one is in memory."""
    life = 0.0 if tight else float(score.head["life"])
    if tight:
        score.head["rubato"] = "0"
    length = max([p.beats for p in score.parts] + [1])
    clock = Clock(score, length)
    lead_in = 0.35
    seconds = float(clock(length)) + lead_in + float(score.head["tail"])

    def each():
        for pi, part in enumerate(score.parts):
            if only and part.name not in only:
                continue
            rng = np.random.default_rng([int(score.head["seed"]), pi])
            player = Player(part.inst, seconds, rng, tight)
            play_part(part, player, score, clock, lead_in, life, rng, seconds)
            yield player.out, part

    return seconds, each()


def play_part(part, player, score, clock, lead_in, life, rng, seconds):
    inst = player.inst
    notes = part.notes
    if not notes:
        return
    marks = sorted(part.marks) or [(0, notes[0].mark)]
    mb, mv = np.array([m[0] for m in marks]), np.array([m[1] for m in marks])
    # The arch of each phrase: it grows towards its middle and comes to rest.
    phrases = {}
    for n in notes:
        phrases.setdefault(n.phrase, []).append(n)
    arch = np.zeros(len(clock.grid))
    for ns in phrases.values():
        a, b = ns[0].beat, max(n.beat + n.beats for n in ns)
        if b - a >= 2:
            u = np.clip((clock.grid - a) / (b - a), 0, 1)
            inside = (clock.grid >= a) & (clock.grid < b)
            arch[inside] += (1.8 * np.sin(np.pi * u**0.85) - 1.0)[inside] * life
    w = np.hanning(35)
    arch = np.convolve(np.pad(arch, 17, "edge"), w / w.sum(), "valid")

    def level_beat(b):
        return np.interp(b, mb, mv) + np.interp(b, clock.grid, arch)

    drift = 0.0
    timing, loose = {}, []
    for n in notes:
        drift = 0.7 * drift + rng.normal(0, 0.0045) * inst.human * life
        timing[id(n)] = lead_in + float(clock(n.beat)) + np.clip(drift, -0.014, 0.014)
        ph = phrases[n.phrase]
        tops = [max(q.pitches) if not isinstance(q.pitches[0], str) else 60 for q in ph]
        here = max(n.pitches) if not isinstance(n.pitches[0], str) else 60
        contour = np.clip((here - np.mean(tops)) * 0.14, -1.6, 1.6)
        loose.append(life * (contour + rng.normal(0, 0.45)))
    pos_in_bar = [((n.beat - score.pickup) % score.beats_in_bar) for n in notes]

    def extra(k, n):
        e = loose[k]
        if inst.kind == "struck":
            e += life * (0.7 if pos_in_bar[k] < 0.02 else -0.9 if abs(pos_in_bar[k] % 1) > 0.02 else 0)
        return e + (3.0 if "!" in n.flags else 0) + (-5.0 if "?" in n.flags else 0)

    struck = inst.kind == "struck"
    if struck:
        pedal = sorted(b for p in score.parts if p.inst == part.inst for b in p.pedal)  # one foot for both hands
        ptimes = [(lead_in + float(clock(b)), d) for b, d in pedal]
        lifts = [t + 0.03 for t, _ in ptimes]
        spans = [(ptimes[i][0], lifts[i + 1] if i + 1 < len(ptimes) else seconds + 9) for i in range(len(ptimes)) if ptimes[i][1]]
        plays = []
        for k, n in enumerate(notes):
            t = timing[id(n)]
            off = lead_in + float(clock(n.beat + n.beats))
            lev = float(level_beat(n.beat)) + extra(k, n)
            ps = n.pitches if isinstance(n.pitches[0], str) else sorted(n.pitches)
            if n.roll:
                gap = min(0.075, 0.5 * (off - t) / len(ps))
                times = np.arange(len(ps)) * gap * (1 + 0.1 * np.arange(len(ps)))
                times = (times if n.roll > 0 else times[::-1]) - times.max() * 0.45
            else:
                times = np.sort(rng.uniform(0, 0.009, len(ps))) * life if len(ps) > 1 else np.zeros(1)
                times = times[rng.permutation(len(ps))]
                if len(ps) > 1:
                    times[-1] = 0 if inst.damp else times[-1]
            for g, q in enumerate(n.graces):
                plays.append([t - 0.085 * (len(n.graces) - g), t + 0.06, q, lev - 3.5, n, 0])
            for j, q in enumerate(ps):
                voice = (0.8 if j == len(ps) - 1 else -1.6) * min(1, len(ps) - 1)
                plays.append([t + times[j], off, q, lev + voice, n, j])
        plays.sort(key=lambda p: p[0])
        after = {}
        for p in reversed(plays):
            p.append(after.get(p[2]))
            after[p[2]] = p[0]
        for t, off, q, lev, n, j, again in plays:
            if player.wood:
                m = re.fullmatch(r"([a-z]+\d?)(?:=([a-g][#b]*\d)|([+-]\d+))?", q)
                player.strike(t, 60 + float(m[3] or 0), lev, None, name="wood/" + m[1], tune=pitch_of(m[2]) if m[2] else None)
                continue
            until = None
            if "*" in n.flags:
                off = t + min(0.16, 0.45 * (off - t))
            if inst.damp and "~" not in n.flags:
                until = off + (0.03 if n.slur >= 0 else -0.02)
                for a, b in spans:
                    if a <= until + 0.02 and t < b and until < b:
                        until = b
            damp = inst.damp
            if again is not None and (until is None or until > again):
                until, damp = again, 0.05  # the same string is played again
            if until is not None and until > seconds:
                until = None
            player.strike(t, q, lev, until, damp, ups=player.name == "piano" and damp != 0.05)
        if part.pedal and spans and life:
            for a, _ in spans:
                player.strike(a + 0.02, 60, -40, None, name="wood/pedaldown")
        return

    # Blown and bowed: group the slurs, breathe between the phrases.
    def level_at(times):
        beats = np.interp(times - lead_in, clock.sec, clock.grid)
        return level_beat(beats)

    k = 0
    while k < len(notes):
        n = notes[k]
        art = n.art or ("short" if "*" in n.flags else "")
        if art == "short" and not inst.short.endswith(".short"):
            art = ""  # strings play a short bow, not a pluck
        if art:
            name = inst.short if art == "short" else f"{part.inst}.{art}"
            if name not in INST:
                raise SystemExit(f"{n.where}: the {part.inst} has no {art}")
            low, high = INST[name].low, INST[name].high
            if low <= n.pitches[0] <= high:
                for q in n.pitches:
                    player.strike(timing[id(n)], q, float(level_beat(n.beat)) + extra(k, n), None, name=name)
                k += 1
                continue
        group = [k]
        while n.slur >= 0 and group[-1] + 1 < len(notes):
            m = notes[group[-1] + 1]
            if m.slur != n.slur or abs(m.beat - notes[group[-1]].beat - notes[group[-1]].beats) > 1e-6:
                break
            group.append(group[-1] + 1)
        voices = max(len(notes[g].pitches) for g in group)
        for v in range(voices):
            line = []
            for g in group:
                m = notes[g]
                t0 = timing[id(m)]
                t1 = timing[id(notes[g + 1])] if g != group[-1] else lead_in + float(clock(m.beat + m.beats))
                if g == group[-1]:
                    d = t1 - t0
                    if "*" in m.flags:
                        t1 = t0 + min(0.2, 0.5 * d)
                    elif m.breath:
                        t1 -= min(0.2, 0.15 * d)
                    elif "=" not in m.flags:
                        t1 -= min(0.06, 0.06 * d)
                cents = rng.normal(0, 1.5) * life
                q = m.pitches[min(v, len(m.pitches) - 1)]
                if g == group[0] and v == 0:
                    for gi, gp in enumerate(m.graces):
                        a = t0 - 0.09 * (len(m.graces) - gi)
                        line.append((a, a + 0.09, gp, extra(g, m) - 2, cents))
                line.append((t0, max(t1, t0 + 0.05), q, extra(g, m), cents))
            player.line(line, level_at)
        k = group[-1] + 1


# ------------------------------------------------------------------------------------------- the room


def to_level(h):
    """Scales a room response so that music between 200 Hz and 4 kHz comes out as loud as it went in."""
    n = 1 << 17
    f = np.fft.rfftfreq(n, 1 / SR)
    p = (abs(np.fft.rfft(h, n)) ** 2).mean(0)
    octave = 1 / np.maximum(f, 1)  # every octave counts the same
    keep = (f > 200) & (f < 4000)
    return h / np.sqrt((p * octave)[keep].sum() / octave[keep].sum())


@functools.lru_cache(1)
def hall_tail():
    """The soft tail of a small wooden hall: filtered noise that dies away faster the higher it is."""
    rng = np.random.default_rng(20)
    n = int(2.4 * SR)
    t = np.arange(n) / SR
    bands = [(0, 160, 1.25), (160, 320, 1.35), (320, 640, 1.3), (640, 1280, 1.15), (1280, 2560, 0.95), (2560, 5120, 0.72), (5120, 11000, 0.48)]
    common, own = rng.standard_normal(n), rng.standard_normal((2, n))
    f = np.fft.rfftfreq(n, 1 / SR)
    out = np.zeros((2, n))
    for lo, hi, rt in bands:
        mask = np.ones(len(f))
        if lo:
            mask *= 0.5 + 0.5 * np.tanh((np.log2(np.maximum(f, 1)) - np.log2(lo)) * 6)
        mask *= 0.5 - 0.5 * np.tanh((np.log2(np.maximum(f, 1)) - np.log2(hi)) * 6)
        mask *= np.where(f < 60, (f / 60) ** 2, 1)
        same = 0.75 if hi <= 320 else 0.35 if hi <= 640 else 0.0  # low notes come from everywhere
        tilt = {0: -6, 160: -2}.get(lo, 0) - 1.0 * max(0, np.log2(max(lo, 1) / 1280))
        for c in range(2):
            x = np.sqrt(same) * common + np.sqrt(1 - same) * own[c]
            y = np.fft.irfft(np.fft.rfft(x) * np.sqrt(mask), n)
            out[c] += y * 10 ** (-3 * t / rt) * amp(tilt)
    rise = ramp((t - 0.012) / 0.055)
    out *= rise * (1 - ramp((t - 2.0) / 0.4))
    return to_level(out)


@functools.lru_cache(64)
def early(pan, far):
    """The first reflections from floor, walls and ceiling, for one chair. Each wall is a little rough."""
    size = np.array([9.0, 11.0, 5.0])
    ear = np.array([4.5, 2.5, 1.5])
    away = 2.2 + 4.5 * far
    src = np.array([4.5 + np.sin(pan * 0.9) * away, 2.5 + np.cos(pan * 0.9) * away, 1.2])
    n = int(0.11 * SR)
    out = np.zeros((2, n))
    direct = np.linalg.norm(src - ear)
    rng = np.random.default_rng(7)
    for ix in range(-2, 3):
        for iy in range(-2, 3):
            for iz in range(-1, 2):
                for flip in range(8):
                    f = np.array([flip & 1, flip >> 1 & 1, flip >> 2 & 1])
                    k = np.array([ix, iy, iz])
                    img = 2 * k * size + np.where(f, -src, src)
                    hits = int((abs(2 * k - f)).sum())
                    if hits == 0 or hits > 4:
                        continue
                    v = img - ear
                    d = np.linalg.norm(v)
                    delay = (d - direct) / 343
                    if not 0.002 < delay < 0.075:
                        continue
                    a = np.arctan2(v[0], v[1])
                    g = direct / d * 0.74**hits
                    for c, side in enumerate((-1, 1)):
                        mic = 0.5 + 0.5 * np.cos(a - side * 0.96)
                        at = int((delay + side * -np.sin(a) * 0.00025 + 0.0003) * SR)
                        m = int((0.0008 + 0.0007 * hits) * SR)
                        burst = rng.standard_normal(m) * np.hanning(m + 2)[1:-1]
                        burst = np.convolve(burst, np.ones(4 + 5 * hits) / (4 + 5 * hits), "same")
                        burst *= g * mic / np.sqrt((burst**2).sum())
                        if at + m < n:
                            out[c, at : at + m] += burst
    return to_level(out)


def in_room(x, pan, far, room):
    """One player's sound with the room around it. Farther back means more room and a softer edge."""
    if room <= 0:
        return x
    soft = np.exp(-2 * np.pi * (15000 - 7500 * far) / SR)
    mono = np.stack([0.75 * x[0] + 0.25 * x[1], 0.25 * x[0] + 0.75 * x[1]])
    out = np.empty((2, x.shape[1]))
    ways = [(early(pan, far), room * amp(-12.5 + 5 * far)), (hall_tail(), room * amp(-14.5 + 6.5 * far))]
    for c in range(2):
        out[c] = lfilter([1 - soft], [1, -soft], x[c]) * amp(-1.5 * far)
        for h, g in ways:
            out[c] += oaconvolve(mono[c], h[c] * g)[: x.shape[1]]
    return out


# ------------------------------------------------------------------------------------------- mix and master


def master(x, target=-18.0, peak=-1.5, ride=0.35, end=None):
    """A light hand: rumble out, the loudest moments held a little, then to the target. Never clips."""
    x = sosfilt(butter(2, 32 / (SR / 2), "high", output="sos"), x, axis=1)
    x = x * amp(target - lufs(x))
    if ride:  # a slow hand on the fader brings quiet and loud passages nearer to each other
        k = (np.stack([k_weight(c) for c in x]) ** 2).sum(0)
        slow = -0.691 + 10 * np.log10(np.maximum(smooth(k, 4.0), 1e-10))
        hand = smooth(np.clip((target - slow) * ride, -5, 7) * ramp((slow + 48) / 10), 1.5)
        if end is not None:  # the last notes may die away: no lifting after the end, nor just before it
            e = max(0, int((end - 1.5) * SR))
            hand[e:] = np.minimum(hand[e:], hand[e])
        x = x * amp(hand)
        x = x * amp(target - lufs(x))
    k = (np.stack([k_weight(c) for c in x]) ** 2).sum(0)
    lev = -0.691 + 10 * np.log10(np.maximum(smooth(k, 0.35), 1e-10))
    over = np.maximum(0, lev - (target + 4))
    x = x * amp(-smooth(over * 0.4, 0.3))
    for _ in range(2):
        x = x * amp(target - lufs(x))
        x = limit(x, peak)
    return x


def peaks(x):
    """The true peak around every sample, read between the samples too, over both sides."""
    out = np.zeros(x.shape[1])
    step = 1 << 19
    for a in range(0, x.shape[1], step):
        b0, b1 = max(0, a - 64), min(x.shape[1], a + step + 64)
        up = abs(resample_poly(x[:, b0:b1], 4, 1, axis=1)).reshape(2, -1, 4).max(axis=(0, 2))
        n = min(step, x.shape[1] - a)
        out[a : a + n] = up[a - b0 : a - b0 + n]
    return out


def true_peak(x):
    return float(peaks(x).max())


def limit(x, peak):
    """Looks 4 ms ahead and turns down smoothly where a peak would pass the ceiling."""
    from scipy.ndimage import maximum_filter1d

    p = peaks(x)
    if p.max() <= amp(peak):
        return x
    need = np.minimum(1, amp(peak) * 0.985 / np.maximum(p, 1e-9))
    n = int(0.004 * SR)
    g = np.minimum(-maximum_filter1d(-need, 2 * n + 1), 1)
    w = np.hanning(2 * n + 1)
    return x * oaconvolve(np.pad(g, n, "edge"), w / w.sum(), "valid")


def seated(score, only=None, tight=False):
    """Each part in the room, at its own gain."""
    seconds, parts = players(score, only, tight)
    room = float(score.head["room"])
    for out, part in parts:
        inst = WOOD_SEAT if part.inst == "wood" else INST[part.inst]
        far, pan = part.opts.get("far", inst.far), part.opts.get("pan", inst.pan)
        if "pan" in part.opts:  # move the whole player
            shift = (pan - inst.pan) * 0.8 * np.pi / 4
            c, s = np.cos(shift), np.sin(shift)
            out = np.stack([out[0] * c - out[1] * s, out[0] * s + out[1] * c])
        yield part, in_room(out, pan, far, room * part.opts.get("room", 1)) * amp(part.opts.get("gain", 0))


def mix(score, only=None, tight=False):
    """The finished piece."""
    total = sum(x for _, x in seated(score, only, tight))
    how = score.head["lufs"]
    if how.startswith("peak"):  # for short sounds: "lufs peak -9"
        x = sosfilt(butter(2, 32 / (SR / 2), "high", output="sos"), total, axis=1)
        x = x * amp(float(how.split()[1])) / true_peak(x)
    else:
        x = master(total, float(how), ride=float(score.head["ride"]), end=total.shape[1] / SR - float(score.head["tail"]))
    fade = int(min(float(score.head["tail"]) * 0.5, 3.0) * SR)
    x[:, -fade:] *= 1 - ramp(np.arange(fade) / fade)
    return x


def balance(score):
    """A table: can the tune be heard? The tune should be 3 dB or more above any other single part."""
    length = max(p.beats for p in score.parts)
    clock = Clock(score, length)
    edges = [0.0]
    while edges[-1] < length - 1e-6:
        edges.append(edges[-1] + (score.pickup if len(edges) == 1 and score.pickup else score.beats_in_bar))
    at = [int((0.35 + float(clock(b))) * SR) for b in edges]
    rows = {}
    for part, x in seated(score):
        e = np.concatenate([[0], np.cumsum(sum(k_weight(c) ** 2 for c in x))])
        rows[part.name] = [10 * np.log10((e[b] - e[a]) / (b - a) + 1e-12) for a, b in zip(at, at[1:])]
    top = max(max(r) for r in rows.values())
    first = 0 if score.pickup else 1
    print(f"{'bar':14s}" + "".join(f"{i + first:5d}" for i in range(len(edges) - 1)))
    for name, r in rows.items():
        print(f"{name:14s}" + "".join(f"{v - top:5.0f}" if v - top > -40 else "    ." for v in r))


def write(path, x):
    noise = np.random.default_rng(0).triangular(-1, 0, 1, x.shape) / 2**23
    sf.write(path, (x + noise).T.astype(np.float64), SR, subtype="PCM_24")


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "bank":
        build_bank()
    elif what == "render" and len(sys.argv) >= 4:
        path = pathlib.Path(sys.argv[2])
        x = mix(parse(path.read_text(), path.name))
        write(sys.argv[3], x)
        print(f"{sys.argv[3]}: {x.shape[1] / SR:.1f} s, {lufs(x):.1f} LUFS, true peak {db(true_peak(x)):.1f} dB")
    elif what == "balance" and len(sys.argv) >= 3:
        path = pathlib.Path(sys.argv[2])
        balance(parse(path.read_text(), path.name))
    elif what == "list":
        for name, b in bank().items():
            i = INST.get(name)
            hz = "" if i else " Hz " + " ".join(f"{z['hz']:.0f}" for z in b["zones"])
            print(f"{name:18s} {len(b['zones']):3d} recordings " + (f"{pitch_name(i.low)}..{pitch_name(i.high)}" if i else hz))
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
