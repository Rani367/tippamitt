"""Run with venv/bin/python music/score/render.py from assets/sound, after building the bank. Writes beside itself, not into the app. Needs ffmpeg."""
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import subprocess
import sys

import numpy as np
import soundfile as sf

OUT = Path(__file__).resolve().parent
sys.path[:0] = [str(OUT), str(OUT.parents[1])]  # its own band.py, and prove.py of the kit
import band

SR = band.SR
BAR = 90000  # 6/8, quarter = 96
N = 12 * BAR
CUE = 7680  # the downbeat is 160 ms inside the playback buffer
START = round(.35 * SR) - CUE
OVERLAP = 6720
EASE = 7200
ORDER = [item for i in range(1, 7) for item in (f'tour-{i}', f'lift-{i}' if i < 6 else 'leap')]


def slope(n):
    return band.ramp(np.linspace(0, 1, n))


def bounce(name):
    path = OUT / 'scores' / (name + '.txt')
    score = band.parse(path.read_text(), str(path))
    loop = name.startswith('tour')
    lift = name.startswith('lift')
    frames = N if loop else BAR + 36000 if lift else {'leap': 264000, 'signature': 132000}[name]
    if loop or lift:
        assert score.head['meter'] == '6/8' and score.head['tempo'] == '1=96'
        edges = np.arange(0, 3 * (frames // BAR) + 1, 3)
        times = band.Clock(score, edges[-1])(edges)
        assert np.allclose(times * SR, edges * BAR / 3, atol=1e-4, rtol=0)
        assert all(abs(p.beats - 3 * (frames // BAR)) < 1e-6 for p in score.parts)
    # Keep the full decay. Fold both the early attacks and the room across
    # the seam before metering. Give the mastering filters circular context.
    dry = sum(x for _, x in band.seated(score))
    target = float(score.head['lufs'])
    if loop:
        dry[:, -SR:] *= 1 - slope(SR)
        x = np.zeros((2, frames))
        for i in range(0, dry.shape[1], frames):
            block = dry[:, i:i + frames]
            x[:, :block.shape[1]] += block
        x = np.roll(x, -START, axis=1)
        pad = 4 * SR
        x = band.master(np.pad(x, ((0, 0), (pad, pad)), 'wrap'), target,
                        peak=-1.7, ride=float(score.head['ride']))[:, pad:-pad]
    else:
        x = dry[:, START:START + frames].copy()
        assert x.shape[1] == frames
        fade = round((.60 if lift else .7 if name == 'signature' else 1.1) * SR)
        x[:, :480] *= slope(480)
        x[:, -fade:] *= 1 - slope(fade)
        x = band.master(x, target, peak=-1.7, ride=0)
    band.write(OUT / (name + '.wav'), x)
    print(f'{name:12} {frames:8}  {band.lufs(x):5.1f} LUFS  {band.db(band.true_peak(x)):5.1f} dBTP', flush=True)


def read(name):
    x, rate = sf.read(OUT / (name + '.wav'))
    assert rate == SR
    return x


def route(bars):
    """One integer per stop, counting bars up to the request to leave."""
    pieces = []
    carry = None
    for stop, count in enumerate(bars, 1):
        x = read(f'tour-{stop}')
        pos = count * BAR
        y = np.tile(x, (count // 12 + 1, 1))
        # Fade held notes into the new cue's lead-in before the next attack.
        y[:OVERLAP] *= slope(OVERLAP)[:, None]
        if carry is not None:
            y[:len(carry)] += carry
        y[pos-EASE:pos+OVERLAP] *= (1 - slope(EASE + OVERLAP))[:, None]
        tail = y[pos:pos+OVERLAP]
        next_cue = read(f'lift-{stop}' if stop < 6 else 'leap')
        next_cue[:OVERLAP] += tail
        if stop < 6:
            carry = next_cue[BAR:]
            next_cue = next_cue[:BAR]
        pieces.extend([y[:pos], next_cue])
    return np.concatenate(pieces)


def album():
    x = route([12] * 6)
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-f', 'f32le', '-ar', str(SR),
                    '-ac', '2', '-i', '-', '-c:a', 'libmp3lame', '-b:a', '320k',
                    '-metadata', 'title=Two Warm Paws', '-metadata', 'album=Tippamitt',
                    str(OUT / 'whole.mp3')], input=x.astype('<f4').tobytes(), check=True)


if __name__ == '__main__':
    with ProcessPoolExecutor(max_workers=3) as workers:
        list(workers.map(bounce, sys.argv[1:] or ORDER + ['signature']))
    album()
