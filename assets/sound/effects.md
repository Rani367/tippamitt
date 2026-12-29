# The small sounds

`effects/` holds 44 files, each as `.wav` (48 kHz, 24 bit, stereo) and `.m4a`. `effects.m4a` plays them all in a row, with a second in between. `effects.py` makes them from the same recordings as the band. The recordings are CC0 and no credit is needed.

**One family.** Everything happens in one small hollow of wood. Tip wears mittens, so no tap has a hard edge. The notes are d, e, f#, a and b, so they fit beside music in D major. There is one rule for meaning: **a sound that waits for something does not end on d, and a sound that is finished comes home to d.**

## When none may sound

1. **Never while a person is speaking**, to Tip or to somebody in a call.
2. **Never while the microphone is open.** That includes waiting for the name. So `listening` plays only when nobody is in a hurry to speak:
   - The person holds the shortcut, or says the name: no sound at all. The hollow is the answer. The microphone must never wait for a sound.
   - The person clicks Tip, or Tip has asked something: `listening` first, and the microphone opens 0.35 s after it began.
3. **Never over Tip's spoken words or VoiceOver.** The sound comes first, then the words. After `sent` wait 0.6 s, after `needs-you` 0.9 s.
4. **Never when sounds are switched off, a Focus is on, or the screen is being shared or recorded.** `needs-you` may pass a Focus only if the person allows it.
5. **Never two at once.** The stronger one wins, and the other is dropped and not saved for later: `stopped`, `needs-you`, `stuck`, `sent`, `heads-up`, `listening`, `heard`, all others. `step` waits until 0.5 s after any other sound.
6. **Never late.** A sound that cannot start within 150 ms of what it is about is dropped. `stopped` is the exception: if the microphone is still closing, it may come up to 0.4 s late.

If a person begins to speak while something sounds, fade it out in 60 ms.

Every sound has a picture or words that say the same. Nobody needs to hear anything to use the app.

## While he works

Loudness is that of the loudest 0.4 s, in LUFS. "Heard for" is the time until it has fallen by 30 dB.

| File | When | What it is | Heard for | Loudness |
|---|---|---|---|---|
| `listening` | The microphone is about to open, see rule 2 | Two rising notes, d and a, on kalimba and marimba | 0.35 s | -21.5 |
| `heard` | The microphone has closed and the request was understood | One nod: d, with a pat | 0.6 s | -25 |
| `thinking` | Only after 3 s of thinking, **once for each request**. Fade out in 200 ms when he begins to act | Three notes that wonder: a, b, e. An acorn turns between two mittens | 3.1 s | -29.5 |
| `step-1` to `step-6` | Each real click or key press of a task. At most one every 0.4 s. Never the same one twice in a row. None while he types text | A pat of the mitten on wood | 0.2 s | -29.5 |
| `heads-up` | The two seconds before something final | A breath that rises over a, b, e and does not end | 2.0 s | -23 |
| `sent` | It was sent or done, and that was checked. After `heads-up` start it at **exactly 2.000 s** and let both ring | A clap in mittens, and a chord of D opens on the harp | 1.0 s | -21.5 |
| `needs-you` | An approval, a question, or a part that only the person can do. Once. **Never repeat it** | The two notes with which people call a name: a, f#. Harp, marimba, clarinet | 1.5 s | -20.5 |
| `stopped` | Esc twice, "stop", or the person takes the mouse. At once | A soft hand on the strings of the harp | 0.3 s | -22.5 |
| `stuck` | He cannot go on. In place of `needs-you`, not after it | An acorn slips and hops, violas and clarinet sigh from b to a | 2.0 s | -23 |

- **Stop during the heads-up:** fade `heads-up` out in 40 ms and play `stopped`. `sent` does not come.
- **Done, but not confirmed:** play `heard`, not `sent`. A sound must not claim more than the words do.
- **A short task:** if everything is over within 1.5 s, play only `sent`, without `heard` and `step`.

## Coming, going, and things that are touched

| File | When | Heard for | Loudness |
|---|---|---|---|
| `waking` | He wakes for the first time after a start, or after an hour of sleep. Not at every shortcut | 1.5 s | -24 |
| `sleeping` | The person sends him to sleep. Not when he falls asleep by himself, because nobody is looking | 2.5 s | -26.5 |
| `memory` | "Remember that …" was kept. In the tour also for an acorn that drops into the store | 0.7 s | -25 |
| `tick` | A tick is set in a list | 0.2 s | -27.5 |
| `button` | A button in the tour, when it is pressed. Nowhere else in the app | 0.2 s | -26.5 |
| `switch-on`, `switch-off` | A switch in the tour or the settings. The first goes up, the second down | 0.25 s | -27 |

## The tour

The names in the last column are those of `ui/src/onboarding/moments.ts`.

| File | When | Heard for | Loudness | Moment |
|---|---|---|---|---|
| `page-up`, `page-down` | The camera sets off. In place of `button`, not after it | 0.5 s | -26 | `climb` |
| `bark-1` to `bark-6` | Each reach of a mitten on the trunk, in a changing order. Skip every other one if they come faster than 0.25 s | 0.2 s | -28.5 | inside `climb` |
| `paw-1` to `paw-4` | A foot on wood or moss, also his arrival on a branch | 0.2 s | -29 | `landed` |
| `leap` | He pushes off, spreads his skin and is gone. The rush fades when the flight of 1.25 s ends | 1.25 s | -23.5 | `leap` |
| `landing` | Both feet are in the notch: 1.25 s after `leap` begins | 1.0 s | -22 | with the first picture in the notch |
| `leaf-1` to `leaf-3` | He brushes past a leaf, or one falls. At most every 8 s | 0.5 s | -29 | |
| `night-forest` | The bed, only where no music plays. Fade in over 2 s and out over 1 s. It goes round after exactly 2,304,000 samples. Loop the **wav**, not the m4a | 48 s | -29.5 on average | from `stop` to `over` |

Where a stop has the microphone open ("Say hello"), the bed and the music fade out before it opens and return a second after it closes.

## Tip's own voice

Five words, played by one clarinet or flute that bends like speech, with a mitten in front of the bell. They belong to his face: play one only while he is seen, never beside real spoken words, at most one a minute, and never to ask for attention.

| File | When | What it is | Loudness |
|---|---|---|---|
| `tip-hello` | The first stop of the tour, and the first time in the notch | Two syllables, the second one higher | -24 |
| `tip-curious` | He notices something: the pointer comes near for the first time | "Hm?", down a little and up | -24.5 |
| `tip-pleased` | The practice task worked, a thank you | Three small laughs on the flute | -24 |
| `tip-sorry` | He made a mistake himself. In place of `stuck`, not after it | "Oh", sinking, and the mitten closes | -25.5 |
| `tip-asleep` | Once, a second after he curls up, only if the window is open. Never as a snore that repeats | A breath in, a breath out, and a very small hum | -28.5 |

## For the person who builds it in

- **Play the files at full volume.** They are balanced against each other, and the system volume does the rest. The present taps are played at 0.5.
- **Use the wav files.** They start faster and the bed loops only there. Together they are 27 MB, 13 MB without the bed.
- **Load them before they are needed.** Every sound begins within 2 ms of the file. `night-forest` begins in the middle of the wind.
- **Repeats:** `step`, `bark`, `paw` and `leaf` need a random choice that never takes the last one again, and a volume that differs by up to 1.5 dB.
- **These replace** the four taps of `crates/app/src/taps.rs`, whose test allows 180 ms. The new ones are longer, and `docs/DESIGN.md` still describes the old ones.

## The contact sheet, `effects.m4a`

| At | Sound | At | Sound |
|---|---|---|---|
| 0:00.5 | `listening` | 0:46.6 | `switch-off` |
| 0:02.1 | `heard` | 0:48.1 | `page-up` |
| 0:03.9 | `thinking` | 0:49.9 | `page-down` |
| 0:09.2 | `step-1` to `step-6` | 0:51.7 | `paw-1` to `paw-4` |
| 0:13.8 | `heads-up`, `sent` | 0:54.1 | `bark-1` to `bark-6` |
| 0:18.5 | `heads-up`, `stopped` | 0:57.3 | `leap`, `landing` |
| 0:21.2 | `sent` | 1:01.2 | `landing` |
| 0:23.9 | `needs-you` | 1:03.8 | `leaf-1` |
| 0:27.1 | `stopped` | 1:05.5 | `leaf-2` |
| 0:28.6 | `stuck` | 1:07.2 | `leaf-3` |
| 0:31.8 | `waking` | 1:08.8 | `tip-hello` |
| 0:35.1 | `sleeping` | 1:10.6 | `tip-curious` |
| 0:40.0 | `memory` | 1:12.4 | `tip-pleased` |
| 0:42.1 | `tick` | 1:14.3 | `tip-sorry` |
| 0:43.6 | `button` | 1:16.3 | `tip-asleep` |
| 0:45.1 | `switch-on` | 1:20.0 | `night-forest` |

Two rows show how sounds join: `heads-up` with `sent`, and `heads-up` with somebody who says no after 1.2 s. The variations of `step`, `paw` and `bark` follow each other as they would in the app. Of the bed there are 20 s, and it goes round at 1:30.0.

## Measured, not heard

`effects.py check` repeats the first three.

- **Loudness:** every sound is between -29.5 and -20.5 LUFS in its loudest 0.4 s. Long quiet ones have a lower average over the whole file: `thinking` -35, `tip-asleep` -33. Peaks stay under -9 dB.
- **Start:** the first sound comes 0.6 to 1.5 ms after the start of the file, in wav and in m4a. What is tapped has its body after 2 to 7 ms, except `tick` (11 ms), `bark` (up to 25 ms, because it begins with a rub) and Tip's voice.
- **End:** all but the bed have died away completely, so nothing is cut.
- **Clicks:** none found. The bed closes into a circle, and its seam looks like every other place.
- **Tuning:** the held notes are within 5 cents. Exceptions: the kalimba in `sleeping` (e5, 12 flat), the damped a4 in `stopped` (8 flat), and the violas in `stuck`, who play with vibrato. Pats of a twentieth of a second have no exact pitch.
- **On small speakers:** without everything below 300 Hz the sounds lose at most 4 dB. On one loudspeaker they lose at most 0.7 dB.
- **Most alike:** `switch-on` and `switch-off`, then `switch-on` and `button`, then `landing` and `sent`. Pats of the hand and the foot are nearly the same on purpose.

Nobody has listened to them yet. Listen first to `needs-you` (warm or a doorbell?), `step` (heard twenty times in a row) and Tip's voice (alive or silly?).
