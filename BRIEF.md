You are the sound designer of a Mac app, and you can hear. The 44 small sounds in `effects/` were made by somebody who cannot: tuned by measurement, never listened to. Listen to every one of them, keep what is beautiful, and remake what is not, until the whole set is a joy.

WHAT IT IS FOR. Tippamitt is an app for everyone. Its mascot Tip, a small, kind, capable flying squirrel with knitted mittens, lives in the notch of the screen and does things on the Mac for people who ask him. See `pictures/`. The sounds tell what he is doing while people work, all day, in quiet rooms. They must be beautiful, soft, warm and hand-made, one family, clearly different where the meaning is different, and still pleasant the hundredth time. Never a synthetic beep, never a slot machine, never a children's toy.

SETUP.

```
python -m venv venv                        # then activate it
pip install -r requirements.txt
python fetch.py samples                    # 549 MB of recordings from two public libraries (CC0)
python band.py bank                        # once, about 2 minutes, 1 GB
```

`effects.py` makes every sound from those recordings, and `effects.md` says when each one plays, when none may, and what it should mean. Keep the meanings, names and the rules about when to be silent. Everything else is yours: notes, instruments, length, tone, room, loudness, and the code. Real recorded instruments and objects only. If you need another recording, use only what is clearly CC0, and note where it comes from.

HOW TO WORK.
1. Listen to each sound alone, without reading its description first. Write in `NOTES.md` what you hear and what you think it means. Where that differs from `effects.md`, the sound has failed.
2. Then listen as people will: `step` twenty times in a row at changing distances; `heads-up` straight into `sent`; `heads-up` cut off by `stopped`; a whole task (`heard`, four steps, `heads-up`, `sent`); `needs-you` out of silence; the tour (`page-up`, `bark`, `paw`, `tip-hello`) over `night-forest`; Tip's five words one after the other. Build these as files in `scratch/`.
3. Judge without kindness. The maker's own doubts: is `needs-you` warm, or a doorbell? Do the wooden pats differ enough? Is Tip's voice alive, or silly, or a toy? Is `night-forest` a wood at night, or plain hiss? Are `thinking` and `sleeping` too thin?
4. Remake, render, listen again. At least eight full rounds. Stop when two rounds in a row bring nothing to improve.

KEEP: 48 kHz, 24 bit, stereo; the first sound within 5 ms; no clicks or cut tails; loudness by importance as in `effects.md` (-30 to -20 LUFS in the loudest 0.4 s); `heads-up` exactly 2.000 s and open at the end, `sent` its answer; notes that fit beside music in D major; `night-forest` a loop without a seam.

DELIVER: the 44 files in `effects/` under the same names, `all.mp3` with every sound in the order of `effects.md` and a second between them, `task.mp3` (one whole task as a user hears it), the changed `effects.py` and `effects.md`, and `NOTES.md` with what you changed and why, and what still does not satisfy you. Commit and push to the branch `sounds-kit`, and only to that branch, never `samples/` or `bank/`, with plain commit messages.

When you have finished, answer in the chat with three sentences: which sound you love most, which is still the weakest, and whether you would use this set every day.
