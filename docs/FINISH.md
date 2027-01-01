# When Tippamitt is finished

Every line has to be shown, not claimed. "Real Mac" means the installed app on a real desktop with real apps.

**Only the exam on the simulated Mac is ticked.** All packages were joined in the night to 30 December 2026. What stands under a line is all that is shown so far. "Pretend Mac" means the simulated apps of `evals` with a scripted planner. That proves the harness, the policy and the tasks, and says nothing about how well the model does or what real apps do.

## 1. It does the job
- [x] Exam on the simulated Mac: at least 90% of short, 80% of medium and 50% of long tasks, measured on tasks the engineer never saw.
  - Reached on 30 December with the real model on the sealed set `fresh`, everything joined: short 17 of 18, medium 23 of 24, long 7 of 9. The traps in the same set went worse, 5 of 9. The scripted planner solves all sets in every wording.
- [ ] Real Mac: 25 everyday requests across Mail, Messages, Calendar, Notes, Finder, Safari, System Settings, Music and two other apps. At least 20 work the first time, and the result is right.
  - Open. Two were reported by the owner, and both worked, see the end of this file.
- [ ] False claims of success: at most 1 in 100. Wrong presses: at most 1 in 50 tasks.
  - **Not reached.** Everything joined, 30 December: the sealed set `fresh` gave 52 of 60, with 3 false claims in 46 and 24 wrong presses. In the morning it was 51 of 60, with 4 in 47 and 28. That is no real difference. On the practice sets the same build had 0 false claims in 82 and 5 wrong presses in 101 tasks, so practice scores say little here.

## 2. It feels fast
- [ ] The companion is on screen within 100 ms of the shortcut.
  - Open.
- [ ] Simple commands act within 0.3 s of the last word, and the first visible action of any task comes within 1.5 s.
  - Shown: opening apps, windows, volume and dictation need no model, also before Tip has settled in. Open: the times on a real Mac.
- [ ] A typical short task takes under 5 s.
  - Open. Seen in the engine's log on the owner's Mac, 31 December, 08:49 to 08:56: with a longer conversation most steps waited 5 to 11 s, because the engine had lost its place in it. Mended the same day. With the engine alone and a pretended conversation, five steps wait 2.8 s together instead of 24.0 (ARCHITECTURE.md). **In the app it was not mended:** the same evening, with other programs at work on the Mac, a look at a picture still cost the next step 4 to 6 s. The engine also gives its memory of the conversation away when the whole Mac is nearly full, and the test had run on an empty one. Mended with the disk cache, and seen in the app at 18:03, see the end of this file.
- [ ] Stop takes effect within 50 ms.
  - Shown on a pretend Mac: a routine, a routine with a surprise, a lesson, a wait, a drag and "forget everything" were each stopped after every single event. Nothing landed later, nothing stayed drawn and nothing was waited for. Open: the 50 ms, and all of it on a real Mac.

## 3. It controls the whole Mac
- [ ] Controls the whole Mac and follows AUTONOMY.md.
  - Shown on a pretend Mac, in both directions: no needless card in the tasks, and nothing final that nobody asked for, also not from a page, from a wait during a lesson or with the fn key. Open: a real Mac.
- [ ] Clicks, types, scrolls, uses menus and shortcuts, **drags and drops**, selects text, right-clicks and hovers.
  - Shown on a pretend Mac. Open: whether Finder accepts posted drags at all, which decides about dragging files, and hovering, sliders and selecting in real apps.
- [ ] **Notices when the screen changes by itself**, and can wait for something.
  - Shown on a pretend Mac. Open: real windows, downloads in Safari and Chrome, and an hour of waiting.
- [ ] Takes corrections in mid-task.
  - Shown on a pretend Mac, also in a routine and together with something to remember.
- [ ] **Is not disturbed by a film, a television or other people**, and still hears the person.
  - Seen by the owner: with a video on, about ten requests were cancelled in 13 seconds, and the task never ended. A pretended film does the same to the version before: it broke in 1,236 times in 7.9 minutes. No recording of the owner's microphone exists, so that it was the film is likely and not proven. The journal tells the next time: it says "the person began to speak" where somebody broke in. A second reader found another way in which he stopped for nobody: whenever macOS moved to another microphone, as with headphones, Tip took that for a press, stopped, and listened for up to half a minute.
  - Shown with the real detector and recognisers in a pretended room (the table is in ARCHITECTURE.md): news, two people talking, six voices and singing broke in 0 times, and the number of requests is that of a quiet room. Shown on a pretend Mac: while the Mac itself plays something, the microphone closes, opens again afterwards, and opens for whoever presses. A film begins no task and answers no question.
  - **Weak:** beside talk that is 6 dB softer than the person, all five "stop"s and eight of ten corrections were missed, because the recogniser does not write them down. It was no better before. Beside a film 12 dB softer, 11 of 20 "stop"s were missed. A bare "Stop it!" or "Wait!" from a television still stops or holds him, about one to three times in eight minutes of film, and after a "Wait!" he waits until somebody lets him go on.
  - Open, on a real Mac: all of it, with a real room and real people. Which apps keep the loudspeaker open in silence, and so keep the microphone closed. Whether Bluetooth headphones say what they are. If they do not, the microphone closes for a film that nobody but the person hears. A question that waits for its answer still takes a few words of anybody in the room for one, such as "Good evening", unless the Mac plays something. Somebody who asks for something beside a television without holding the shortcut gets its lines into the request.
- [ ] **Draws on the screen** to show how something is done: circles, arrows and notes over any app.
  - Shown: the marks as a picture made without the graphics chip, and lessons with a pretend person. Open: every drawing on a real display.
- [ ] **Remembers** what the person tells it to, with a list they can see and edit, and custom instructions.
  - Shown: notes, instructions, the page, undo, a restart, a full disk, and a page that wants to be remembered and is not. Open: whether the model follows the notes.

## 4. It talks, remembers and learns
- [ ] Says hello, and speaks to the person and not about them.
  - Seen by the owner: "Hello" took 2.4 seconds, and the answer was "Greeted the user as Tip, the flying squirrel helper." Shown on a pretend Mac: greetings in ten languages are answered without the model, in four ways by turns. A model that only reports what it said is asked once for the words, and "the user" becomes "you" in every ending. Open: whether the real model then gives the words, a native speaker for the other languages, and answers in more than English and Hebrew.
- [ ] Knows who he is, and can be talked to.
  - Seen by the owner: asked who he is, Tip said that he is Claude. Since then the usual questions about him are answered without the model, in ten languages, the model is told who he is, sentences in which he still introduces himself as somebody else are set right in five languages, and thanks, a sum or the capital of Peru needs no proof. Shown on a pretend Mac with a scripted planner, also with one that insists on being Claude. An answer without a step was believed in none of the tasks in which something was to be done. A second reader found holes in all three parts and closed them: questions about people they know passed as general knowledge, "To answer your question: I’m Claude" passed the guard, and "Your note now says 391" passed as talk.
  - Open: all of it with the real model (`evals --tasks careful`), whether the longer prompt costs anything, and whether his facts are right, which nobody checks. The lists of words are finite, so other wordings will get past them. A plain question in a form that is not known, such as "who was Napoleon", still goes through the check for proof and can end with "I could not confirm". Before the first download is finished, "About Tippamitt" does not name the model yet. An answer to a plain question also says "checked" on the page Activity, which is not true of a fact. No native speaker has read the questions in the nine other languages or the Hebrew answers. Asked in Spanish, French, German, Italian, Portuguese, Japanese, Chinese or Arabic, he answers in the language of the app.
- [ ] Works offline, with no account, no meter and no region limits.
  - By the code, nothing but fetching what Tip runs on uses the network. That was not measured. Open: an hour without Wi-Fi.
- [ ] Spoken replies and a **wake word**, both optional.
  - Spoken replies: built, and nobody has listened to them in the app. Wake word: **not passed**. It heard 58% of the requests in synthetic voices, and 90% are needed, so it is hidden.
- [ ] **Learns a task once and repeats it** as a named routine.
  - Shown on a pretend Mac: also with another value, in a changed window, by the clock, and with a wait in the middle. Open: real apps, and a clock across a real night.
- [ ] Understands **more languages** than English.
  - Shown: quick commands and what was asked for in ten languages, and Hebrew and English by turns. Open: Hebrew speech was never recognised yet, and no native speaker has read the Hebrew pages, so they are not offered.

- [ ] **Can always be typed to**, and stops listening when somebody does, until they press the microphone button.
  - Shown on a pretend Mac, with a microphone that counts how often it is opened: the first letter closes it and half a sentence leads to nothing, also in the middle of a task, a question or a result. Without the letters it opens again. After something was sent it stays closed for the next request, a question, a wait, a lesson, a routine, the shortcut, holding it, and a restart. The button in every state, also where macOS has not been asked or has said no. The recogniser stays until the app rests. An older settings file is understood.
  - Shown in a browser with a pretended Tip: the field and the button in every state, with larger text and in Hebrew, the tour and the settings. Input methods and VoiceOver only with pretended keys and by the names of the parts.
  - Open: all of it in the app on a real Mac. Above all that the first letter lands in the field while he listens, that the microphone closes fast enough and the orange dot of macOS goes, that the button works at once, that the keyboard goes back afterwards, that the field notices when they look elsewhere, what macOS shows after the button was pressed for the first time, a real input method, and VoiceOver by ear.

## 5. It is beautiful
- [ ] The tour is one 3D world with live Tip in it. No flat leftovers beside 3D ones.
  - The tour is one 3D scene with live Tip in it, seen in a browser. Shown in tests: the climb takes the same holds in the same places at 30, 60, 75, 120 and 240 pictures a second and with uneven ones, and his head and mitts stay in the window after two quick clicks. Open: seen in the app, and the music.
- [ ] The app is the same world as the tour.
  - Shown in a browser with a pretended Tip: every page at its place on the tree, in the evening and in the morning, at 860 x 600 with large text, in Hebrew, and the step from the tour into the app. The words keep at least 4.8:1 over every place of the forest, calculated from the still pictures. At rest no picture is asked for in 5 s. Open: seen in the app, the energy that it takes while he climbs, and whether the owner likes it.
- [ ] Tip flies home at the end of the tour, from the window into the notch.
  - Shown in a browser, on a pretended desktop of 1512 x 982 with the three real pages in it: picture by picture every 42 ms, in light and in dark, in full screen, half off the display on either side, small and far down on a display of 2560 x 1440 without a notch, with Escape in the middle, without a layer and with Reduce Motion. Put side by side in 14 runs, the last picture in the window and the first one on the display lay less than a fifth of a point apart. Looked at pixel by pixel in every second step in four places, he never touched the edge of his own picture. Shown in tests: the same flight at 30, 60, 75, 120 and 240 pictures a second and with uneven ones, no jump in place, size, turn or speed, always rising, his feet on the rim until his legs are long, head and chest over the edge of the window while he is large, all of him on the display while he is at his nearest, with the usual window on displays 1,440 to 2,560 points wide, nothing before his face in the bend, a reach that comes from below and never across his head, both mitts at the notch on the beat, his face towards us when he looks back, lost in the dark before the real notch begins, only one of him in the app, and the layer gone after every way out that the pages know: at the end, with Escape, when it is too late, after an error, without the graphics card, after a sleep in the middle, and when the tour goes. Read in the code only, because no test has a real window: that the shell takes it away when its process ends, when the panel comes in, when the window closes and when the app quits.
  - Open, all of it on a real Mac: whether the layer comes in time and without a flicker in WebKit, whether it lies exactly where the window is and on the right display, whether it is really over everything, also in full screen and with two displays of different sharpness, whether clicks go through it, whether macOS still counts the window of the tour as visible below it, whether it is gone at once when the app quits, 120 pictures a second, how much memory the layer takes at the last two stops, whether his mitts and the landing in the music are heard and seen together, and whether the black of the hollow meets the real notch.
- [ ] 120 frames per second on this Mac, watched on a real display. No work at rest.
  - Open.
- [ ] Sounds heard and judged. Reduce Motion, larger text, keyboard and VoiceOver tried by hand.
  - Shown with a pretended loudspeaker: one sound at a time, no clicks, silence in calls and while somebody speaks, and that Tip does not take his own sounds for a person, with the real files in pretended rooms. The music of the tour is in the app and is joined as its composer joined it: every stop left after each of its twelve bars, sample by sample against the composer's own way, and the largest difference is 89 dB below full. Only the first 0.29 s of the leap differ, because it does not wait for a bar line. The pitched sounds are now in the key of the music. Open: a real loudspeaker, a real room, and somebody who listens to the moved sounds and to both together. Its composer still hears a little stiffness in the clarinet on the way from the third stop to the fourth. Open: the rest of this line.
- [ ] The hollow hides as little of the screen as it can.
  - Shown in a browser over a pretended Safari, 1512 x 982: 301 x 62 points while Tip works, before 420 x 210. Every state with and without a notch, with larger text, in Hebrew and with long words, and the strip growing and shrinking with a pretended pointer and keyboard. Stop stays where it is meanwhile, and a click after a second of rest on it stops him. Open, on a real Mac: whether the strip is in the way of menus and status items, whether it grows at the right moment, whether clicks right beside it and Tip's own clicks under it arrive, and VoiceOver by ear.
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
  - Shown: the release bundle builds, its signature is valid, and macOS will take it for the app that is installed now, because both have the same identity. With an Apple Developer ID that changes, and the permissions have to be given once more. Settings and history that the installed version wrote are read in full, and its models are the same files. Removing also deletes what macOS writes while the app quits. Open: installing, updating and removing it on a real Mac.

## Needs the owner
- Granting the macOS permissions, and about 15 minutes at the first real run.
- An Apple Developer account, before anyone else can install it without warnings.
- A trademark check and a domain for the name.
- Speed on M1 to M4 and on 16 GB Macs can only be measured on such Macs.

## Seen on a real Mac

- 30 December, by the owner, with the build of the evening before: a story written into a blank Google Doc in Safari, and something played by its name. The owner reported both as working. Nothing is known about how long they took.

- 30 December, seen in the engine's log on the owner's Mac: ten minutes after the last request, to the second, the model was let go and its memory was free (22:40:02 and 22:50:03).
- 30 December, 22:39, the same log: about ten requests cancelled in 13 seconds while something from YouTube was open. Tip took what he heard for the person. Mended on 31 December, and not yet seen on a real Mac.

- 31 December, 17:00, developer build with all fixes so far, real model: "Open Calculator and work out 128 times 46. Then divide the result by 23, add 17, and tell me what comes out." Right (273), checked, 17 steps, 37 s. Ten of them were lost because macOS had started Calculator behind the other windows. "Open Calculator" alone took 1.1 s, 1.2 s, and 0.4 s where it was open already.
- The same evening: four facts to find in System Settings without changing anything. After 57 s and 10 steps he said that he could not confirm two of them. Honest, and not good enough.
- The same evening: the new main window, the live tree in it, and real app icons.
- 31 December, 18:03 to 18:50, the same four facts in System Settings again. With the conversation kept on the disk and 4.6 GB of memory held by something else, no step read everything again, and the longest wait for a first word was 0.7 s (before: 4 to 6 s after every look). The answer needed four versions: twice "I could not confirm", once **made up** ("Apple M1, Sonoma 14.2"), and then right in 19.1 s, not checked: "Chip: Apple M5, macOS version: macOS Golden Gate Version 27.3, Free storage: 560.3 GB, Display: Built-in Display".
- 31 December: the flight home, played on the owner's Mac in real windows with a pretended Tip behind them. In the usual window and at 860 x 600 he crosses the display for the full four seconds, also for somebody who clicks at once. Before, a quick click left him without a layer in every try. The owner has seen the flight in full screen.

- 31 December, 20:50 to 21:00, developer build, real model, requests typed in, filmed for the promo: "Switch my Mac to light mode" (right and checked in 6.1 s and 7.4 s; once, when the page was open already, right but "I could not confirm"), "Write a four-line poem about a flying squirrel who lives in a Mac's notch" into an empty TextEdit window (5.4 s and 6.0 s, checked; with a file that held only an empty line he opened a second window instead), "Work out 128 times 46 in Calculator" (5,888, checked, 11.4 s), "Move the white pawn from e2 to e4" in Chess (7.1 s, checked). Moving a window to the other display through the Window menu worked only after several tries, and he moved a second window as well.
- 31 December, 21:32: the build for others, signed with "Tippamitt Dev", started from a folder and quit cleanly on the owner's Mac. `spctl` rejects it, as expected without Apple's check. Nobody has opened it on another Mac.

- 1 January 2027, 20:09 to 21:08, developer build, real model, requests typed in, filmed: **how hard a job he can do.**
  - **A booking form** of 13 fields, filled in from a chatty letter in another app: everything right, not sent, checked, 46 steps in 42.6 s. He first wrote a template with gaps such as "[Number of Children]" into the last box, went back over every field by himself, and replaced it. The first try, with Chrome in a window without tabs, ended in a question.
  - **Receipts into a list with a total:** right once in three tries with four PDFs (24 steps, 40.7 s). With five he was right in none of seven tries. Three with pictures ended in a question. Of four with PDFs, two ended in a question, one of them with four of the five right, one went round in circles, and **one was told as "checked" with a wrong amount and a wrong total** (12.50 for 18.90). In one of the failed tries he wrote shops and amounts into the document that no receipt had. He holds on to one document at a time: what he read is gone once the next one is open.
  - **Chess:** a whole game and an opening of three or four moves failed in all six tries. He got as far as three moves once. A piece that is picked up changes nothing that he can read, so he counts the click as failed and puts the piece down again.
  - In the middle of the first job macOS asked whether Tippamitt may go on seeing the screen. Until somebody answered he could not look at pictures, and went on with guesses instead of saying so.

## Measured with the real model

- 30 December, 21:40, branch `join` (typing at any time, clicks in place, no guessing about hands, Tip knowing himself), one pass each: usual 47 of 49 with no false claim in 40, new features 48 of 52 with one in 43, careful 45 of 48 with three in 46. Of those three, one was a check that was too strict and is mended, one was the writer who did not know who Tip is and is mended, and one was an entry made twice, which is open.
- The writer, asked for a text about himself: names nobody else in 15 of 15, says Tip in 8 of 10 in English and in none of 5 in Hebrew. He does not turn up in letters, a biography or a story of the person in 12 of 12.
- 31 December, 06:50, one pass each with everything joined: usual 47 of 49, new features 50 of 52, careful 16 of 16, with 2 false claims in 98.

- 31 December, 18:40, everything of the day joined, one pass each: usual 47 of 49, careful 15 of 16, new features 49 of 52, with 2 false claims in 117 tasks. In the morning it was 47, 16 and 50, also with 2. That is no real difference. Repeated three times with the version before the last change as well, the tasks that differed came out alike: a lesson that ends in "do the rest for me" works in 1 of 3, and "from 19:00 to 22:15" is missed in its first wording every time. "After the export, put it into Pictures" works in 3 of 4. The sealed set was not opened.

## Looked for on 31 December

Ten readers went through the whole project, and ten others tried to refute what they had found. 123 faults were left. What was mended, and what was not, is in the commits of that day. Known and not mended:

- With Sticky Keys on, Control twice may not work. Nobody has tried it.
- On the slowest Macs that are supported, a very long first request can run into its limit of three minutes.
- "Create 3 folders called A, B and C" still allows three of the first.
- An image for others was made without Apple's part. Signing it with a Developer ID and having it checked by Apple has never been done.
