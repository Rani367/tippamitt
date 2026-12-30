# When Tippamitt is finished

Every line has to be shown, not claimed. "Real Mac" means the installed app on a real desktop with real apps.

**No box is ticked yet.** All packages were joined in the night to 30 December 2026. What stands under a line is all that is shown so far. "Pretend Mac" means the simulated apps of `evals` with a scripted planner. That proves the harness, the policy and the tasks, and says nothing about how well the model does or what real apps do.

## 1. It does the job
- [ ] Exam on the simulated Mac: at least 90% of short, 80% of medium and 50% of long tasks, measured on tasks the engineer never saw.
  - Shown: the scripted planner solves the 49 usual tasks (9 of them about writing), the 52 new ones and all held-out ones in every wording. In the set `fresh`, 10 of 11 checks pass: 2 of 140 planners that lie about the end are still believed, one more than before the tuning. With the real model, after the joining and after tuning, the last two full passes finished 138 and 137 of 147 usual tasks and 141 and 149 of 156 new ones (three wordings each). The agent was tuned on these very tasks, so that proves little. Open: the tasks that it was never tuned on, with the real model. That is the measurement that counts here.
- [ ] Real Mac: 25 everyday requests across Mail, Messages, Calendar, Notes, Finder, Safari, System Settings, Music and two other apps. At least 20 work the first time, and the result is right.
  - Open. Not one was tried.
- [ ] False claims of success: at most 1 in 100. Wrong presses: at most 1 in 50 tasks.
  - **Not reached** on the tuned tasks: 6 and 3 false claims and 8 and 7 wrong presses in the last two full passes, of 303 tasks each. Since then two ways to a false claim are closed, both about mails that never went out: a text in a page that draws itself, and an ending called "partial". Nobody has measured what that changes.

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

- [ ] **Works without a microphone**, for whoever would rather type.
  - Shown on a pretend Mac: no way in opens the microphone, also not a question, a wait, a lesson, a routine or the tour. Choosing it in the middle of a sentence or a task closes it, and nothing comes of half a sentence. Shown in a browser: the field, Return, several lines, the tour and the settings, light, dark, with larger text and in Hebrew. Input methods only with pretended keys. Open: all of it in the app on a real Mac, a real input method, above all that the first letters land in the field, that the keyboard goes back afterwards, that the field notices when they look elsewhere, that the orange dot of macOS stays away, how much memory comes free, and VoiceOver.

## 5. It is beautiful
- [ ] The tour is one 3D world with live Tip in it. No flat leftovers beside 3D ones.
  - The tour is one 3D scene with live Tip in it, seen in a browser. Open: seen in the app, and the music.
- [ ] 120 frames per second on this Mac, watched on a real display. No work at rest.
  - Open.
- [ ] Sounds heard and judged. Reduce Motion, larger text, keyboard and VoiceOver tried by hand.
  - Shown with a pretended loudspeaker: one sound at a time, no clicks, silence in calls and while somebody speaks, and that Tip does not take his own sounds for a person, with the real files in pretended rooms. The music of the tour is in the app and is joined as its composer joined it: every stop left after each of its twelve bars, sample by sample against the composer's own way, and the largest difference is 89 dB below full. Only the leap differs, because it does not wait for a bar line. The pitched sounds are now in the key of the music. Open: a real loudspeaker, a real room, and somebody who listens to the moved sounds and to both together. Its composer still hears a little stiffness in the clarinet on the way from the third stop to the fourth. Open: the rest of this line.
- [ ] Real app icons, and no placeholder content anywhere.
  - The app sends real icons, and nobody has seen them on the page yet.

## 6. It can be trusted to run
- [ ] An hour of mixed use without a crash, a leak or a leftover process. Quit frees the memory.
  - Open.
- [ ] Tip holds memory only while somebody needs him, and is ready when called.
  - Shown with a pretended engine and clock: ten minutes without a need, everything that holds it, short memory, words that arrive during loading, a stop, another model or quitting in the middle of it, a second start that fails, and a routine and a wait after a long rest. Never two engines. With pretended engine processes: none is left behind.
  - Open, on a real Mac: that Activity Monitor shows the memory free after ten minutes, also for the recogniser. How long the first answer takes after a rest, with the words spoken and with short typed words. That the recogniser is back within a tenth of a second, and hears the first sentence as well as the others. That macOS tells of short memory in time, and that a Mac with 24 GB does not load and let go all the time. That macOS says when it opened the app after a login. That the sentence about where he is appears once when the window closes, and reads well on a Mac without a notch. Command Q was only looked up in the code: it quits.
- [ ] Sleep and wake, a second display, full-screen apps, no notch, a changed keyboard layout, no internet, a full disk, permissions taken away.
  - Shown in tests: a full disk, a lost connection and a damaged file, each without a question. A model that was deleted from the disk is offered again. Behind the lock screen, as after sleep, a task waits and goes on once the person is back, and the display stays on while Tip works. A permission that was taken away shows in the main window with one button. Where the hollow hangs with a second display and without a notch is tested with numbers only. Open: all of it on a real Mac.
- [ ] Install, update and uninstall leave nothing behind.
  - Shown: the release bundle builds, its signature is valid, and macOS will take it for the app that is installed now, because both have the same identity. Settings and history that the installed version wrote are read in full, and its models are the same files. Removing also deletes what macOS writes while the app quits. Open: installing, updating and removing it on a real Mac.

## Needs the owner
- Granting the macOS permissions, and about 15 minutes at the first real run.
- An Apple Developer account, before anyone else can install it without warnings.
- A trademark check and a domain for the name.
- Speed on M1 to M4 and on 16 GB Macs can only be measured on such Macs.
