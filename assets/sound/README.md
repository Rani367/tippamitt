# Sound: the band

Recorded instruments in one warm wooden room, played from a text file. Nothing here is synthesised: every sound is a recording of a real instrument. The only thing that is made is the room.

| File | What it is |
|---|---|
| `band.py` | The players, the room and the mix |
| `fetch.py`, `picks.txt` | Gets the 431 recordings (549 MB) from two pinned commits and checks each one |
| `prove.py` | Measures every key of every instrument and writes a scale and a phrase for each |
| `examples/dusk.txt` | A short piece for the foot of the tree, with every instrument in its place |
| `examples/taps.txt` | Small wooden sounds, tuned to one chord |
| `effects.py`, `effects/` | The small sounds of the app, and what makes them |
| `music/` | "Two Warm Paws", the music of the tour, and its numbers |
| `music/score/` | What the music is made from: the scores, the sampler as its composer changed it, and the notes. `render.py` writes beside itself, not into the app |
| `licences/` | The CC0 texts of both libraries |

**Sources:** [VCSL](https://github.com/sgossner/VCSL) at `7f9e4b5` and [VSCO 2 CE](https://github.com/sgossner/VSCO-2-CE) at `52ceb82`, both CC0 1.0. No credit is required. The small sounds and the music use nothing else.

## Use

```sh
uv venv venv && uv pip install --python venv/bin/python numpy scipy soundfile matplotlib
export BAND_SAMPLES=/somewhere/samples BAND_BANK=/somewhere/bank   # outside the project

venv/bin/python fetch.py $BAND_SAMPLES
venv/bin/python band.py bank                      # once, 2 minutes, 1 GB
venv/bin/python band.py balance song.txt          # can the tune be heard?
venv/bin/python band.py render song.txt out.wav   # a file, never the speakers
venv/bin/python prove.py /somewhere/proof
```

The result is 48 kHz, 24 bit, stereo. One minute of music takes about 15 seconds and up to 2 GB of memory. The same score always gives the same file. Change `seed` for another take.

## A score

```
title   Foot of the tree
meter   4/4
tempo   1=62  5~66  11~58  11.75+0.25   # bar 1 at 62, glide to 66 by bar 5, to 58 by bar 11, wait 0.25 s at 11.75
lead    flute                           # the phrases of this part move the tempo
tail    5                               # seconds to ring after the last note

[flute] gain=-1
p (d5:1.5 f#5:.5 a5:1 b5:1 | > a5:3) , r:1 |

[piano.left] gain=-5
pp & d2:.5 a2 f#3 a3 & g2:.5 d3 b3:1 |
```

| Write | For |
|---|---|
| `f#5:1.5` | A note and its length in beats of a quarter note. `c4` is middle C. The length stays until you write another. `1/3` works |
| `r:1` `_:2` | A rest. Hold the last note for longer |
| `[c3 e3 g3]:2` `/[..]` `\[..]` | A chord. Rolled upwards. Rolled downwards |
| `( .. )` | A slur: one breath, one bow |
| `,` | The end of a phrase. The player breathes and the tempo settles |
| `ppp pp p mp mf f ff` | Loudness, from here on |
| `<` `>` | Louder or softer from here to the next mark |
| `*` `=` `!` `?` `~` | After a note: short, full length, accent, ghost, ring on |
| `{c#6}b5:2` | A grace note |
| `&` `&0` | Piano: change the pedal here, lift the pedal. One foot for all piano parts |
| `@pizz` `@short` `@arco` | Plucked, tongued, back to normal |
| <code>&#124;</code> | A bar line. The beats in every bar are counted, and a mistake is named |
| `[piano.left]` `[flute2]` | More parts for the same instrument |
| `gain` `pan` `far` `room` | For one part: dB, -1 to 1, 0 to 1, share of the room |

Other settings: `pickup 1` (beats before bar 1), `room 1` (0 is dry), `life 1` (0 plays like a machine), `rubato 1`, `lufs -18`, `ride 0.35` (how far a slow hand brings quiet and loud passages together). For short sounds write `lufs peak -12`.

**Do not write out what a player does by himself.** These come by themselves: the arch of each phrase, higher notes a little louder, the top of a chord above the rest, small differences in time, tuning and loudness, never the same recording twice in a row.

## The players

What is said about tone comes from measurements and spectra, not from listening.

| Name | Range | Best | Character |
|---|---|---|---|
| `piano` | g1 to f7 | a2 to c6, `pp` to `mp` | An old upright, played softly. Round, with a short breath. Its falling notes were made about 40% slower so that it sings |
| `harp` | a1 to d7 | d3 to a5 | Clear, warm, rings on. The highest octave is only a drop |
| `violin` | g3 to a#6 | a3 to c6 | One player with a narrow vibrato. g3 has none, it is the open string |
| `viola` | c3 to e6 | g3 to c5 | A small group. The best bed under a tune |
| `cello` | c2 to g5 | c2 to d4 | A small group. The warmest voice here |
| `flute` | c4 to d7 | e4 to c6 | Soft vibrato. Only one loudness was recorded, so keep it from `pp` to `mf` |
| `clarinet` | d3 to f6 | f3 to d5 | No vibrato, the steadiest player. At `pp` nearly a pure tone |
| `oboe` | a#3 to g6 | d4 to a5 | Clear and thin. Two notes of it say more than eight bars |
| `bassoon` | f2 to c5 | f2 to a4 | Friendly, a little funny. One loudness only |
| `violin.pizz` `viola.pizz` `cello.pizz` | a3–a6, c3–d6, c2–e5 | middle | Small steps, tiptoe |
| `bass` | e1 to c4 | g1 to d3 | Plucked. Sounds as written, so `d2` is its easy low note |
| `flute.short` `clarinet.short` `oboe.short` `bassoon.short` | g4–d7, d3–f#6, a#3–g6, e2–d5 | middle | Tongued notes, half a second. `*` uses them too |
| `kalimba` | g#3 to c#6 | b3 to a5 | Thumb piano. Small, close, a little buzz. Very much Tip |
| `marimba` | f2 to d7 | c3 to c5 | Soft mallets, dark and round |
| `balafon` | a#3 to g#6 | c4 to c6 | Dry wood, short |
| `glock` | f5 to c8 | a5 to e7 | Soft mallets, far back. A few notes for each piece |

`[wood]` has things to tap and shake: `claves claves2 stick block block2 block3 log log2 shaker shakerslap shells shellhit beads beadhit drum drumlow drumsoft drumsoftlow drumhand drumhandlow belltree pedaldown pedalup`. `claves=a6` tunes one to a note, `log+2` moves it by semitones. Their own notes are near: `log` d#3, `log2` a2, `block` f6, `block3` f6, `claves` b6, `claves2` and `stick` d7, `block2` f7. Stay within a fifth. `block` has two tones, and which one is stronger changes with loudness, so for a tuned tap use it at `p` or softer.

## Advice

- **Write for four or five players, not ten.** One tune, one soft bed, one thing that moves, and air.
- **Leave silence.** The room rings for 1.1 seconds, and that is part of the music.
- **The tune should be 3 dB above any other single part.** Use `balance`. With the pedal down the piano adds up: start its left hand at `gain=-5`.
- **Stay between `pp` and `mp`.** The recordings are most beautiful there. `f` is one moment in a piece, if any.
- **Long notes:** wind players breathe after 4 to 8 seconds, and the violin changes its bow after about 4. Longer notes work, but end the phrase if you can.
- **Fast slurs** below 0.15 s a note blur. The slurs are joined from separate notes, because the libraries have no recorded ones.
- **Below g2 one instrument at a time.** Small speakers show only the overtones, so double an important bass note an octave higher.
- **Effects:** wood, one pluck, one short chord. Write them in the key of the music. The small sounds use f g a c d, see [effects.md](effects.md). The examples are older and use d f# a. `room 0.5` and `tail 0.6` keep them short. A clave falls by 30 dB in 0.15 s, a block in 0.2 s, a log in 0.4 s.

## What was done to the recordings

1. **Two microphones become one place.** Both sides are lined up in time for each note, so that they do not cancel on one loudspeaker.
2. **Hiss** is lowered by at most 12 dB, learned from the silence of the same recording. Tiny ticks are softened.
3. **Tuning:** each recording is brought to a4 = 440 Hz. For long notes slow drift is also reduced by 80%. Vibrato is untouched.
4. **Loudness** is made equal, weighted like the ear. Three quarters of the difference in brightness to the neighbouring keys is evened out.
5. **Loudness layers:** the difference between soft and loud recordings was measured and is used as a filter, so one note can open and close smoothly and the change of recording is small.
6. **Endings** are the players' own, joined to the note in step with its wave.
7. **Left out:** recordings that do not settle on one pitch, throb or gurgle. They are listed by `band.py bank` or named under `drop`.

## Measured

`prove.py` plays every key alone and measures it with code of its own.

| Player | Keys | Worst tuning, cents | Mean, cents | Loudness spread, dB | Worst key, dB | Brightest step between two loudnesses, semitones | Clicks |
|---|---|---|---|---|---|---|---|
| `piano` | 71 | +2.0 | 0.3 | 0.7 | +2.2 (b6) | 4.2 | 0 |
| `harp` | 66 | -1.8 | 0.3 | 0.7 | +2.4 (g6) | 2.1 | 0 |
| `violin` | 40 | +4.0 | 1.0 | 0.5 | +1.3 (a#5) | 3.8 | 0 |
| `violin.pizz` | 37 | +3.5 | 0.7 | 0.6 | +1.6 (g#4) | 0.0 | 0 |
| `viola` | 41 | -4.9 | 1.3 | 0.4 | +1.2 (a#4) | 3.4 | 0 |
| `viola.pizz` | 39 | -3.7 | 1.7 | 0.9 | -3.0 (d#3) | 0.0 | 0 |
| `cello` | 44 | +2.6 | 1.4 | 0.4 | -1.1 (c2) | 3.9 | 0 |
| `cello.pizz` | 41 | +5.4 | 1.1 | 0.7 | +1.7 (a#3) | 0.0 | 0 |
| `bass` | 33 | -2.9 | 0.6 | 0.2 | +0.5 (a#3) | 0.1 | 0 |
| `flute` | 39 | +3.4 | 0.9 | 0.5 | -1.6 (d7) | 0.2 | 0 |
| `flute.short` | 32 | -2.8 | 1.1 | 1.0 | -3.4 (a#4) | 0.1 | 0 |
| `clarinet` | 40 | +1.3 | 0.6 | 0.5 | +1.6 (g4) | 1.1 | 0 |
| `clarinet.short` | 41 | +5.0 | 1.7 | 0.9 | -3.2 (d#3) | 1.3 | 0 |
| `oboe` | 34 | +1.1 | 0.6 | 0.4 | +1.5 (g5) | 0.6 | 0 |
| `oboe.short` | 34 | -2.7 | 0.9 | 0.8 | -2.0 (g6) | 0.3 | 0 |
| `bassoon` | 32 | -0.6 | 0.2 | 0.4 | -1.3 (b3) | 0.1 | 0 |
| `bassoon.short` | 35 | +1.4 | 0.3 | 0.5 | +1.3 (a#3) | 0.1 | 0 |
| `glock` | 32 | +0.0 | 0.0 | 0.4 | -1.2 (d#7) | 0.2 | 0 |
| `marimba` | 58 | +0.9 | 0.1 | 0.2 | +0.5 (a6) | 0.0 | 0 |
| `kalimba` | 30 | +1.5 | 0.3 | 0.4 | +0.8 (f5) | 0.3 | 0 |
| `balafon` | 35 | -0.7 | 0.2 | 0.4 | +0.9 (a5) | 0.3 | 0 |

- **Two notes** are just outside 5 cents: `e4` and `f4` of `cello.pizz`, at 5.4. Plucks last half a second, so their pitch depends a little on where in the note you look.
- **Room:** 1.1 s, from 1.3 s in the bass to 0.5 s at the top. A steady tone changes by 2 dB (standard deviation) from key to key, as in any real room.
- **On one loudspeaker** the examples lose 0.7 dB, so nothing cancels.
- **Loudness and peaks** agree with ffmpeg's meter: `dusk` is at -18.0 LUFS with a true peak of -4.2 dB.

Nobody has listened to it yet. What numbers cannot tell: whether the old piano is charming or tired, whether the slurs convince, and whether the room feels warm.

## Into the app

`crates/app/bundle/build.sh` packs `effects/` and `music/` with `cargo run --release -p sound --bin sound-pack -- assets/sound OUT`. It checks every file after packing, and refuses more than 25 MB. Without a folder `music` there is no music, and everything else works.

`music/` holds `tour-1.wav` to `tour-6.wav`, `lift-1.wav` to `lift-5.wav` and `leap.wav`, and the numbers from the composer's notes in `notes.json`:

```json
{
  "tempo": 66,
  "beats": 4,
  "loops": { "tour-1": [0, 1396364] },
  "lifts": { "lift-1": 2 },
  "lands": 96000
}
```

| | |
|---|---|
| `tempo`, `beats` | Beats a minute and beats in a bar, the same everywhere |
| `loops` | The first sample of a loop and the one after its last. Left out, it is the whole file. A loop needs whole bars, to within 1 ms |
| `lifts` | Bars after which the next loop begins. Left out, as many as fit. The rest of the file rings on over it |
| `lands` | The sample of `leap.wav` at which Tip lands. He pushes off on the first beat, 7,680 samples in, and flies for one bar of 90,000, so the whole run-up is heard |

**The music:** "Two Warm Paws", in 6/8 with 64 beats a minute, so a bar has 90,000 samples. F major, F major, D minor, B flat major, F major, F major from the foot of the tree up. Every loop has twelve bars, and every lift one. It was made with a later `band.py` than the one here, and its scores are not in this folder, so the files cannot be made again from it.

**The joins** are those of the composer, in `crates/sound/src/score.rs`:

- A loop can be left at every bar line. It fades on one S curve from 7,200 samples before the line to 6,720 after it. All pieces have 7,680 samples before their first beat, so no beat of the old one is heard over the new one.
- The lift begins on the line, at full loudness. One bar later the next loop fades in over 6,720 samples, while the rest of the lift rings on. The first loop of all comes in the same way.
- Whoever moves on too late for the whole fade leaves at the next line.
- A loop is always entered from the lift that was written to lead into it, also on the way down and after a long way: `lift-3` leads to stop 4 from everywhere, and `lift-1` to stops 1 and 2.
- Whoever turns back before the fade hears nothing of it. After that the lift is played to its end, and the way goes on from there.
- The leap does not wait for a bar line, because Tip does not. The loop is gone 0.29 s after its run-up has begun.

The test `the_app_joins_the_music_as_its_composer_did` compares the way up with the composer's own, sample by sample, apart from the 0.29 s in which the loop gives way to the leap. The composer wrote no way down and no change of mind. Those have tests of their own beside it, with pretended music.

`signature.wav` is left out, because nothing in the app plays it yet. The music plays 6 dB below its own loudness, so that the small sounds are heard over it (`GAIN` in `crates/sound/src/score.rs`).
