You are the composer of a small, beautiful piece of music, and you can hear. Use that: write, render, listen to your own render from start to end, and rewrite, many times, until you would be proud to put your name on it.

SETUP. You are in the kit. It holds `band.py`, a sampler that plays recordings of real instruments (public domain, CC0) like a few people in one wooden room, its README with ranges, the score format and advice, and `pictures/` of the character and his world.

```
python -m venv venv                        # then activate it
pip install -r requirements.txt
python fetch.py samples                    # 549 MB from two public libraries, checked one by one
python band.py bank                        # once, about 2 minutes, 1 GB
python band.py render examples/dusk.txt scratch/dusk.wav
python prove.py scratch/proof              # a scale and a phrase for every instrument
```

Nobody has listened to this sampler yet. It was tuned by measurement only, by somebody who cannot hear. So your first job is to listen to every scale and phrase and to `dusk`, and to write in `NOTES.md` what is truly beautiful and what sounds tired, thin, stiff or fake. Leave out what is not beautiful. You may change the sampler wherever your ears tell you to: attack, tone, vibrato, how notes are joined, timing, the room, the balance.

WHAT IT IS FOR. Tippamitt is a Mac app for everyone. Its mascot Tip is a small, kind, capable flying squirrel with knitted mittens who lives in an old tree. In a short tour a new user climbs that tree with him: from the mossy roots in blue dusk (stop 1), to his acorn store (2), out onto a branch (3), level with the treetops (4), above them into violet evening light (5), and home to his hollow (6). At the end he leaps up into the top of the user's screen, where he lives from then on. Look at the pictures before you write a note.

WHAT TO WRITE.
1. A theme: 8 to 16 bars, with a melody that a person hums the next morning. A clear shape, one real surprise, harmony that goes somewhere.
2. The tour: six sections, one for each stop, each going round without a seam for as long as the user stays (20 to 40 seconds a round), and each fuller than the one before, so that the climb is heard. Moving on must be possible at any bar line, with a short lift of one or two bars between sections.
3. The leap and arrival: 4 to 6 seconds, the most joyful moment, ending in a warm, settled last chord.
4. A signature of 2 to 3 seconds from the same theme, for later moments in the app.

HOW IT SHOULD FEEL. Warm, tender, a little playful, full of quiet wonder. Hand-made, like the mittens. Never cheesy, never like an advertisement, a corporate video or stock music, and no endless arpeggios. It plays under reading and speaking, so it leaves room, and silence is allowed. Real instruments only, from the kit. If you need another instrument, use only recordings that are clearly CC0, and note where they come from.

HOW TO WORK. Sketch at least three quite different themes, render them, listen, and choose honestly. Then arrange. After every render, listen as a stranger would, and write down with times what is wrong: wrong or sour notes, stiffness, mud, harshness, an instrument that sticks out, a transition that jumps, a loop you can hear, a moment where you stop caring. Fix it and listen again. Do at least ten full rounds, and do not stop because it is good: stop when you can no longer find anything to improve in two rounds in a row.

DELIVER in `out/`: `tour-1.wav` to `tour-6.wav` (seamless loops, 48 kHz, 24 bit, all at the same tempo grid), `lift-1.wav` to `lift-5.wav`, `leap.wav`, `signature.wav`, `whole.mp3` (the tour from start to end as a user might hear it, about two and a half minutes), all scores, and `NOTES.md` with tempo, metre, keys, exact loop points in samples, where each section may be left, and what you still are not happy with. About -18 LUFS, true peak under -1 dB, no clicks. Then commit and push `out/`, `NOTES.md` and any changes to the sampler to the branch `music-kit`, and only to that branch. Never push `samples/` or `bank/`. Use plain commit messages.

When you have finished, answer in the chat with three sentences: what the music is, what you are proudest of, and what is still its weakest moment.
