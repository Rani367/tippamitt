# The small sounds

`python effects.py previews` makes two previews: `task.mp3`, in which Tip understands, works, pauses before a final action and confirms it, and `all.mp3`, with all 44 cues in the order below and a second between files. The app is built from the stereo WAVs in `effects/` at 48 kHz and 24 bits. The crate `sound` packs and plays them.

**One family.** A small wooden room puts Tip close by. The soft edge of a muted frame drum is his mitten. A brush before the contact means he is reaching for bark. A soft compression after it means a foot has landed. The pitched sounds draw on F, G, A, C and D. In the task, a hanging G asks what happens next. The F in the answer says the action is complete.

**The key is that of the music.** The tour is in F major, D minor and B flat major, and these five notes belong to all three. No two of them are a semitone apart, and none is a semitone from the home chords of F major and D minor. The set was made in D, E, F♯, A and B and approved by ear there. All of its notes then moved up by a minor third, so every step and every chord stayed what it was. Knocks, grips and leaves have no key and did not move. **Only the moved set has not been heard by anybody yet.** For one bar near the middle of stops 5 and 6 the music itself leaves the key, and no set of notes fits there.

## When none may sound

1. **Never while a person is speaking**, to Tip or to somebody in a call.
2. **While the microphone is open, only sounds that are heard for up to 1.6 s, and only as long as nobody speaks.** With hands-free it is open most of the time. The microphone is told what the loudspeaker plays, so Tip does not take himself for a person. That leaves out `thinking`, `sleeping` and `heads-up`: whoever says "stop" during those two seconds has to be heard at once. No music and no forest either.
   - The person presses the shortcut, or says the name: neither `listening` nor `waking`. The hollow is the answer. The microphone must never wait for a sound.
   - The person clicks Tip: `listening` first, and the microphone opens 0.35 s after it began.
   - Tip has asked something: only `needs-you`, and the microphone opens at once.
3. **Never over Tip's spoken words, and not beside VoiceOver**, which says everything that a sound could say. The sound comes first, then the words. After `sent` wait 0.6 s, after `needs-you` 0.9 s. If Tip says a heads-up aloud, it has no sound.
4. **Never when sounds are switched off, another app uses a microphone, a Focus is on, or the screen is being shared or recorded.**
5. **Never two at once.** The stronger one wins, and the other is dropped and not saved for later: `stopped`, `needs-you`, `stuck`, `sent`, `heads-up`, `listening`, `heard`, whatever the person touches, all others, and last the pats of `step`, `bark` and `paw`. `step` waits until 0.5 s after any other sound.
6. **Never late.** A sound that cannot start within 150 ms of what it is about is dropped. `stopped` and `sleeping` are the exceptions: if somebody's last word is still ending or the microphone is still closing, they may come up to 0.4 s late.

If a person begins to speak while something sounds, fade it out in 60 ms.

Every sound has a picture or words that say the same. Nobody needs to hear anything to use the app.

## While he works

Loudness is that of the loudest 0.4 s, in LUFS. "Heard for" is the time until it has fallen by 30 dB.

| File | When | What it is | Heard for | Loudness |
|---|---|---|---|---|
| `listening` | The microphone is about to open, see rule 2 | A short F rising to C on marimba and kalimba. The file ends at 0.35 s | 0.30 s | -21.5 |
| `heard` | The request was understood, and Tip has to think about it for more than a moment | One nod on F with a pat | 0.6 s | -25 |
| `thinking` | Only after 3 s of thinking, **once for each request**. Fade out in 200 ms when he begins to act | D, A, a pause and C. The viola holds the space while a little wooden acorn turns | 2.9 s | -29.5 |
| `step-1` to `step-6` | Each real click or key press of a task. At most one every 0.4 s. Never the same one twice in a row. None while he types text | Muted drum followed by the higher sound of the slit drum | 0.16 s | -29.5 |
| `heads-up` | The two seconds before something final | Harp and marimba climb C, D, G under a breath. The G stays unresolved | 2.0 s | -23 |
| `sent` | It was sent or done, and that was checked. After `heads-up` start it at **exactly 2.000 s** with no extra gap | A low F under a single brushed harp chord that opens onto a high F | 1.0 s | -21.5 |
| `needs-you` | An approval, a question, or a part that only the person can do. Once. **Never repeat it** | A quiet pluck, then one clarinet breath lifting from A through C to D | 1.1 s | -20.5 |
| `stopped` | Esc twice, "stop", or the person takes the mouse. At once | A palm damps a harp string against a muted thud | 0.22 s | -22.5 |
| `stuck` | He cannot go on. In place of `needs-you`, not after it | A slipping acorn, then a short D to C sigh from viola and harp | 1.5 s | -23 |

- **Stop during the heads-up:** fade `heads-up` out in 40 ms and play `stopped`. `sent` does not come.
- **Done, but not confirmed:** play `heard`, not `sent`. A sound must not claim more than the words do.
- **A short task:** if everything is over within 1.5 s, play only `sent`, without `heard` and `step`. Nobody can know that beforehand, so `heard` waits for 0.12 s, by which time a quick command is at work, and no `step` is heard in the first 1.5 s.

## Coming, going, and things that are touched

| File | When | Heard for | Loudness |
|---|---|---|---|
| `waking` | He wakes for the first time after a start, or after an hour of sleep. Not at every shortcut | 1.5 s | -24 |
| `sleeping` | The person sends him home while he only listens, with Esc. Not when he falls asleep by himself, because nobody is looking | 2.6 s | -26.5 |
| `memory` | "Remember that …" was kept. In the tour also for an acorn that drops into the store | 0.7 s | -25 |
| `tick` | A tick is set in a list | 0.25 s | -27.5 |
| `button` | A button in the tour, when it is pressed. Nowhere else in the app. In the practice window Tip's own work sounds like the real thing | 0.2 s | -26.5 |
| `switch-on`, `switch-off` | A switch in the tour or the settings. The first goes up, the second down | 0.25–0.29 s | -27 |

## The tour

The names in the last column are those of `ui/src/onboarding/moments.ts`.

| File | When | Heard for | Loudness | Moment |
|---|---|---|---|---|
| `page-up`, `page-down` | The camera sets off. In place of `button`, not after it | 0.50–0.54 s | -26 | `climb` |
| `bark-1` to `bark-6` | Each mitten that takes hold of the bark, at that very moment, in a changing order. Skip every other one if they come faster than 0.25 s | 0.22–0.27 s | -28.5 | inside `climb` |
| `paw-1` to `paw-4` | A foot on wood or moss, also his arrival on a branch | 0.2 s | -29 | `landed` |
| `leap` | He pushes off, spreads his skin and is gone. The rush fades when the flight of 1.25 s ends | 1.25 s | -23.5 | `leap` |
| `landing` | Both feet are in the notch: 1.25 s after `leap` begins | 1.0 s | -22 | with the first picture in the notch |
| `leaf-1` to `leaf-3` | His mitten brushes the leaves beside the branch as he leaps off. At most every 8 s | 0.48–0.61 s | -29 | inside `climb` |
| `night-forest` | The bed. Under music it is 9 dB softer. Fade in over 2 s and out over 1 s. It goes round after exactly 2,304,000 samples | 48 s | -29.5 loudest, -33.8 integrated | from `stop` to `over` |

Where a stop has the microphone open ("Say hello"), the bed and the music fade out before it opens and return a second after it closes. While Tip says a word they are 14 dB softer.

## Tip's own voice

A clarinet or flute bends like speech, with a mitten in front of the bell. Play a word only while Tip is visible, never beside real spoken words, at most one a minute, and never to ask for attention.

| File | When | What it is | Loudness |
|---|---|---|---|
| `tip-hello` | The first stop of the tour, and the first time in the notch | Two syllables, the second one higher | -24 |
| `tip-curious` | He notices something: the pointer comes near for the first time | "Hm?", down a little and up | -24.5 |
| `tip-pleased` | The practice task worked, a thank you | Three little flute pulses, the last almost swallowed | -24 |
| `tip-sorry` | He made a mistake himself. In place of `stuck`, not after it | "Oh", sinking, and the mitten closes | -25.5 |
| `tip-asleep` | Once, a second after he curls up, only if the window is open. Never as a snore that repeats | A breath in, a breath out, and a very small hum | -28.5 |

## For the person who builds it in

- **Play the files at full volume.** They are balanced against each other, and the system volume does the rest. The present taps are played at 0.5.
- **Pack the wav files, not the previews**, which fade the forest at its outside edges. `sound-pack` puts the end of a loop before its beginning and its beginning after its end, so that packing leaves no trace at the seam.
- **Open the loudspeaker before a sound is needed.** Every sound begins within 2 ms of the start of the file. `night-forest` begins in the middle of the wind.
- **Repeats:** `step`, `bark`, `paw` and `leaf` need a random choice that never takes the last one again, and a volume that differs by up to 1.5 dB.
- **Everything above is in the code:** the rules in `crates/sound/src/rules.rs`, what belongs to which event of a task in `crates/app/src/agent/cues.rs`, and the moments of the tour in `crates/app/src/sounds.rs`.
- **Not used yet:** `tip-hello` for the first time in the notch.

## Listening guide

Times in `all.mp3` are rounded to a tenth of a second. The preview includes the entire 48-second forest loop.

| Start | Cues |
|---|---|
| 0:00.0 | Listening, heard, thinking |
| 0:07.9 | Six steps |
| 0:16.9 | Heads-up, sent, needs-you, stopped, stuck |
| 0:29.9 | Waking, sleeping, memory |
| 0:39.9 | Tick, button, switches |
| 0:45.9 | Page up and down |
| 0:49.5 | Six bark grips |
| 0:58.5 | Four paws |
| 1:04.5 | Leap, landing, three leaves |
| 1:15.3 | Night forest |
| 2:04.3 | Hello, curious, pleased, sorry, asleep |

## Rebuild and listen

After the sample and bank setup in [README.md](README.md), run `python effects.py` to render, check and build both MP3s. To rebuild just two cues, run `python effects.py heard sent`, then `python effects.py check` and `python effects.py previews`. All the recordings come from the two CC0 libraries in `picks.txt`. See [the listening notebook](listening/sounds-1/NOTES.md) for the design passes, which were made in the old key.

The preview command also writes listening tests to `scratch/`. These are examples for judging the sounds together. In the app, keep the silence and timing rules above.

| WAV | Listen for |
|---|---|
| `steps` | Twenty pats at different intervals and levels |
| `finish`, `cancel` | The exact 2 s handoff and an interruption at 1.2 s with a 40 ms fade |
| `task` | Heard, four steps, warning at 4.05 s, answer at 6.05 s |
| `ask` | One request after 2.6 s of quiet |
| `tour` | A page, three grips, two feet and hello. The forest wraps at 5 s |
| `flight` | Landing 1.25 s after takeoff |
| `words` | All five inflections side by side |

`check` measures the delivered WAVs. The first audible level is 40 dB below each cue's maximum on a 1 ms envelope. The body column uses 12 dB below maximum. The end column compares the last millisecond with the maximum. Only the forest stays live there. The loudness check includes 400 ms windows crossing the forest seam.
