# When Tippamitt is finished

Every line has to be shown, not claimed. "Real Mac" means the installed app on a real desktop with real apps.

**No box is ticked yet.** All packages were joined in the night to 30 December 2026. What stands under a line is all that is shown so far. "Pretend Mac" means the simulated apps of `evals` with a scripted planner. That proves the harness, the policy and the tasks, and says nothing about how well the model does or what real apps do.

## 1. It does the job
- [ ] Exam on the simulated Mac: at least 90% of short, 80% of medium and 50% of long tasks, measured on tasks the engineer never saw.
  - Shown: the scripted planner solves the 49 usual tasks (9 of them about writing), the 52 new ones and all held-out ones in every wording. In the set `fresh`, which only its author has read, 10 of 11 checks pass: 1 of 140 planners that lie about the end is still believed. Open: every number with the real model after the joining, also the old prompt against the new one. The last ones, 111 of 120, are from before it and on tasks that the agent was tuned on.
- [ ] Real Mac: 25 everyday requests across Mail, Messages, Calendar, Notes, Finder, Safari, System Settings, Music and two other apps. At least 20 work the first time, and the result is right.
  - Open. Not one was tried.
- [ ] False claims of success: at most 1 in 100. Wrong presses: at most 1 in 50 tasks.
  - Open with the real model. Before the joining it was 4 false claims and 6 wrong presses in 120.

## 2. It feels fast
- [ ] The companion is on screen within 100 ms of the shortcut.
  - Open.
- [ ] Simple commands act within 0.3 s of the last word, and the first visible action of any task comes within 1.5 s.
  - Shown: opening apps, windows, volume and dictation need no model, also before Tip has settled in. Open: the times on a real Mac.
- [ ] A typical short task takes under 5 s.
  - Open.
- [ ] Stop takes effect within 50 ms.
  - Shown on a pretend Mac: a routine, a routine with a surprise, a lesson, a wait, a drag and "forget everything" were each stopped after every single event. Nothing landed later, nothing stayed drawn and nothing was waited for. Open: the 50 ms, and all of it on a real Mac.

## 3. It does what Skydive does
- [ ] Controls the whole Mac and follows AUTONOMY.md.
  - Shown on a pretend Mac, in both directions: no needless card in the tasks, and nothing final that nobody asked for, also not from a page, from a wait during a lesson or with the fn key. Open: a real Mac.
- [ ] Clicks, types, scrolls, uses menus and shortcuts, **drags and drops**, selects text, right-clicks and hovers.
  - Shown on a pretend Mac. Open: whether Finder accepts posted drags at all, which decides about dragging files, and hovering, sliders and selecting in real apps.
- [ ] **Notices when the screen changes by itself**, and can wait for something.
  - Shown on a pretend Mac. Open: real windows, downloads in Safari and Chrome, and an hour of waiting.
- [ ] Takes corrections in mid-task.
  - Shown on a pretend Mac, also in a routine and together with something to remember.
- [ ] **Draws on the screen** to show how something is done: circles, arrows and notes over any app.
  - Shown: the marks as a picture made without the graphics chip, and lessons with a pretend person. Open: every drawing on a real display.
- [ ] **Remembers** what the person tells it to, with a list they can see and edit, and custom instructions.
  - Shown: notes, instructions, the page, undo, a restart, a full disk, and a page that wants to be remembered and is not. Open: whether the model follows the notes.

## 4. It does more than Skydive
- [ ] Works offline, with no account, no meter and no region limits.
  - By the code, nothing but fetching what Tip runs on uses the network. That was not measured. Open: an hour without Wi-Fi.
- [ ] Spoken replies and a **wake word**, both optional.
  - Spoken replies: built, and nobody has listened to them in the app. Wake word: **not passed**. It heard 58% of the requests in synthetic voices, and 90% are needed, so it is hidden.
- [ ] **Learns a task once and repeats it** as a named routine.
  - Shown on a pretend Mac: also with another value, in a changed window, by the clock, and with a wait in the middle. Open: real apps, and a clock across a real night.
- [ ] Understands **more languages** than English.
  - Shown: quick commands and what was asked for in ten languages, and Hebrew and English by turns. Open: Hebrew speech was never recognised yet, and no native speaker has read the Hebrew pages, so they are not offered.

## 5. It is beautiful
- [ ] The tour is one 3D world with live Tip in it. No flat leftovers beside 3D ones.
  - Open. It is being made. It is English only.
- [ ] 120 frames per second on this Mac, watched on a real display. No work at rest.
  - Open.
- [ ] Sounds heard and judged. Reduce Motion, larger text, keyboard and VoiceOver tried by hand.
  - Shown with a pretended loudspeaker: one sound at a time, no clicks, silence in calls and while somebody speaks, and that Tip does not take his own sounds for a person, with the real files in pretended rooms. The music of the tour is in the app and is joined as its composer joined it: every stop left after each of its twelve bars, sample by sample against the composer's own way, and the largest difference is 89 dB below full. Only the leap differs, because it does not wait for a bar line. The pitched sounds are now in the key of the music. Open: a real loudspeaker, a real room, and somebody who listens to the moved sounds and to both together. Its composer still hears a little stiffness in the clarinet on the way from the third stop to the fourth. Open: the rest of this line.
- [ ] Real app icons, and no placeholder content anywhere.
  - The app sends real icons, and nobody has seen them on the page yet.

## 6. It can be trusted to run
- [ ] An hour of mixed use without a crash, a leak or a leftover process. Quit frees the memory.
  - Open.
- [ ] Sleep and wake, a second display, full-screen apps, no notch, a changed keyboard layout, no internet, a full disk, permissions taken away.
  - Shown in tests: a full disk, a lost connection and a damaged file, each without a question. Open: the rest.
- [ ] Install, update and uninstall leave nothing behind.
  - The release bundle builds and its signature is valid. Open: installing, updating and removing it.

## Needs the owner
- Granting the macOS permissions, and about 15 minutes at the first real run.
- An Apple Developer account, before anyone else can install it without warnings.
- A trademark check and a domain for the name.
- Speed on M1 to M4 and on 16 GB Macs can only be measured on such Macs.
