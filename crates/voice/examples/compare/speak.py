"""Speaks a set of sentences into the recordings that `compare` reads.

    python speak.py requests <folder>

Needs `mlx-audio`, `scipy` and `soundfile`, and the model mlx-community/ZONOS3-Mini in the Hugging Face cache. The model
and its voices are under Apache-2.0. The voices of macOS must not be used for a product, so they are not used here.
Nothing is played.
"""

import glob
import os
import re
import sys

os.environ["HF_HUB_OFFLINE"] = "1"

import mlx.core as mx
import numpy as np
import scipy.signal
import soundfile
from mlx_audio.tts.utils import load_model

RATE = 16_000
VOICES = [
    "savannah", "rupert", "cillian", "wyatt", "imogen", "willow", "jett", "liesel", "arjun", "ximena", "gaspard",
    "wolfgang", "sravya", "thiago",
]
MODEL = "~/.cache/huggingface/hub/models--mlx-community--ZONOS3-Mini/snapshots/*"


def say(model, text, voice, seed):
    """The model sometimes goes on for ever or stops at once, so the length is checked."""
    words = len(text.split())
    for attempt in range(8):
        mx.random.seed(seed + 100 * attempt)
        parts = [np.array(r.audio).reshape(-1) for r in model.generate(text, voice=voice, max_tokens=60 + 90 * words)]
        audio = np.concatenate(parts)
        if 0.25 + 0.12 * words < len(audio) / model.sample_rate < 1.6 + 0.62 * words:
            break
    loud = np.where(np.abs(audio) > 0.01 * np.abs(audio).max())[0]
    return audio[max(0, loud[0] - 400) : loud[-1] + 800]


def main(name, folder):
    mx.set_memory_limit(3 * 2**30)
    os.makedirs(folder, exist_ok=True)
    model = load_model(glob.glob(os.path.expanduser(MODEL))[0])
    table = os.path.join(os.path.dirname(os.path.abspath(__file__)), f"{name}.tsv")
    lines = [line.rstrip("\n").split("\t") for line in open(table) if not line.startswith("#")]
    for number, line in enumerate(lines):
        voice = VOICES[number * 5 % len(VOICES)]
        # Text, pause, text, pause, text.
        parts = re.split(r"\|(\d+)\|", line[2])
        audio = [
            np.zeros(int(part) * model.sample_rate // 1000) if i % 2 else say(model, part.strip(), voice, number)
            for i, part in enumerate(parts)
        ]
        common = np.gcd(model.sample_rate, RATE)
        audio = scipy.signal.resample_poly(np.concatenate(audio), RATE // common, model.sample_rate // common)
        soundfile.write(f"{folder}/{number:02}.wav", audio / np.abs(audio).max() * 0.6, RATE, subtype="PCM_16")
        print(f"{number:02}", voice, line[2])


if __name__ == "__main__":
    main(*sys.argv[1:])
