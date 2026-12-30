# Two Warm Paws

A twelve-bar tune for Tip. Two quick steps, then he goes quite a bit higher than you expect. A4, C5, F5, back through E5 and C5. He nearly gets all the way home, then the bass slips up to G-flat under D-flat and the whole room changes colour for one bar. The light in the climb picture made me want that moment. The small figure against the enormous tree gave me the scale of the opening.

[Listen to the climb](out/whole.mp3) · [Hear the signature](out/signature.wav) · [Read the theme in its final setting](out/scores/tour-6.txt)

## Playback

All WAVs are stereo, 48,000 Hz, 24-bit PCM. Positions count stereo sample frames from zero and exclude the end. The grid is 6/8 at 96 quarters per minute, or 64 dotted quarters per minute. One eighth is 15,000 frames, one bar 90,000 frames (1.875 s). The players take and return a little time inside a bar. The bar lines never move.

| File | Stop | Tonal centre | Loop in frames | Time in whole.mp3 |
| --- | --- | --- | --- | --- |
| tour-1.wav | Moss at dusk | F major | [0, 1080000) | 0:00.000 |
| tour-2.wav | Acorns in pairs | F major | [0, 1080000) | 0:24.375 |
| tour-3.wav | The bending branch | D minor | [0, 1080000) | 0:48.750 |
| tour-4.wav | A roof of leaves | B-flat major, turning to F | [0, 1080000) | 1:13.125 |
| tour-5.wav | The violet hour | F major, G-flat in bar 7 | [0, 1080000) | 1:37.500 |
| tour-6.wav | A hollow full of light | F major, G-flat in bar 7 | [0, 1080000) | 2:01.875 |

Every loop lasts 22.5 seconds. Repeat the PCM directly without any gap or fade. The room and the last notes of bar 12 already wrap into bar 1. For a fresh entry only, fade the loop up over 6,720 frames. The 7,680-frame lead before the first beat is common to all the grid cues. It lets the players breathe or begin a rolled chord. Keep it in place.

**Every stop can be left after any bar.** Schedule the next file at one of these offsets in the current repeat, in frames.

    90000  180000  270000  360000  450000  540000
    630000 720000  810000  900000  990000 1080000

1. For stops 1–5 start the matching lift at that offset. For stop 6 start leap.wav. Fade the outgoing loop from full gain 7,200 frames before the offset to zero 6,720 frames after it. Let it wrap if necessary. Use a smooth S curve, as in route() in out/render.py. If a request comes too late for the full fade, schedule the next bar.
2. Each lift is one bar. Start the next loop exactly 90,000 frames after starting the lift. Let the remaining 36,000 frames of the lift ring over it. Each lift file contains 126,000 frames (2.625 s) including this tail. Their harmonies are C, A7, F7, C7 and C7 respectively. Each introduces a sound from the next stop.
3. Leap.wav starts at 2:24.375 in the preview and lasts 264,000 frames (5.5 s). The landing is on the second downbeat, about 2.035 s in, on F major. Play to the end. The independent F major signature takes 132,000 frames (2.75 s). It has its own slight acceleration from 106 to 115 then eases to 88 quarters per minute.

The 320 kbps MP3 takes the route above with twelve bars at every stop. Use the WAVs for interactive playback. The kit's two CC0 libraries are the only sound sources. No extra recordings or effects assets are needed.

## Rebuild and checks

From the kit root with its environment active and bank prepared, run `python out/render.py` and then `python out/check.py`. Both use ffmpeg. The editable kit scores live under out/scores, with all three starting ideas under sketches. The complete theme is the piano right hand in tour-6. The new score option `lockbars 1` keeps phrase rubato inside the grid. The renderer folds the room across the loop point and masters with audio from both sides of the seam.

I checked durations, format, level and true peaks, continuous joins at the loop boundaries, all 72 departures and the five overlaps into new stops. No click flags on the WAVs. These are the final ffmpeg measurements.

```text
tour-1        1080000  -19.0 LUFS  -4.5 dBTP
lift-1         126000  -19.0 LUFS  -4.3 dBTP
tour-2        1080000  -18.6 LUFS  -5.2 dBTP
lift-2         126000  -18.7 LUFS  -5.5 dBTP
tour-3        1080000  -18.3 LUFS  -4.4 dBTP
lift-3         126000  -18.5 LUFS  -5.8 dBTP
tour-4        1080000  -17.9 LUFS  -5.1 dBTP
lift-4         126000  -18.2 LUFS  -6.6 dBTP
tour-5        1080000  -17.6 LUFS  -3.7 dBTP
lift-5         126000  -18.0 LUFS  -3.6 dBTP
tour-6        1080000  -17.3 LUFS  -5.4 dBTP
leap           264000  -17.0 LUFS  -4.6 dBTP
signature      132000  -18.6 LUFS  -3.0 dBTP
whole         7194000  -18.0 LUFS  -3.6 dBTP
6 wraps, 72 exits and 5 lift tails checked

```

## The room before writing

I listened to each dry chromatic scale and then the little played example in the room. Times below are local to those files. The scales are now saved by prove.py alongside the phrases.

* **Dusk** — 0:00–0:07 is the size of the clearing in the picture. I love the hesitant treble reply. At 0:10 the flute gets very close. By 0:19 it wants my whole attention. At 0:26–0:36 the sustained parts run together and the bass makes it feel like a much bigger animal. At 0:44 the bright flecks are lovely. There's a faint brushing sound as it dies away around 0:48.
* **Piano** — Warm felt with a definite little hard centre. Lovely between about 0:22 and 0:48 on the scale. By 1:00 there's a hollow knock alternating with a little whistle and by 1:14 I hear the mechanism first. The phrase gets glassy at 0:08–0:10. The bottom of the last chord at 0:13 takes up a lot of room. Keep the middle, use the low end singly.
* **Harp** — The bottom few notes accumulate into a growl. A little swishing behind the notes around 0:17–0:22, then a beautiful dry point opening into a round sound at 0:33–0:48. The high end turns into the clink of cups. In the phrase the roll at 0:07 sounds almost strummed. I like the long space after 0:11 better than the run into it.
* **Violin** — The low end has character. By 1:10 the vibrato is sawing away very fast and high, tiring long before the end. The phrase exposes the little scoop from one sample to another at 0:02, 0:10. **Pizz** has a delightful drop sound at 0:10–0:17 on the scale, then a very conspicuous change to a longer ring around 0:20. Top sounds like a small pan. Good in twos.
* **Viola** — I can hear the section change size between adjacent notes at 0:03–0:10. The middle is velvety. The slur down at 0:09 in the phrase sounds rubbery and the final held D is lovely. **Pizz** has two attacks on some middle notes, almost like a little flam, and somebody shifting in a chair at 0:17–0:24. The phrase at 0:01 is too clattery.
* **Cello** — There's a little ghost after the release, especially on the first two keys. The band from 0:20 to 0:42 has a beautiful grain. Too vocal above 1:06. The singing second phrase at 0:09 is the bit I'd keep, with less sliding. **Pizz** is wonderful in the first five seconds, then the attack changes from soft to a hard slap and back (0:10–0:16, also 0:01 in the phrase). The little wobble at 0:39 is distracting. Use softly.
* **Bass** — Lovely weight at 0:14 but the hiss comes up in gusts, unmistakable room movement at 0:36–0:40, and a tick near 0:10 in the phrase. Leave out.
* **Flute** — Low notes pulse almost like a tremolo. Around 0:22–0:39 there's a sweetness, then a very sharp whistle. I like the quick turn at 0:08–0:10 in the phrase more than the high held B. **Short** is a little puff of air, lovely low, squeaky after 0:30, very birdlike at 0:02 in the phrase.
* **Clarinet** — Gorgeous warm hollow middle, particularly in the slur at 0:01–0:04 in the phrase. I hear birds or a squeak behind the first five notes, then quite a lot of key movement at 0:40–0:52 and a clack at 0:07 in the phrase. Shorten the release. **Short** is almost a hiccup, too consistently clipped in the phrase. The change at 0:26 in the scale is quite abrupt.
* **Oboe** — Reedy, very near. The attack seems to split in two around 1:00. The pause at 0:07 in the phrase has a bump in it. **Short** gets almost brassy at 0:20, particularly that one sharp note at 0:03.8 in the phrase. Too pointed here.
* **Bassoon** — Rich low down, rather pinched at 0:38, then a much softer round flute-like sound around 0:50. The phrase has a lovely long exhale at 0:10. **Short** makes a definite cartoon walk in the phrase. I like the softest notes at 0:16–0:20 on the scale.
* **Glock** — The pitch hangs in the air a very long time at the bottom. Hard little stars at 0:24 and up. In the phrase the ring after 0:06 is prettier than the strikes.
* **Marimba** — Lovely smoky bottom but long enough for a second note to cloud it. Very pure from 0:18–0:39. By 0:50 it could be a device beeping. I love the softer lower reply at 0:02 in the phrase.
* **Kalimba** — A tremendous buzz below 0:12, sweet with a little rough edge from about 0:14 to 0:27, metal abruptly louder at 0:29. The two quick notes at 0:03 in the phrase feel like Tip's hands. Give them space.
* **Balafon** — Lovely dry sound in the middle (0:12–0:21). Air cuts off suddenly behind the last few keys. The phrase at 0:03 sounds like a succession of doors knocking. Too busy here.

## Three sketches

The scores are in out/scores/sketches. I reduced the little portamento at joins and trimmed clarinet, cello and viola releases before making these.

* **Two Warm Paws** (6/8, F) — I could sing it back, including the rest before the first two steps. At 0:07 the kalimba answers. At 0:11–0:14 the floor briefly moves up a semitone and comes back down, which makes F sound warm all over again. Too much hammer and pedal in the gaps, the D-flat accents itself too hard, and the final kalimba at 0:21 is almost a second ending. This one wins.
* **Acorn Pockets** (2/4, D Dorian) — Wonderful gait at 0:01 but the low pluck at 0:02 sticks out and at 0:05 the tiny clarinet bark turns it into a sight gag. It needs a character moving at exactly that speed. A reader could be sitting still.
* **Lantern in the Rain** (3/4, E-flat) — Beautiful floating entrance. By 0:05 the viola is almost another flute, then the high flute at 0:11 begs for attention. At 0:18 it feels like a goodbye. Keep the long breaths for above the leaves.

I lowered pedal and key return sounds after the sketches. I wanted to keep a sense of the hand lifting off the key without hearing somebody walking around in the room.

## Listening rounds

Times here are in whole.mp3, except where a cue is named. Each pass includes the whole climb, the leap and the separate signature. A note describes what I heard before the next change.

**1.** 0:22–0:27 suddenly sounds like toy percussion, especially after the soft answer at 0:21. The cello thwacks away at 0:26, 0:33 and 0:41. The first piano reply at 0:29 could be in the same room as the opening if the bass and tines weren't so big. Darken the store, make the marimba more of a cushion and let a sustained piano chord bridge the lift. At 1:09 there is an audible breathy scrape. At 1:15 the harp is hard, almost a second piano. 2:24 has too much daylight before takeoff. The signature loses its tail near 0:02.

**2.** 0:26 the low slap still gets through and 0:39–0:45 sounds insistently plunky. Try giving the tune back to the piano at 0:39. At 0:49 and 1:09 I hear the intake and cutoff of the clarinet very distinctly. Shortening the recorded tail alone didn't cure that. At 1:11–1:13 and 1:35–1:38 it sounds as if the players stop and wait for the scenery to change. Give each lift its own decay across the next downbeat. The held E against the harp F at the treetops feels tight.

**3.** 0:39 the reply has shape again. 1:09 the key noise is gone, but the air in the F is still conspicuous. 1:11 the last C-sharp of the harp pushes towards D just as the lift goes to F. At 1:13 the clarinet restarts on the same pitch. 1:15 and 1:29 those high harp attacks are still much too bright. The held F in the second bar makes the tune blur, try a lower D. 1:53 the flute gets quite strident. Signature 0:01.4 the chord lands with a bang.

**4.** Wrap auditions, last two bars to first two, plus exits after bars 3, 7, 5, 9, 7, 4 respectively. The natural loop of 1 and 6 makes a rather obvious pause around the kalimba (0:21 and 2:23). Exit 3 after bar 5 cuts the clarinet off mid-word, even with the fade. The same thing at stop 5 after bar 7. Ease out earlier and let the first notes of the lifts roll in under it. At 1:23 and 1:27 the harp is now actually louder than at the top, take out the dynamic jump. 0:43 the bare piano chord is poking through.

**5.** Exits after 1, 2, 7, 10, 9, 7. The little roll makes 3 into 4 smoother. Lift 4 at 1:36 has become a second announcement of the flute, too high too soon. Lift 5 at 2:00 repeats almost exactly the piano just before it. At 2:24–2:26 I like the rush of the harp but the high landing makes me flinch and the bottom of the chord fades too fast. The piano wants to breathe between the two hands. Let the clarinet move one more step after touchdown.

**6.** At 0:03–0:06 and 2:04–2:08 I can predict the next piano attack a bit too well. Give a little time back to the ends of the phrases within each bar. At 0:27, 0:31, 0:41 the thump is actually the marimba, looking at the part balances. Thin the chords and vary the spacing. At 0:32 the low kalimba buzz sustains through the space. 2:10–2:14 the hollow sounds close to the first stop, let the two lower voices come through. 2:27 I like the last little step down, though the high A dies over a bare fifth. Put the third in the piano too.

**7.** 0:26–0:27 cleaner. Now the absence of a low voice behind the piano in the store is too obvious at 0:28, 0:35–0:38 and 0:43, where the ground drops away. The bass follows everything on the beat. Give it a few offbeats and some quiet held left hand. 1:03 after the clarinet floats up there is a rather square return to the opening. Make this a question. 1:15 and 1:29 the same bright A jumps out twice. 1:39–1:41 the F over the piano E has a rub I don't want in this light. 1:48 the distant D-flat in the flute and 2:13 the much closer piano version make a lovely pair.

**8.** Full range and a second quiet mono listen rolled off below 210 Hz and above 7.6 kHz. 0:15–0:18 the quiet right hand gets buried under the low chord. 0:24–0:27 and 0:31–0:33 those taps are still quite naked on a small speaker. Try a shadow of the tune under them. There's a new crunch at 0:41 where the piano holds an E against the F in the answer. At 1:04 the high piano note is lovely but I hear the hammer above everything. At 1:39 it still feels as if the flute leans over my shoulder. At 2:26 the landing stays warm on the narrower playback.

**9.** At 0:15 that was too much of a correction, the first F sounds repeated literally instead of remembered. At 0:46.9 the A pluck still sounds like somebody putting their foot down. At 1:11.5 the harp roll into the lift sounds oddly emphatic after the other plucks. The upper harp is much kinder now. At 1:30 a sudden bow swell under the return catches my ear. The last leap at 2:24 still carries the tune and the final chord really sings. The separate signature is recognisable, but 0:00–0:01 feels like a countdown. Try a little more movement into the top.

**10.** Rechecked all wraps and exits 6, 9, 3, 5, 1, 6. The extra air in the first loop feels right. But 0:49, 1:00.5 and 1:07 have almost the very same breath attack on clarinet. It draws attention to the samples when I come round again. Slur in from a lower pickup on the middle one. 1:26.5 the last two tines are by themselves for a fraction too long before the harp picks up. 2:00–2:01 the final piano note on the lift is still sounding when the first note in the hollow comes in. Make it an intentional common C. The signature now swings into the high note very naturally.

**11.** A full uninterrupted musical pass. At 0:24 the change from felt to little hard points makes sense with the handoff now. At 1:00 the lower pickup makes the line lean forward. The clarinet at 1:12 is still the most conspicuously played gesture but the extra step into E-flat lets the new key arrive naturally. 1:26 the tines sit inside the bow. At 2:00 the C is already home, then the piano says how we got there. Nothing I'd change on this listen.

**12.** Rendered the entire set again from the saved scores. I listened back through the last chord and signature, then to a reel of all twelve approaches to each of the six changes. At 0:46 the second lift has lost the footfall. At 1:12 I hear Tip taking another step, at 1:48 I hear the light change. The last two little taps at 2:23 leave just enough of a gap for the jump. The signature sounds like the same hands. I wouldn't change the balance or phrasing. The regenerated audio matched the previous pass byte for byte.

## What still catches my ear

The clarinet around 1:12, especially if you leave the branch after bar 5. It has to stop one thought and almost immediately start another. I can hear how neatly each note starts, especially after hearing the transition several times. A player would probably vary that breath on each ascent. The gentler attack, extra passing note and short fall away from the outgoing bar were the best compromise I heard. Long stays will repeat exactly the same performance every twelve bars.
