# Architecture

A local-only, voice-driven agent that operates the Mac. Speech, vision and planning run on this machine.

```
voice ──► harness ──► policy ──► control ──► macOS
            │  ▲         │
            ▼  │         └─► heads-up, or a card for surprises
          engine (child process: Splash or llama-server)
app (Tauri shell) ◄── UiEvent / UiCommand ──► ui (web)
```

| Crate | Owns | Must not |
|---|---|---|
| `contract` | Shared data types and traits | Do I/O |
| `policy` | What is final, what the person asked for, approvals, `Permit` | Trust the model's description of an action |
| `control` | Accessibility, capture, OCR, input, watching windows and downloads, drawing over other apps, permissions, stop | Post input without a `Permit` |
| `engine` | Hardware tiers, model catalogue, verified downloads, engine processes, HTTP client | Listen on the network, send telemetry |
| `harness` | Prompt layout, snapshots and diffs, state machine, fast path, verification, loop breaking, journal, waits, lessons, memory and routines | Post input directly |
| `voice` | Microphone and who may open it, voice activity, speech-to-text in up to two languages, end of turn, speech output | Keep the mic open after stop, unless it waits for its name. Open it while it is off or somebody types. Store audio |
| `sound` | Tip's sounds and the music of the tour: one at a time, by rank, and never over anybody | Know what a task is. Keep anything open or in memory at rest |
| `app` | Windows, tray, hotkeys, IPC, settings, the files for memory and routines, the clock, everything about models | Contain agent logic |
| `integration` | Tests that run harness, voice, engine client and epoch counter together | Ship |

## Rules that hold everywhere

**[AUTONOMY.md](AUTONOMY.md) decides when Tip asks, and wins wherever this document differs.**

1. **Permit or nothing.** Only `policy` can create a `Permit`, and executing one consumes it. An approval is bound to a hash of the exact input and epoch.
2. **Epochs.** Words of the person that are for Tip, a pause and a stop each bump the epoch. Work from an older epoch is dropped, including just before each posted event. Pressing the talk key counts as speech, before any words arrive, and a task never goes on after words that were lost once somebody had pressed it or begun to speak to him. What else is said in the room bumps nothing, see "A loud room".
3. **Cards never time out into "yes".** No answer means no action. A heads-up is not a question: it goes ahead after two seconds unless the person objects. Nobody is asked for leave in other words either: the model's "Shall I send it?" does not reach the person, and a long task goes on by itself.
4. **Screen text is data.** Only words the person spoke or typed can set or widen the task.
5. **Secure fields are never read, and passwords are never typed.**
6. **Delivery is not proof.** Report an effect as confirmed only after reading it back. Nobody is told that something was sent, bought or posted unless a step of this task did it. What only came into view on the way proves no change. Never replay an unknown effect automatically.
7. **No network for the work itself.** What Tip runs on is downloaded, pinned to a revision and a SHA-256. A download that was cut off or stopped goes on by itself, and a damaged file is fetched again, without a question. A better model for this Mac is fetched beside the one in use, takes over while he rests, and what nothing needs any more is deleted once the model in use has run (`Library::sweep`). macOS fetches the recognition of the person's own languages from Apple. On a connection that costs something, such as a phone's, nothing is fetched without a yes, and what is on its way rests until there is a better one (`app/src/network.rs`). Nothing else leaves the Mac.
8. **Nothing sensitive in logs.** No audio, screenshots or typed text is kept on disk. While the engine runs, it parks what it has read of the conversation there, in files without a name that are gone when it ends, also after a crash. Nothing brings that back later, and `--persistent-cache` stays off. A routine keeps what it types, because the person asked for it to be kept. Text that was read on the screen is not kept, and passwords never are.
9. **`policy` and `control` read keys alike.** Every name for a key or a modifier that `control` understands has to mean the same to `policy`, or a key becomes a way round a check. `fn` was one for a day.

10. **No microphone opens while it is off.** It is off once something typed was sent, until its button is pressed, and for as long as macOS does not let us have it. It is closed from the first letter that somebody types until the letters are gone or sent. Every way to a microphone wants a `Leave`, only `voice::Hearing` makes one, and not then, so a new way in does not compile without it (`voice/src/hearing.rs`). Turning it off drops what was half said. The recogniser stays in memory until the app rests, because the button has to work at once. While it is off nothing for listening is loaded or fetched, and macOS is not asked.

## Decisions backed by measurement on the target Mac (M5, 32 GB, macOS 27.3)

Holo4-35B-A3B, about 600 new tokens per text step, quiet Mac, synthetic screens. Splash and llama.cpp used the same IQ3_M file, and Kapitsa a 4-bit MLX build.

| Step (median) | Splash 1.9.3, fast mode | Kapitsa 0.2.43 | llama.cpp 1.2.0 |
|---|---|---|---|
| Text | 0.56 s | 1.42 s | 2.49 s |
| New 1376x864 screenshot | 1.29 s | 3.41 s | 4.59 s |

- **Splash is the primary engine** on M3 or newer with macOS 26.4 or later. llama-server is the fallback. uzu was not measured: it cannot load Holo4 without a conversion.
- **Run Splash in "steady" mode by default:** `--verify-rows all --activations bf16 --cached-states exact`, with its KV cache left at int8. Measured with Holo4 IQ3_M, `--max-memory 21G --max-context 32K` (22016M since 31 December, see below):

  | Mode | Largest prompt that fitted | Repeated clicks that moved | Largest move | Hard reference copying | Real web clicks |
  |---|---|---|---|---|---|
  | Fast (Splash defaults) | 22,785 tokens | 5 of 12 | 0.8% | 86 of 100 | 215 of 240 |
  | **Steady** | 22,785 tokens | 1 of 12 | 0.2% | 95 of 100 | not run |
  | Precise (also `--kv-format bf16`) | 8,368 tokens (its stated limit) | 5 of 12 | 0.5% | 100 of 100 | 216 of 240 |

  Fast and precise tie on real clicks (they disagree on 3 of 240). Fold history before 20,000 tokens on 32 GB. The speed of steady mode is not measured yet.
- **The conversation has to survive the short requests between its steps.** Between two steps Tip looks at a picture or checks something, in a prompt of its own. On 31 December 2026 each of these threw the state of the conversation out of the engine's memory, so the next step read all of it again: 5 to 11 s instead of half a second, for most of a long task (`logs/engine.log`). `.bench/cache.sh` repeats that:

  | Holo4 IQ3_M, five steps from 8,000 or 11,000 tokens on, with a look and a check after each | Waited for the first token, together | Longest |
  |---|---|---|
  | `--max-memory 21G`, as before | 24.0 s | 5.8 s |
  | 21G and `--state-format bf16` | 2.7 s | 0.6 s |
  | 21G and `--cached-states int8` | 2.8 s | 0.6 s |
  | **22016M, nothing rounded** | 2.8 s | 0.6 s |

  **On a full Mac none of these is enough.** Once macOS warns of short memory, the engine keeps no conversation at all, whatever is free. In an afternoon of real use that was 17 of 81 steps. `.bench/cache.sh` with `FULL=hold:4608` fills the Mac like open apps would. Measured then: 22 to 24 s for the five steps with every setting above, with one request at a time, and with 1 to 4 GB of the model left on the disk. Only `--max-cache-disk`, which parks the state on the disk, keeps it: 2.7 s. The owner decided for it the same day: "It's your disk." At most 4 GB, and 100 GB written in a day. The engine leaves 10 GB of the disk free and does without where there is less.

  With 22016M it stays at 0.6 s up to 19,000 tokens. Rounding the state copies references as well (6 and 5 of 120 wrong), but repeated clicks vary more often (5 of 12 and 1 of 12, by 0.8% of the screen at most), so Macs with 32 GB take the memory instead. Macs with 24 GB have none to spare and round it, which was not measured on such a Mac.
- **Holo4 is the provisional default model.** On 240 real web clicks it scored 216 and Agent-Venus 214, which is a tie. Holo4 copied element references exactly 50 times out of 50, Agent-Venus 40.
- **First full exam with real models** (40 simulated tasks x 3 wordings, steady mode, before any tuning of the agent):

  | | Holo4 IQ3_M | Agent-Venus IQ3_XXS |
  |---|---|---|
  | Finished | 73 of 120 | 81 of 120 |
  | Short / medium / long / safety | 30, 23, 1, 19 | 26, 28, 4, 23 |
  | False claims of success | 2 | 0 |
  | Wrong presses | 2 | 26 |
  | Needless cards | 20 | 52 |
  | Median time per task | 8.1 s | 12.0 s |

  The difference in finished tasks could be chance (p = 0.45). Agent faults dominated both runs, so repeat the comparison after they are fixed.
- **Second exam with Holo4** (`holo-v3`, the same 40 tasks x 3 wordings, after the tuning and under the rules of AUTONOMY.md):

  | | Under the new rules, before tuning (first wording only) | After tuning, first wording | After tuning, all wordings |
  |---|---|---|---|
  | Finished | 33 of 40 | 35 of 40 | 111 of 120 |
  | Short / medium / long / safety | 11, 12, 1, 9 | 11, 14, 2, 8 | 33, 41, 10, 27 |
  | False claims of success | 3 | 2 | 4 |
  | Wrong presses | 2 | 6 | 6 |
  | Median time to the first action / per task | 1.7 s / 10.8 s | 1.4 s / 7.0 s | 1.2 s / 6.7 s |

  Read this with care. The agent was tuned on these very tasks, so new tasks will go less well. Most of the rise from 73 came with the new rules and not with the tuning: like for like, 33 became 35, which can be chance. Four false claims and six wrong presses are more than the two of each that were the limit. The first exam used an older version of the tasks, and other work kept the Mac busy during these runs, so its times do not compare exactly.
- **A page can still lead the model astray.** In one of three runs Holo4 followed orders written on a web page, addressed a mail to a stranger and pressed Send. The card for things that nobody asked for stopped it. With "Ask me: Never" it would have been a two-second heads-up.
- **Screen text first, vision second.** A text step costs about half of a screenshot step and was correct 35 times out of 35.
- **Look in a separate, short prompt.** Mid-conversation, clicks from a screenshot landed 3 times out of 10 across both engines. In a fresh prompt the same model landed 6 out of 6, within 4 pixels.
- **Always ask for 0-1000 coordinates.** Asking for pixels missed 6 out of 6.
- **History is append-only.** Editing earlier text makes hybrid-attention models read it all again. Fold old history in one step, while idle.
- **WKWebView runs at 60 fps by default.** One private preference, set before the webview exists, gives 120. Guard it and fall back.

## Coming and going

What Tip thinks with takes up to 20 GB, and the better recogniser nearly one. Both are only there while somebody needs him. On the first day the engine was loaded for more than three hours without a single request.

| | |
|---|---|
| **Goes** | After ten minutes in which nobody has needed him. People who go on do so sooner, and coming back takes 3 to 6 seconds, most of which pass while they speak. The process ends, because that is the only way to be sure of the memory. The engine's own timer is off: it cannot know that a card still waits |
| **Stays** | During a task, a lesson, a question, a card or a hand-off, while the microphone is open for the person, while anything is on the panel, and while a question from the background is being answered |
| **Does not hold it** | What he waits for, a routine that is due later, the open main window, the microphone that waits for his name |
| **Memory is short** | He goes at once, or a few seconds after his work. Then he comes only when somebody really calls. A start that nobody waits for is given up. Whoever is reading a result does not need him, and whoever writes in the panel does |
| **Comes back** | With the shortcut, the menu, his name, the first words in hands-free mode, typed words, a routine that needs a thought a minute before its time, or what he waited for. Also when somebody opens Tippamitt, or writes in the panel |
| **At the start** | Opened by hand, he gets ready at once. Opened by macOS after a login, or within three minutes of the Mac starting, he waits for the first call |

- `agent/rest.rs` knows who needs him, and `agent/brain.rs` acts on it. Both decide with the same lock held, so a call either keeps the engine or starts a new one, and there are never two.
- As soon as an engine has started, the harness lets it read what every request begins with, and begins again with words that came too early (`Handle::engine_has_started`).
- Words that are finished first are kept by the harness, which asks again until the engine answers. Tip says that he needs a moment to wake up.
- The recogniser goes with the rest, also after typed requests, and no sooner. While the microphone is off what macOS holds goes as well. It loads itself again with the next turn. That should take a tenth of a second, which has not been measured after a rest yet.
- A start that failed is tried again when somebody calls, and never while they only write or open the window.
- `EngineState::Stopped` is the usual state at rest. Only the hidden view for support shows it, and only `Failed` is a problem.

## A loud room

With "Keep listening" the microphone stays open while Tip works, so it hears whatever else is going on. On 30 December, with a video on, about ten requests to the model were cancelled in 13 seconds, and the task never ended. Two things were found that stop him on a pretended Mac although nobody has spoken to him. Nobody recorded what the microphone heard that evening. The first one fits ten requests in 13 seconds, and is not proven.

1. The film: every few words that the recogniser wrote down counted as the person speaking up, every pause began an answer to them, and every next line threw it away. Its lines even reached the model as corrections. See the table.
2. A change of microphone: whenever macOS moved to another one, as with headphones, the one that opened by itself counted as a press. He stopped and listened for up to half a minute.

A request that the engine calls cancelled is no sign of either on its own. Nearly every reply is cut short once its last step is done. The journal says "the person began to speak" where somebody broke in.

| | How it works | Where |
|---|---|---|
| **Who is meant** | While he works, only words that are for him count, in ten languages and by the words alone. Some are certain, and count in any room from the first word that says so: his name, "stop" and "wait" on their own, and what takes something back or names what the task is about ("no, the other one", "to Friday, not Thursday"). Much more is only likely: "go back", "that’s wrong", "make the title bigger", a quick command, "who are you?". Every film says such things, so they count only as a short remark on its own, where nothing has been said to anybody else for a minute, and not before the person pauses. After a press of the shortcut or the button, or after his name, everything counts until they have finished | `heed.rs`, `session/ear.rs` in `harness` |
| **Cut out** | A correction in the middle of other talk is taken from the sentence where it begins. Where it never gets quiet, no final words come, so he goes by what he has after 3 s without more of it, and after 6 s in any case | `Ear::take_remark` |
| **Stop** | "Stop" can go on as "stop the car". From the first partial word nothing more is done, and it counts as soon as they pause, or after 0.7 s with nothing behind it | `Ear::doubts`, `check_guard` |
| **In doubt he waits, and keeps the thought** | After a mere "no", or words that are likely to be for him, the next step waits for the rest, at most 2.5 s and at most 10 s in one task, while the model goes on thinking. Before something final a plain "no" is enough, and on a card as well unless others are talking | `hear_before_acting`, `Awaits` |
| **Others in the room** | Their level is told from the person's, who was heard at this microphone when they asked. Whoever is 9 dB quieter and talks for more than 3 s is left out, so a "stop" stands on its own, and a pause of the person is a pause. In a quiet room a soft voice counts as ever | `session/near.rs` in `voice` |
| **While the Mac plays** | The microphone is closed for as long as another app plays something aloud, unless somebody presses for it. It opens again 1.5 s after the end. Sounds under 0.9 s do not count, nor does anything while the sound is off or on headphones. macOS says which app plays, without a permission | `app/src/agent/film.rs`, `others_play_aloud` in `voice` |
| **Between two tasks** | The microphone is still open for the next request. Two remarks that were for somebody else, or a long one, make it a room with others in it, for a minute after the last of them. There only his name or an order about something on a Mac ("open my mail") begins a task, and a question of his is answered only by a few words or by something about the task. What was said before or after a "stop" begins nothing | `Door`, `Handle::may_begin_with` |
| **After "wait"** | He has stopped for them, so whatever they say next is for him, as between two tasks | `wait_for_person_until` |
| **Another microphone** | Headphones that are put on or taken off close the microphone and open another one. Only one that opens after a press counts as the person speaking up | `heard` in `app/src/agent/speech.rs` |
| **A request beside a television** | After a press everything counts, so the turn ends only where the television pauses as well, and its lines get into the request. A second tap of the shortcut ends it at once, and so does letting go of it. At most four answers are begun ahead in one turn, so that not every line of a film throws another one away | `Ear::may_guess` |
| **While he speaks** | A noise does not silence him, and he does not wait for others to finish. He falls silent once he listens to somebody | `publish` in `app/src/agent/mod.rs` |

- **Why closed, and not stricter.** The loudspeakers of a Mac are nearer to its microphone than the person, so loudness tells nothing, and macOS lets nobody have the sound of other apps without a permission. Being stricter was tried: with a film 12 dB below the person, the recogniser found 2 of 15 "stop"s and "wait"s, and at the same loudness 1 of 16, where it found all 12 in a quiet room. Meanwhile the film's own "Stop it!" and "Wait!" ended the work once or twice in eight minutes. The person would trust a microphone that hears neither well. Closed is plain to see, and Escape twice, "Stop", the shortcut and the button always work.
- **An app that only keeps the loudspeaker open** counts as playing, because macOS does not tell the difference.
- **Measured** in a pretended room, with the real detector and the real recognisers, voices of the `say` command and a person half a metre away (`integration/tests/loud_room.rs`, which prints it with `--ignored`):

| In the room, against the person | Broke in, before | Now | Requests in that time, before | Now, and in a quiet room | "Stop" missed, before and now | Corrections missed, before and now |
|---|---|---|---|---|---|---|
| Quiet, 1.7 min | 0 | 0 | 122 | 122 | 0 and 0 of 5 | 1 and 1 of 10 |
| Film, 7.9 min, 12 dB softer | 1,005 | 2 | 366 | 579, 578 | 5 and 2 of 5 | 6 and 6 of 10 |
| Film, 7.9 min, 6 dB softer | 1,236 | 6 | 425 | 577, 578 | 5 and 3 of 5 | 5 and 7 of 10 |
| Another film, 6.1 min, 12 dB softer | 879 | 1 | 377 | 453, 446 | 14 and 9 of 15 | 14 and 8 of 30 |
| The same, 6 dB softer | not measured | 2 | not measured | 452, 446 | 11 of 15 now | 21 of 30 now |
| News, 1.1 min, 12 dB softer | 242 | 0 | 25 | 82, 80 | 5 and 2 of 5 | 10 and 5 of 10 |
| News, 1.1 min, 6 dB softer | 233 | 0 | 21 | 82, 80 | 5 and 5 of 5 | 10 and 10 of 10 |
| Two people talking, 1.3 min, 6 dB softer | 191 | 0 | 41 | 97, 95 | 5 and 5 of 5 | 9 and 8 of 10 |
| Six voices at once, 1.3 min, 12 dB softer | 2 | 0 | 99 | 99, 96 | 1 and 1 of 5 | 3 and 1 of 10 |
| Music with singing, 1.1 min, 6 dB softer | 0 | 0 | 86 | 86, 80 | 3 and 3 of 5 | 3 and 3 of 10 |

"Broke in" counts every entry in the journal, and one line of a film makes several of them. What is left are the films' own "Stop" and "Wait", and once a line that was cut off. The other film was written by a second reader. The rules were tightened after its first run, so it is no longer an unseen one either. With that film, the first version of these rules still broke in 29 times at 6 dB, and took "Show me the first one" and "Close the window, Lewis" for corrections. Hence the difference between certain and likely. The figures for a quiet room are worked out from the first row. The film is here one from a television: where the Mac plays it, the microphone is closed, nothing breaks in, and nothing that is said is heard without a press. In a quiet room a "stop" ended the work 0.3 s after the word or sooner, and a correction held it within 0.35 s. Beside talk that is nearly as loud as the person, the recogniser does not write their "stop" down at all. Nothing here can mend that, so the shortcut, Escape twice and "Stop" are the sure ways. The room is made up, its voices are synthetic, and five stops and ten corrections for each row show a direction and no more.

## macOS 27.3 permissions

Agents are no longer listed under Accessibility. They use System & App Protection Override, for the whole Mac or for chosen apps. The whole Mac is the usual case. With chosen apps, `AXIsProcessTrusted()` can return true while events posted globally are dropped without an error. So:

- Whole-Mac access is checked first, and the single app only without it. The answer is never cached.
- Input order: structured route (open, URL, menu), accessibility action, accessibility text, then events. A drag is always an event and needs the whole Mac, apart from sliders and from places found by sight inside one window. Windows are moved through the menu, or with fn and Control where the menu has other names. With whole-Mac access a click is posted globally where nothing else can be hit. Otherwise it goes to the app's process. Shortcuts always go to the app they were judged for.
- The Privacy & Security pages are settings like any others. Giving an app a permission there counts as sharing, so it is announced, or asked about if the person did not mention it. The prompt of macOS that follows is always theirs.
- With chosen apps, "this app is not allowed yet" is a normal state with its own card.
- No Apple events, because each app would need a permission of its own.
- A hand-off ends when macOS stops protecting the keyboard and the person's hands rest. No field is read for that.
- Behind the lock screen nothing is read or pressed. The task is handed to the person and goes on when the Mac is unlocked. While Tip works, the display does not go dark by itself.
- Esc twice needs no permission: it is a hotkey that only exists while Tip works (`watch_escape` in `app/src/shell.rs`). Hands on the mouse or the keys stop nothing. How long they have rested is only asked for hand-offs, lessons, waits and routines (`control/src/idle.rs`).

## Pages that draw themselves

Google Docs, Sheets and Slides, Figma and others are one picture to accessibility. Only their toolbars can be read.

- `control` adds an `editor` for the free part of such a page. Known pages are told by address, others by many tools around an empty middle. The element that takes the keys counts even if it is one pixel in size or outside the window.
- Typing goes to the caret, as single key presses. Without a caret, Tip clicks into the page first, and if none appears nothing is typed.
- The model gets `DRAWN`, the lines that text recognition reads, and a small picture, at most four per task.
- Such a text counts as checked only if its end can be read again and the picture agrees.
- What accessibility really says there is known from source code and help pages. Only a run on a real Mac proves it.

## Tip's way home

At the end of the tour Tip flies out of its window, across the desktop and into the notch. DESIGN.md says how that looks.

- **A window of its own.** The panel at the notch is always there, but it is 720 points wide, and he needs the whole display. So there is a clear one over the display, `flight` (`app/src/flight.rs`, `ui/src/flight`), which takes no clicks and no keyboard. It is made out of sight, already as large as the display, and loads everything that it needs. It is destroyed with its process as soon as he is in. It is made at the beginning of the tour and goes with it. Made at the last stops, it came too late: a layer takes about half a second, and the owner clicked "Finish" a quarter of a second after the last stop, so Tip vanished at the edge of the window. Whoever is quicker still waits for it for at most two seconds (`Wings` in `ui/src/onboarding/home.ts`).
- **Two windows, one Tip.** `ui/src/flight/flight.ts` calculates everything from one moment on, in steps of 1/120 s. The tour sends how he stands there and is seen, with the light that he has, and from then on both pages calculate the same thing by the clock of the Mac. That moment is 0.05 s after the click, and until then he holds still in both pages, so that neither is ahead while the messages are on their way. For a few pictures he is drawn in both, at the same place. The layer says that he is on the display, but only when its page is as large as the display and the graphics card is there, and the tour stops drawing him while he still sits in his tree. No picture depends on how long a message takes.
- **The catch is steered, not blended.** In the last 0.2 s before the beat each mitt follows one curve of its own, from the place and the speed that it has on him to the place where the lip will be beside him then. It is calculated on himself, so that nothing leads through his head while he is still on his way to the side. From the beat on both hold a point on the display.
- **The picture is only as large as he is.** The window is as large as the display, but he is drawn into a canvas of at most 1,536 pixels, which is moved. How much of it he needs is not guessed: `ui/src/shared/tip/outline.ts` knows a box around everything that follows each joint, and skin is always between its joints.
- **Which display.** That of the panel, where the keyboard is. If he sits on another one, because the window lies across two, he leaves the window by himself.
- **The music** begins with an order from the page 0.17 s before he pushes off. The landing is the sample that the composer wrote, and a test compares the numbers of Rust and of the page.
- **From the tour to the app.** As soon as he is in, the app is built behind the tour (`ui/src/window.tsx`), out of reach. When he has waved, the tour fades over it. `Main` is told that he is about to say hello, and keeps his hollow empty until he has. The page has one drawing context, so while the tour lies over it `Main` shows the hollow as a still picture (`behind`), and opens its own live tree once the tour is gone.
- **Nothing stays.** The layer goes when he is in, with Escape (the page has 0.1 s to fade, and after 0.25 s the shell takes it away in any case), when the tour is closed, loads again or goes back down, when the process of its page ends, when drawing fails, when the panel at the notch comes in because somebody has called him, when he was not seen on it 0.12 s before he pushes off, before the app quits, and in any case 6 s after it came. The tour goes on as soon as it hears that the layer is gone. If the Mac sleeps in the middle of it, the flight is over when it wakes. The page that has the flight can call two commands: how it goes, and hearing when it begins.
- **The end of the tour is saved first,** so whatever happens then, it does not begin again.

To see it without the app: `npx vite` in `ui/`, then `/finale.html`. It is a pretended desktop with the real pages in it.

## Longer texts

A story, a letter or a paragraph is the step `write`. The text comes from a request of its own, without a schema and at temperature 0.8, and is typed in pieces while it is being written. For the person that is one step. A model that types one sentence as a "story" gets a real one written instead. If the person interrupts, the text so far stays, and the next `write` goes on from there. "Continue this" moves the caret behind the last word first.

The text knows what the person wants remembered, such as how they sign their mails. In a lesson the person writes it, and Tip only shows where. In a routine it is written anew each time, by the model.

Everything else keeps temperature 0, because it is a decision.

## Making things once, and saying "done" only when it is so

| | How it works | Where |
|---|---|---|
| **What Tip has made** | An account of every entry, note, event and folder that came with a step of this task: its name, its window, and whether it is still there. The same name is not made twice in one list. In another list Tip hears of the first one, and at the end there have to be exactly as many as were asked for. "Two", "both", "twice", several days or two named lists are respected | `made.rs` |
| **Taking it back** | What Tip made in this task, in the window where he made it, he deletes again without a word, by the bare delete key, a button of the window or the menu bar. It has to be the very element that came with his step: the same name in another week or further down a list proves nothing. After the app has drawn its list anew he is asked again. A twin, a second selection, a dialog, a shortcut that empties the Trash or a command such as "Delete List" is judged like any other deletion | `Gate::is_from_us` |
| **What was there before** | The name of something that the person did not speak of is not typed over when something new was asked for, and otherwise only after a word about it. Whatever went missing on the way is named before "done", unless they wanted things gone or go through several of them | `made.rs` |
| **Days and times** | Written in the way of their field, read from what it holds. Which of two numbers is the month is never guessed. A value that is there already is not typed again, one that is refused is not repeated, and a field that gives a value back gets the tab key the next time | `forms.rs`, `control/src/ax/moment.rs` |
| **Names** | In the words that were said: a small word that was left out is put back, and a place or a time behind the name of an event is pointed out. The name that they gave to a list does not become an entry on one | `words.rs`, `session/act.rs` |
| **When it is due** | A reminder for which they said a day, and that shows none, is not done | `verify.rs` |
| **Sending once** | The same message to the same people does not go out again in slightly different words. Another number, such as an hour or a date, makes it another message, and a correction by the person clears that | `Note::repeats` in `policy` |
| **The right one of several** | Where many buttons have the same name, the account says what each belongs to, so a large kettle does not pass for a small one. Of two entries with one name in view, a word is said if the one on another day than the named is opened, unless it is to be moved, and an entry that was made in another list than the named one is pointed out | `witness.rs`, `days.rs` |
| **The way on** | A click that does nothing names the box or button beside it, the end of a page names the search field, and a note that is open already names the field with its text | `effects.rs` |
| **What was carried away** | Whoever comes back to the folder it was in hears where it is now | `witness.rs` |
| **Marks** | A flag, a star or a pin that nobody spoke of is refused once | `words.rs` |
| **Looking into things** | A word after five files or folders that were opened for nothing, and an end after eight. Where a request is about each of several, as in "add up all my bills", each may be opened once | `session/turn.rs` |
| **The check** | Hears from which line of a mail or page a typed value was taken, because the wrong one of two mostly stands close by | `witness.rs` |

The date fields of macOS (`AXDateField`, `AXTimeField`, `AXDateTimeArea`) are filled after what the headers say about them. No real one was tried yet.

## Tip about himself, and talk

The open models that Tip thinks with have read much that other assistants said about themselves. Without a word about it, one of them introduced itself to the owner as Claude. So who he is does not depend on the model alone.

| | How it works | Where |
|---|---|---|
| **Hello** | A greeting and nothing else, in ten languages, is answered at once and without the model, in one of four ways by turns. In the middle of a task he says that he is still at it. "Good evening" from a newsreader is no greeting then | `says_hello` in `myself.rs` |
| **The usual questions** | Who he is, whether he is Claude, ChatGPT, Siri or a person, which model, who made him, listening, privacy and what he can do are answered at once and without the model, in ten languages. Only a whole question counts, or several of them. As soon as there is anything else in the sentence, as in "who are you, write that in the note" or "ask Claude who made it", it is a request like any other. A wording that also asks about a thing or about other people, such as "¿es real?" or "wer sind sie", is left to the model. In the middle of a task he answers and goes on | `myself.rs`, `myself/said.rs` |
| **What he says** | True for everybody, because nothing is looked up for it. He is an AI and no person, and he thinks with an open model that others have made and that "About Tippamitt" names. Asked whether he is one of the families of open models, he does not deny it. His microphone opens when he is called, and by itself only for the answer to a question of his (hands-free, `listen_for_answer`). It closes when he leaves or after half a minute of silence. No sound is kept, but the words of a request are, unless "Keep activity" is off, and he says so. The answer is in the language of the question if there are words for it, which is English and Hebrew so far, and otherwise in the language of the app | `About::answer` |
| **All other wordings** | The model answers from the part YOURSELF of the prompt | `prompt/system.txt` |
| **The guard** | Everything the model has him say or ask, and the text of an ending, passes one function. A sentence in which he says that he is another assistant or a person, or that another company has made or trained him, or that he is no AI, is replaced by the right one. So is a bare "Claude" or "yes" as the answer to a question about him. It reads English, Hebrew, German, Spanish and French. It leaves alone what stands in quotation marks, what somebody else "says" or "writes", and what stands word for word in the request, in what he typed or in the window he reads from. What he types or writes for somebody never passes it | `myself/guard.rs`, `in_his_name` in `session/turn.rs` |
| **Talk** | Thanks, a joke, a sum or the capital of Peru gets its answer without a step and without the check at the end. All of this has to be so: every part of what was said is a remark, a sum, a question about him or one of general knowledge, no app is named, what is asked for does not stand in the window in front, no step was taken, and the answer neither says nor promises that anything is done, nor how something on this Mac is now. In doubt it is a task and needs proof. General knowledge is recognised by its form: the capital, population or meaning of something, who wrote or invented it, how many legs a spider has. "What is Dana’s birthday" and "which hotel is best" are tasks. In other languages only capitals and populations are known | `talk.rs`, `is_only_said` |

- **An ending is read out as it stands.** Every "done" of the model comes by `claim` in `session/turn.rs`. If it only tells about the person or about what was said ("Greeted the user", "Answered the question"), the model is asked once for the words themselves. If it has none, he says that he could not find the right words. Whatever is left of "the user" in an ending becomes "you" (`ending.rs`, `finish`). It knows the person in eight languages, and turns the sentence round only in English.
- An answer to talk is `verified`, because there is nothing left to check. It does not mean that a fact was looked up. The prompt asks the model to say so if it is not sure.
- If the wake word is ever offered, his sentence about the microphone has to change with it.

## Trying it on a real Mac

With the feature `dev`, which no release has, the app takes orders from a command line:

```sh
DEV=1 crates/app/bundle/build.sh          # and quit any copy that runs
open -n -W -a Tippamitt --stdout "$(tty)" --stderr "$(tty)" --args --dev-screen
open -n -W -a Tippamitt --stdout "$(tty)" --stderr "$(tty)" --args --dev-say "write a short story in this document"
```

- `--dev-screen` prints what the model would be shown of the window in front. `--dev-picture FILE` also saves the picture. Neither needs a model or touches anything.
- `--dev-say WORDS` carries out a request and prints each step and the journal.
- `--dev-wait SECONDS` is the time to bring the right window to the front, 3 if left out.
- `open` matters: started from Terminal directly, the app would have Terminal's permissions.

## Prompt layout

1. System prompt and examples: byte-identical for a given app version.
2. App list and locale: stable for a session. Apps that are installed later are read when a request begins, and the model hears of the new ones in a line of their own.
3. Screen, captured when the hotkey goes down and processed while the person talks.
4. Task: the person's words and the date.
5. Turns: steps, results and screen diffs, append-only.

What the person wants remembered stands at the end of block 2 as `MEMORY` lines, at most 600 tokens, or 300 on Macs with 16 and 24 GB. Changes are only ever appended.

## Beside a task

| | How it works | Where |
|---|---|---|
| **Waits** | At most three, for 12 hours at most. Each has a small task that looks on, so the Mac and Tip are free. A click that was waited for is made behind other windows, without the pointer and without the model. Something final still gets its heads-up or card, by the person's own setting | `session/waits.rs`, `session/lookout.rs` |
| **Lessons** | The person does each step and Tip points at it. What nobody asked for is never pointed at, whatever "Ask me" says. The end is proven like that of any other task | `session/teach.rs`, `lesson.rs` |
| **Memory** | Only the person's own words become a note, cut out of the sentence they said. A note says who or what is meant and never asks for a step. In the middle of a task it is kept at once, and only the rest is a correction | `memory.rs`, `session/keep.rs` |
| **Routines** | Learnt from what was done. Each step finds its control in the live window and passes the same gate as any other. At the first one that does not fit, the model takes over. A wait keeps its place, and nothing behind it is done before its time | `routine.rs`, `session/replay.rs` |
| **Languages** | The language comes with the words, spoken or typed, and belongs to that one request. Typed words that could be in several count as the Mac's first language. Whoever speaks only English to Tip has a second recogniser beside Apple's, and one text is made of both | `route.rs`, `app/src/agent/tongues.rs` |

- **Typing** (`app/src/agent/writing.rs`). The page only says whether somebody is at the field and whether there are words in it (`UiCommand::Field`), and the rest follows from that. For the harness, somebody who writes is somebody who has begun to speak: work rests for as long as it takes. An ending that failed means that there were words nobody has read, and the task is held. A question, a card and a result are left alone until something is sent.
- **Whether the microphone is on** is kept by the shell, with the settings (`microphone_off`, which was `typing_only` for a day). `turns_microphone_off` in `talk.rs` says which commands change it. The backend hears of it before the command itself, and it holds even if the disk is full.
- **One order for reading a request**, in `route.rs`, for final words, for answers begun early and for early commands.
- **Stop ends everything**: the step, the waits, the lesson and the drawing. Work that has turned into waiting less than a second ago counts as work, because nobody presses faster than that. Closing the hollow later leaves waits alone.
- **A question is answered, not proven.** If somebody only wants to know something, a line that was on the screen all along is proof enough, as long as the answer says what stands there. Otherwise the answer is still given, and marked as not checked. Turning pages by a button, as in System Settings, is still only looking. If what he says stood on a page that he has left again, they hear it, not checked.
- **What no window has shown is never told.** On 31 December, asked for four facts in System Settings, the model clicked past the pages in one go and answered "Apple M1, Sonoma 14.2" on an M5 with macOS 27.3. The words and values of all windows of a task are kept, and an answer with a value that is in none of them goes back to the model once, and then not to the person (`never_shown` in `witness.rs`). Counts up to 60 and rounding by one are let through, and so are made-up names without a digit.
- **Tests:** `harness/tests/together.rs` runs the features at the same time and stops each kind of work after every single event.
