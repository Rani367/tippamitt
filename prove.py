"""Proof that every instrument is in tune, even, quiet and free of clicks. Plays nothing.

    python prove.py <folder>     writes a scale and a phrase for each instrument, pictures, and prints a table

The measuring code here is separate from the sampler's own on purpose.
"""
import pathlib
import sys

import numpy as np
from scipy.signal import butter, sosfilt

import band

SR = band.SR
# One short phrase each, written for the instrument.
PHRASES = {
    "piano": ("3/4", "56", ["[piano.right] gain=0\np (f5:1 e5:.5 c5:.5 a4:1) | (g4:1.5 a4:.5 c5:1) | mp (d5:1 f5:.5 a5:.5 g5:1) | > (e5:1 d5:1) c5:1 | pp c5:3 |",
                            "[piano.left]\npp & f2:.5 c3 a3 e4 c4 a3 | & e2:.5 c3 g3 c4 g3 c3 | & bb2:.5 f3 a3 d4 a3 f3 | & c3:.5 g3 bb3 e4 bb3 g3 | & \\[f2 c3 a3 e4]:3 |"]),
    "harp": ("4/4", "66", ["[harp]\np d3:.5 a3 d4 f#4 a4 f#4 d4 a3 | g2:.5 d3 b3 d4 g4 b4 d5 g5 | mp /[a2 e3 c#4 e4 a4]:2 /[a2 g3 c#4 e4 g4]:2 | p /[d2 a2 f#3 d4 a4 d5]:4 |"]),
    "violin": ("4/4", "63", ["[violin]\np ( a4:1.5 b4:.5 d5:1 f#5:1 | e5:3 ) , r:1 | mp (g5:1.5 f#5:.5 e5:1 b4:1 | > d5:4) p |"]),
    "violin.pizz": ("4/4", "88", ["[violin.pizz]\nmp d5:1 f#5:.5 a5 r:.5 a4 d5:1 | b4:.5 g4 r e5 d5:1 r:1 |"]),
    "viola": ("4/4", "60", ["[viola]\np ( d4:2 e4:1 f4:1 | a4:3 ) , r:1 | (g4:1.5 f4:.5 e4:1 c4:1 | d4:4) |"]),
    "viola.pizz": ("4/4", "88", ["[viola.pizz]\nmp d4:1 f4:.5 a4 r:.5 a3 d4:1 | bb3:.5 g3 r e4 d4:1 r:1 |"]),
    "cello": ("4/4", "58", ["[cello]\np < ( d3:1.5 a3:.5 g3:1 f3:1 | mp e3:3 ) , r:1 | (c3:1 d3:1 f3:1 a3:1 | > g3:2 d3:2 | pp d2:4) |"]),
    "cello.pizz": ("4/4", "84", ["[cello.pizz]\nmp d2:1 a2 f3 a2 | g2:1 d3 c2:1 r:1 |"]),
    "bass": ("4/4", "80", ["[bass]\nmp d2:1.5 a1:.5 d2:2 | g1:1.5 d2:.5 a1:2 | d2:4 |"]),
    "flute": ("4/4", "66", ["[flute]\np (a5:1 f#5:.5 g5:.5 a5:1 d6:1 | b5:3) , r:1 | (g5:1 e5:.5 f#5:.5 g5:1 b5:1 | > {b5}a5:3 ) r:1 |"]),
    "flute.short": ("4/4", "96", ["[flute.short]\nmp d5:.5 f#5 a5 r d6 a5 f#5 r | e5:.5 g5 b5 r a5:1 r:1 |"]),
    "clarinet": ("4/4", "60", ["[clarinet]\np < (d4:1.5 f4:.5 a4:1 c5:1 | mp bb4:3) , r:1 | (g4:1 bb4:.5 a4:.5 f4:1 d4:1 | > e4:2 f3:2) |"]),
    "clarinet.short": ("4/4", "96", ["[clarinet.short]\nmp f4:.5 a4 c5 r f5 c5 a4 r | g4:.5 bb4 d5 r c5:1 r:1 |"]),
    "oboe": ("4/4", "60", ["[oboe]\np (a4:1.5 bb4:.5 c5:1 f5:1 | e5:3) , r:1 | (d5:1 c5:.5 bb4:.5 a4:1 g4:1 | > a4:4) |"]),
    "oboe.short": ("4/4", "96", ["[oboe.short]\np f4:.5 a4 c5 r f5 c5 a4 r | g4:.5 bb4 d5 r c5:1 r:1 |"]),
    "bassoon": ("4/4", "72", ["[bassoon]\np (f2:1 a2:.5 c3:.5 f3:1 e3:1 | d3:3) , r:1 | (bb2:1 d3:1 c3:1 a2:1 | > f2:4) |"]),
    "bassoon.short": ("4/4", "96", ["[bassoon.short]\nmp f2:.5 c3 a2 c3 bb2 d3 f3 r | c3:.5 g3 e3 g3 f3:1 r:1 |"]),
    "glock": ("4/4", "72", ["[glock]\np a5:1 d6:.5 f#6 e6:1 a6:1 | b6:1 a6:.5 f#6 d6:2 |"]),
    "marimba": ("4/4", "76", ["[marimba]\np d3:.5 a3 d4 f#4 e4 a3 f#4 d4 | g3:.5 d4 b4 a4 d4:2 |"]),
    "kalimba": ("4/4", "72", ["[kalimba]\np d4:.5 a4 f#5 e5 d5:1 a4:.5 b4 | g4:.5 d5 b4 g4 a4:2 |"]),
    "balafon": ("4/4", "84", ["[balafon]\np d4:.5 a4 d5 r f#5 e5 d5 a4 | b4:.5 g4 e4 r d4:2 |"]),
}


def cents_off(m, f0, tall):
    """The pitch of a note against f0, from the centres of its partials over the whole note.

    The energy centre is used, not the tip, so that vibrato counts with its middle."""
    n = 1 << 18
    p = abs(np.fft.rfft(m * np.hanning(len(m)), n)) ** 2
    f = np.fft.rfftfreq(n, 1 / SR)
    out, w = [], []
    for k in range(1, (4 if tall else 1) + 1):
        a, b = np.searchsorted(f, [f0 * k * 2 ** (-45 / 1200), f0 * k * 2 ** (45 / 1200)])
        if b >= len(p) or b - a < 3:
            break
        q = p[a:b] * (p[a:b] > p[a:b].max() * 0.02)
        out.append(1200 * np.log2((q * f[a:b]).sum() / q.sum() / f0 / k))
        w.append(np.sqrt(q.sum()) / k**0.7)
    order = np.argsort(out)
    out, w = np.array(out)[order], np.array(w)[order]
    return out[np.searchsorted(np.cumsum(w), w.sum() / 2)]


def clicks(x, starts=()):
    """Sudden jumps that stand far above what surrounds them, and are loud enough to hear."""
    h = sosfilt(butter(4, 9000 / (SR / 2), "high", output="sos"), x)
    j = abs(np.diff(h, 2))
    ref = np.sqrt(np.maximum(band.smooth(j**2, 0.04), 0)) + 2e-5
    q = j / ref
    for s in starts:  # the stroke itself is meant to be sudden
        q[max(0, int((s - 0.03) * SR)) : int((s + 0.05) * SR)] = 0
    at = np.flatnonzero((q > 9) & (j > 4e-4))
    return [round(float(a / SR), 3) for i, a in enumerate(at) if i == 0 or a - at[i - 1] > 480]


def one(name, n, level=-10.0, seconds=1.6):
    """A single note, alone, starting at 0.3 s."""
    p = band.Player(name, seconds + 1.2, np.random.default_rng(n), True)
    if band.INST[name].kind == "long":
        p.line([(0.3, 0.3 + seconds, n, 0, 0)], lambda t: np.full(len(t), level))
    else:
        p.strike(0.3, n, level)
    return p.out.mean(0).astype(float)


def scale(name, mark="p"):
    """Every key of the instrument in one track, for clicks and noise."""
    inst = band.INST[name]
    long = inst.kind == "long"
    notes = list(range(inst.low, inst.high + 1))
    text = f"tempo 1=60\nmeter 4/4\ntail 2\n[{name}]\n@long {mark} " + " ".join(f"{band.pitch_name(n)}:{'1.6 r:.8' if long else '1.2'}" for n in notes)
    out = band.perform(band.parse(text), tight=True)[0][name][0]
    return notes, [0.35 + i * (2.4 if long else 1.2) for i in range(len(notes))], out


def main():
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    to = pathlib.Path(sys.argv[1])
    to.mkdir(parents=True, exist_ok=True)
    only = sys.argv[2:]
    print(f"{'':15s}  notes  worst  mean  | loudness: spread worst | noise under | steps p-f | clicks: scale phrase | phrase LUFS peak")
    for name, inst in band.INST.items():
        if only and name not in only:
            continue
        long = inst.kind == "long"
        notes, times, out = scale(name)
        # Keep the exact dry take used for the measurements for listening too.
        band.write(to / f"{name}.scale.wav", out * (band.amp(-5) / np.max(abs(out))))
        m = out.mean(0).astype(float)
        off, loud = [], []
        for n, t in zip(notes, times):
            f0 = 440 * 2 ** ((n - 69) / 12)
            a, b = (0.2, 1.45) if long else (0.02, 0.24) if ".short" in name else (0.03, 0.75)
            y = one(name, n)
            off.append(cents_off(y[int((0.3 + a) * SR) : int((0.3 + b) * SR)], f0, inst.partials > 1))
            e = band.smooth(band.k_weight(y[: int(1.9 * SR)]) ** 2, 0.3)
            loud.append(10 * np.log10(np.median(e[int(0.5 * SR) : int(1.7 * SR)]) if long else e.max()) - inst.slope * (n - 72) / 12)
        off, loud = np.array(off), np.array(loud)
        # Noise: what is left 0.2 s before the next note, 0.6 s after the last one stopped. Struck notes ring on, so
        # there is nothing to measure; their recordings fade out where they reach their own hiss.
        k = np.sqrt(np.maximum(band.smooth(m**2, 0.05), 1e-18))
        gaps = [np.median(k[int((t - 0.22) * SR) : int((t - 0.14) * SR)]) for t in times[1:]] if long else []
        quiet = f"{band.db(np.median(gaps)) - np.median(loud):6.0f}" if long else "     -"
        # Loudness steps: the same note from p to f in small steps, how much the brightness jumps.
        jump = steps(name)
        c1 = clicks(m, times if not long else ())
        text = "title " + name + "\nmeter {}\ntempo 1={}\n".format(*PHRASES[name][:2]) + "\n".join(PHRASES[name][2])
        (to / f"{name}.txt").write_text(text + "\n")
        score = band.parse(text, name)
        x = band.mix(score)
        band.write(to / f"{name}.wav", x)
        raw = sum(t[0] for t in band.perform(band.parse(text, name))[0].values()).mean(0)
        c2 = clicks(raw.astype(float), () if long else [0.35 + float(band.Clock(score, 40)(n.beat)) for p in score.parts for n in p.notes])
        worst = int(np.argmax(abs(off)))
        lw = int(np.argmax(abs(loud - np.median(loud))))
        print(
            f"{name:15s} {len(notes):4d}   {off[worst]:+5.1f} {abs(off).mean():5.1f}  |  {loud.std():4.1f} {loud[lw] - np.median(loud):+5.1f} ({band.pitch_name(notes[lw])})  |  {quiet}  |  {jump:4.1f}  |  {len(c1)} {len(c2)} {c1[:4]} {c2[:4]} | {band.lufs(x):6.1f} {band.db(band.true_peak(x)):5.1f}"
            + ("   out of tune: " + " ".join(f"{band.pitch_name(n)}{o:+.0f}" for n, o in zip(notes, off) if abs(o) > 5) if abs(off).max() > 5 else ""),
            flush=True,
        )
        picture(plt, to / f"{name}.png", name, x, notes, off, loud)


def steps(name):
    inst = band.INST[name]
    n = (inst.low + inst.high) // 2
    cent = []
    for lev in np.arange(-16, 1.1, 1.0):
        p = band.Player(name, 2.2, np.random.default_rng(1), True)
        if inst.kind == "long":
            p.line([(0.3, 1.6, n, 0, 0)], lambda t: np.full(len(t), lev))
        else:
            p.strike(0.3, n, lev)
        y = p.out.mean(0)[int(0.4 * SR) : int(1.4 * SR)]
        s = 10 ** ((np.array(band.spectrum(y)) + band.ear()) / 10)
        cent.append(np.log2((s * band.THIRDS).sum() / s.sum()) * 12)
    return float(abs(np.diff(cent)).max())  # in semitones of the brightness centre


def picture(plt, path, name, x, notes, off, loud):
    fig, ax = plt.subplots(3, 1, figsize=(13, 9), height_ratios=[1, 3, 1.2])
    m = x.mean(0)
    t = np.arange(len(m)) / SR
    ax[0].plot(t[::20], m[::20], lw=0.4)
    ax[0].set_xlim(0, t[-1])
    ax[0].set_title(name)
    ax[1].specgram(m, NFFT=4096, Fs=SR, noverlap=3584, cmap="magma", vmin=-150, vmax=-40)
    ax[1].set_ylim(40, 9000)
    ax[1].set_yscale("symlog", linthresh=500)
    ax[2].bar(np.array(notes) - 0.2, off, 0.4, label="cents")
    ax[2].bar(np.array(notes) + 0.2, loud - np.median(loud), 0.4, label="dB")
    ax[2].axhline(5, lw=0.4)
    ax[2].axhline(-5, lw=0.4)
    ax[2].legend(fontsize=7)
    plt.tight_layout()
    plt.savefig(path, dpi=60)
    plt.close(fig)


if __name__ == "__main__":
    main()
