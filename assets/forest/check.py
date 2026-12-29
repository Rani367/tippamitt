"""Contrast of every word against the real pixels behind it: python3 check.py raw.png words stop scheme [width height]
Reads the word boxes from words.html in Chrome and the still through ffmpeg. Prints the worst twentieth of each box."""
import json, os, re, subprocess, sys, tempfile
raw, words, stop, scheme = sys.argv[1:5]; w, h = map(int, sys.argv[5:7] or (1080, 720)); here = os.path.dirname(os.path.abspath(__file__))
def page(tall):
    with tempfile.TemporaryDirectory() as tmp: dom = subprocess.run(['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '--headless', '--disable-gpu', '--no-first-run', f'--user-data-dir={tmp}', '--allow-file-access-from-files', '--force-device-scale-factor=1', f'--window-size={w},{tall}', '--virtual-time-budget=3000', '--dump-dom', f'file://{here}/words.html?words={words}&stop={stop}&scheme={scheme}&boxes=1'], capture_output=True, text=True).stdout
    return json.loads(re.search(r'<pre id="boxes">(.*?)</pre>', dom, re.S)[1].replace('&amp;', '&'))
seen = page(h)
if seen['tall'] != h: seen = page(2 * h - seen['tall'])          # headless Chrome keeps a strip of the window for itself
assert seen['tall'] == h, seen['tall']; boxes = seen['found']
px = subprocess.run(['ffmpeg', '-loglevel', 'error', '-i', raw, '-vf', f'scale={w}:{h}', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], capture_output=True).stdout
def lum(c): r, g, b = ((v / 255 / 12.92) if v <= 10.3 else ((v / 255 + .055) / 1.055) ** 2.4 for v in c); return .2126 * r + .7152 * g + .0722 * b
low = 99.
for b in boxes:
    ink = lum(b['ink']); R = []
    for y in range(max(0, int(b['y'])), min(h, int(b['y'] + b['h'])), 2):
        for x in range(max(0, int(b['x'])), min(w, int(b['x'] + b['w'])), 2): i = (y * w + x) * 3; l = lum(px[i:i + 3]); R.append((max(l, ink) + .05) / (min(l, ink) + .05))
    if R: R.sort(); k = R[len(R) // 20]; low = min(low, k); print(f"{b['x']:5.0f}{b['y']:5.0f} {'   ' if k >= 4.5 else 'LOW'} {k:5.1f}  {b['text'][:60]}")
print(f'worst {low:.1f}')
