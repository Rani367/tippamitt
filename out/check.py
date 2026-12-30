"""Check the distributed audio, including all 72 ways off the loops."""
import subprocess

import numpy as np
import soundfile as sf

from render import BAR, EASE, N, ORDER, OUT, OVERLAP, SR, band, read, slope
from prove import clicks

def check():
    for name in ORDER + ['signature', 'whole']:
        mp3 = name == 'whole'
        loop = name.startswith('tour')
        path = OUT / (name + ('.mp3' if mp3 else '.wav'))
        info = sf.info(path)
        assert info.samplerate == SR and info.channels == 2
        if not mp3:
            assert info.subtype == 'PCM_24'
        size = {'whole': 77 * BAR + 264000, 'signature': 132000, 'leap': 264000}
        assert info.frames == size.get(name, N if loop else BAR + 36000)
        meter = subprocess.run(['ffmpeg', '-hide_banner', '-nostats', '-i', str(path),
                                '-af', 'ebur128=peak=true:framelog=verbose', '-f', 'null', '-'],
                               capture_output=True, check=True, text=True).stderr.split('Summary:')[-1]
        loud = float(meter.split('I:')[1].split()[0])
        peak = float(meter.split('Peak:')[1].split()[0])
        print(f'{name:12s} {info.frames:8d} {loud:6.1f} LUFS {peak:5.1f} dBTP')
        assert peak < -1 and abs(loud + 18) < 2
        if mp3:
            continue
        x = read(name)
        suspects = clicks(x.mean(axis=1))
        if suspects:
            print('  Check transients at', suspects)
        if not loop:
            assert np.max(abs(x[[0, -1]])) < 1e-6
            continue
        stop = int(name[-1])
        y = read(f'lift-{stop}' if stop < 6 else 'leap')
        # A join should be no more abrupt than its neighbouring waveform.
        pad = 12000
        z = np.concatenate([x, x[:pad]])
        tests = [z[N-pad:N+pad]]
        if stop < 6:
            entry = read(f'tour-{stop+1}')[:len(y)-BAR].copy()
            entry[:OVERLAP] *= slope(OVERLAP)[:, None]
            entry += y[BAR:]
            tests.append(np.concatenate([y[BAR-pad:BAR], entry]))
        for i in range(1, 13):
            a = i * BAR
            test = z[a-pad:a+pad].copy()
            test[pad-EASE:pad+OVERLAP] *= (1 - slope(EASE+OVERLAP))[:, None]
            test[pad+OVERLAP:] = 0
            test[pad:] += y[:pad]
            tests.append(test)
        for test in tests:
            assert band.db(band.true_peak(test.T)) < -1
            assert all(
                abs(t - pad / SR) > .003 for t in clicks(test.mean(axis=1)))
            d = abs(np.diff(test, axis=0))
            assert d[pad-1].max() < 1.3 * max(d[pad-240:pad-1].max(), d[pad:pad+240].max()) + 1e-6
    print('6 wraps, 72 exits and 5 lift tails checked')

if __name__ == '__main__':
    check()
