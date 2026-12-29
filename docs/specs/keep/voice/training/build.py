a=open('spec1.md').read();b=open('spec2.md').read()
def sub(s,x,y,n=1):
    assert x in s,x[:70]
    return s.replace(x,y,n)
i=a.index("1. **The name is");j=a.index("4. **Tip knows the language")
a=a[:i]+'''1. **The name is "Hey Tippamitt", and only that.** "Hey Tip" is offered nowhere. With the same training it was heard far less often at the same number of false alarms (section 9).
2. **Two stages. A tiny detector of our own hears that it might be the name, and Apple's `SpeechTranscriber` confirms it.** Neither can do it alone. The detector has 24,866 parameters, runs in plain Rust and takes 0.03% of one core. The transcriber never writes the name correctly ("Hey, tipper mate", "Hey, to permit"), but what it writes sounds like it, and that is enough.
3. **The switch stays hidden until the detector has been trained on more voices.** Everything around it is ready to build. Today it hears 77 of 100 requests from natural synthetic voices. The gate for showing it is in section 3. No Apple voice may be used for that training: the macOS 27.3 licence, section 2F, allows system voices for "personal, non-commercial use" only.
'''+a[j:]
a=sub(a,"| \"Hey Tippamitt, open Safari\" | The hollow opens within 150 ms of the last sound of the name. The words appear without the name. The request ends by itself, as in hands-free mode |",
"| \"Hey Tippamitt, open Safari\" | The hollow opens at most half a second after the name, usually while the person is still speaking. The words appear without the name. The request ends by itself, as in hands-free mode |")
a=sub(a,"| Something that only sounded like it | The hollow opens and closes again as soon as the words are known. No message, no task, nothing in Activity |",
"| Something that only might have been it | Nothing. The check runs unseen and takes under a second |")
i=a.index("```\nwaiting    built-in");j=a.index("## 4. Which language")
a=a[:i]+'''```
waiting   built-in microphone ─► last 2 s in memory ─► Wake (0.2 ms a second) ── might be ──┐
                                                                                            ▼
checking  the same sound ─► SpeechTranscriber, English ─► "Hey, tipper mate" ─► name::end_of_name
                                                                                            │ yes, it ended at 2.58 s
                                                                                            ▼
listening the same stream from there ─► recogniser A ─┐          VoiceEvent::Called, the hollow opens
                                     ─► recogniser B ─┴► the surer one ─► Final
```

The microphone is not reopened when the name is heard, and the request is cut out of the sound, not out of the text. That makes one breath work, in every language and with every recogniser.

## 3. The name

### `crates/voice/src/wake.rs`, Appendix A

`Wake::hear(&[f32; 160]) -> Option<[f32; 2]>`: 32 mel bands every 10 ms, a level that follows slowly, one convolution and six separable ones. It answers every 20 ms. Everything is causal, so it keeps a few frames and nothing else. The second output is "Hey Tip" and is not used.

- Weights: `crates/voice/assets/hey-tippamitt.bin`, 98,124 bytes, `include_bytes!`, SHA-256 `cf71b150447be225f52df94178327b2731f23bcd16e1e936c9c64b3afe777511`. Copy it from `keep/` of the prototype folder (section 9) **first**, because that folder does not survive a restart.
- `MIGHT: f32 = -2.0`. After a hit, nothing for 2 s. In 7 hours of prose read aloud that meant 28 checks an hour.

### `crates/voice/src/name.rs`, Appendix B

`end_of_name(&[Word]) -> Option<f32>`: a greeting among the first five words, and after it consonants that need at most 2.7 changes to become `h t p m t`. Letters made at the same place count as one (t and d, p and b). Vowels do not count. The answer is the time at which the name ends.

It counts only if that lies between 1.0 s before and 0.7 s after the moment at which the detector fired. The detector fires about 0.34 s before the name is over.

### The check in Swift

A new `NameCheck` in `swift/Name.swift`, with `sky_name_open`, `_feed` and `_close`. It is not the recogniser of the request:

- `SpeechTranscriber(locale: en-US, transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [.audioTimeRange])`, `modelRetention: .processLifetime`. **Not `DictationTranscriber`**, which the app uses for requests: on the same 151 clips it wrote something that passes 84 times, and `SpeechTranscriber` 124 times.
- Live results have no useful word times, only final ones do. So: as soon as a live text passes `end_of_name`, call `analyzer.finalize(through: nil)`. The final result with times came 13 to 33 ms later.
- The detector's hit to a confirmed name: 0.32 to 0.87 s, because live results come in steps. The person is usually still speaking.
- Give up 2.5 s after the hit.
- It needs macOS 26 and Apple's English model, whatever language the person speaks. Without the model the switch says `Needs Apple’s English speech model` with the button **Add** (section 4). On macOS 15 the switch is not shown.

### `crates/voice/src/capture.rs`

```rust
pub trait AudioInput: Send {
    /// Starts capturing from a microphone that costs nobody anything: built in or wired, never Bluetooth.
    /// `Err(VoiceError::NoMicrophone)` if there is none. Large buffers, because nobody waits for the sound.
    fn open_quietly(&mut self) -> Result<InputFormat, VoiceError> { self.open() }
    // … as before
}
```

`Microphone::open_quietly`: the default input unless its `kAudioDevicePropertyTransportType` is `kAudioDeviceTransportTypeBluetooth` or `…BluetoothLE`; otherwise the first input with `…BuiltIn`, then `…USB`. Read it with `objc2-core-audio` 0.3.2, which cpal already brings. `BufferSize::Fixed(4096)`, which is 85 ms at 48 kHz, clamped to what the device supports. `moved()` compares with the device this rule picks now.

### `crates/voice/src/session`

```rust
// mod.rs
impl VoiceSession {
    /// Listens for the name whenever nothing else is going on, until told otherwise.
    pub fn wait_for_name(&self, on: bool) -> Result<(), VoiceError>;
}
enum Command { /* … */ WaitForName(bool) }

// lib.rs: a stage like the others, so that tests can bring their own
pub trait NameCheck: Send {
    /// `heard` is the sound so far. More follows through `Utterance::feed` of what this returns.
    fn begin(&mut self, heard: &[f32]) -> Result<Box<dyn NameTrial>, VoiceError>;
}
pub trait NameTrial: Send {
    fn feed(&mut self, samples: &[f32]);
    /// `Some(Some(t))`: it was the name, which ended `t` seconds after the first sample. `Some(None)`: it was not.
    fn poll(&mut self) -> Option<Option<f32>>;
}

// engine.rs
struct Waiting {
    front: FrontEnd,
    wake: Wake,
    /// The last two seconds, clean. During a trial everything since its beginning, at most 6 s.
    ring: VecDeque<f32>,
    pending: Vec<f32>,
    trial: Option<(Box<dyn NameTrial>, Instant)>,
    last_audio: Instant,
}
pub(super) struct Engine { /* … */ waits: bool, waiting: Option<Waiting> }
```

- **Pace.** `Worker::run` waits `engine.pace()` for a command: 10 ms as today, 80 ms while only `waiting` is set and no trial runs. Commands still arrive at once.
- **Entering.** In `settle`, when nothing is recorded or owed and `waits` is set. If the stream is open and came from `open_quietly`, keep it. Otherwise open it. Emit `Waiting { on: true }` before `Mic { open: true }`.
- **A hit** begins a trial with the ring. Nothing is emitted. A second hit during a trial is ignored.
- **It was the name.** Take the stream over into `Listening` with `mode: HandsFree`. `begin_turn` with the sound from 60 ms before the end of the name, all at once. Emit `Waiting { on: false }`, then `Called`. If nobody goes on within 5 s: `Ended { reason: Idle }` without a failure.
- **`start` from the key** ends a trial, closes the quiet stream and opens the default input, as today.
- **Failure.** If the microphone cannot open, try again after 5 s, 30 s and then every 60 s. One `tracing::warn!`, no message to the person: they did not ask for anything just now. If the check fails, the trial counts as "not the name".
- `Drop`, `stop` and `Shutdown` close it. `stop` does not clear `waits`: Tip waits for its name again after a stop.

'''+a[a.index("### `contract`\n\n```rust\npub enum VoiceEvent"):a.index("### Making the weights again")]+'''### Making the weights again

A developer does this, never the app. The scripts are in `keep/training/` and belong in `assets/voice/wake/`.

1. 160 voices: the voice prompt of Phonon 31M, moved a little in random directions (`mkv3.py`). The recogniser throws out those that cannot be understood. 128 were left.
2. 1,800 clips of the name, 1,500 of "Hey Tip" and 1,500 of 66 phrases that sound alike ("Hey, to permit", "Hey Timothy"). About half of the first two go on with a command. **Write "Hey Tippa mitt" or "Hey tipper mitt" for the synthesiser.** From "Tippamitt" Phonon makes "tip-EMM-ett". Throw out clips whose transcript does not pass `end_of_name`; 1,746 were left.
3. Each is changed up to four times in pitch, length of the vocal tract and speed, each on its own (`vary.py`).
4. 2,148 sentences of technical prose and random dictionary words as everything else that people say.
5. Every example gets a room, noise or other people talking, a microphone with a narrow band, a random level and a hiss (`train.py`).
6. 2,500 steps on the processor, 12 minutes.

Licences of everything in the training data: Phonon 31M and its default voice, Apache-2.0. Text: the Rust and Cargo documentation, MIT or Apache-2.0, and `/usr/share/dict/words`, whose README calls the 1934 dictionary free of copyright. They go into the list of licences in the About window. No Apple voice, no recording of a person.

### The gate for showing the switch

**What is missing is voices, not a better design.** The same net was also trained with the Mac's other voices added, for this measurement only, and tried on four voices that it had never heard. At a setting where none of the 120 "Hey …" sentences got through, it heard 72% of the requests. With Phonon alone it was 32%, and one got through. A larger net trained for longer, and the average of several nets, did worse.

So, before the switch is shown, on a Mac that nobody else is using:

1. Add clips from **ZONOS3-Mini** (27 voices, takes speaker embeddings) and **Qwen3-TTS VoiceDesign** (a voice from a description). Both are Apache-2.0 and already in the Hugging Face cache of this Mac. They need the graphics chip and several GB: one at a time, with `mx.set_cache_limit(256 << 20)`.
2. Add at least 20 people who say it ten times each and agree to that in writing. Keep a quarter of them for the test only.
3. If that does not reach the gate, take the encoder of LiveKit WakeWord 2 (code, encoders and weights Apache-2.0) and train it on our own clips. LiveKit's own way to train makes the speech in its cloud, which we do not want.

| Gate, on people and voices that were not in the training | Now | Needed |
|---|---|---|
| Requests heard, near and across a quiet room | 77% (synthetic) | 90% |
| Other people's sentences that begin with "Hey" or "Okay" | 7% open it | 3% |
| False openings in 7 hours of other speech | 0 | 0 |
| Accents: people who speak another language first | 27% (synthetic) | 80% |

Until then `Settings.wake_word` works for testing with `TIPPAMITT_WAKE=1`, and no page mentions it.

'''+a[a.index("## 4. Which language"):]
a=a.replace("\n  - `Ended { NotCalled }`: to the harness as `Ended { Idle }`. During a task, `Verdict::Nothing` lets the work go on, because nothing was `said`.","\n  - If nobody goes on after the name, `Ended { Idle }` reaches the harness as today. During a task that is already `Verdict::Nothing`, so the work goes on.")
a=a.replace('''pub enum EndedReason { /* … */ /// It was not the name after all.
    NotCalled }

''','')
R='''Prototypes: `/private/tmp/claude-501/s/514180768524/scratchpad/voice-languages`. What has to be kept is in `keep/` there (8 MB). **Copy it before the next restart.** Nothing was downloaded, and nothing was played. The Mac was busy with other work the whole time (load 6 to 27), so delays are on the high side.

### The name

Everything was tested with voices that the detector had not heard in training: the Mac's own. 8 natural ones, and 22 of other languages that read English as well as they can.

**"Hey Tippamitt" or "Hey Tip".** The first detector, alone, at 0.4 false alarms an hour in 7 hours of other speech, clean sound:

| | Natural voices | Foreign voices |
|---|---|---|
| Hey Tippamitt | 75% | 41% |
| Hey Tip | 6% | 14% |

**The whole chain as it would ship**, through the Rust code and Apple's transcriber, in a room with noise 12 to 30 dB below the voice:

| | Result |
|---|---|
| Requests from natural voices | **77%** of 176 |
| From foreign voices | 27% of 44 |
| 7.0 hours of prose and random words, read by 29 voices | **0 false openings**, 28 checks an hour |
| 120 sentences that begin with "Hey" or "Okay" | 7% open it, most of them written to sound alike: "Hey, did Pam meet you at the station?" |
| 576 phrases made to sound alike: "Hey, to permit it" | 6% |

An earlier rule looked perfect, with 91% heard and nothing false in those 7 hours. Then new sentences with "Hey" in them were tried, and a quarter got through. The numbers above are from after that. The setting was chosen with the 120 sentences in view, so new ones may do a little worse.

| | Measured |
|---|---|
| Rust against PyTorch, same clip | equal to 0.0001 once the level has settled (10 s) |
| Processor time, for each second of sound | 0.18 to 0.31 ms on the M5, which is 0.02 to 0.03% of one core |
| Apple's recognisers alone | no. They write "Hey superman", "Hey, temperament". `contextualStrings` changed nothing |
| The request after cutting at the end of the name | 93 of 127 still as spoken, with robotic voices and noise. Cut from the text instead: 101 |

### Languages

| | Measured |
|---|---|
| Languages, voices, what is installed | read on this Mac, section 4 |
| English recogniser on 56 English and 126 other sentences, nine languages, one voice each | `SpeechTranscriber`: a border at 0.74 is right for 98% and 100%. `DictationTranscriber`: at 0.70, for 95% and 98% |
| Two recognisers in one analyser | 98 and 81 ms with one, 102 and 119 ms with two, for a short sentence |
| The policy patch | 22 of 177 wrong before, 0 after. On 68 new sentences 11 before, 10 after, 2 once their causes were mended. All tests of the crate pass |
| `tongues.rs` and `parse_in` | all 94 unit tests of `harness` pass in a copy, among them SENT sentences in nine languages |
| App names in any language | `InfoPlist.loctable` read for Notes, Mail, Calendar, Messages, System Settings, Music, Reminders and Photos |
| Right to left, Japanese words | seen in pictures of the settings, Activity and the companion. All 90 tests of the interface pass |

### Microphones

Reading which processes use a microphone, and what kind of device it is, needs no permission and takes 4 ms.
'''
b=sub(b,"@RESULTS@",R)
b=b.replace('and 37 ways to say it','and SENT ways to say it')
a=sub(a,'Settings › Talking to Tip, below the shortcut:','Settings › Talking to Tip, below the shortcut. Hidden until the gate in section 3 is passed:')
a=sub(a,'Off until it is turned on |','Off until it is turned on, and hidden until the detector is good enough (section 3) |')
b=sub(b,'''- **No human voice has said the name yet.** Everything that was heard is synthetic, and so is everything that must not wake it. Real rooms, accents, children, television and music are unknown. First run with the owner, below.
- Fewer than 100 natural voices and phrases were in the test. One clip is one per cent.
''','''- **No human voice has said the name yet.** Everything that was heard is synthetic, and so is everything that must not wake it. Real rooms, accents, children, television and music are unknown.
- The 176 requests come from only 8 voices, so 77% may well be 65 or 85 with others.
- The waiting state itself: `Waiting`, the trial and the takeover of the stream are designed and not built.
''')
b=sub(b,'''1. Say "Hey Tippamitt" 20 times: near, from across the room, quietly, with music on. At least 18 must be heard. If fewer are, lower `THRESHOLD` by 1 and count false alarms again.
2. Leave it on for a working day. A counter in memory, shown in the menu while Option is held, says how often the detector fired and how often the check refused. At most one false opening in two hours.
''','''1. With `TIPPAMITT_WAKE=1`, say "Hey Tippamitt" 20 times: near, from across the room, quietly, with music on. This is the first number from a real voice, and it says how far section 3 still has to go.
2. Leave it on for a working day. The log says how often the detector fired and how often the check said yes. No sound and no words go into the log.
''')
b=sub(b,"| Tip says its own name in a reply | The echo canceller takes it out. Also, no fire counts within 300 ms of our own voice saying it |","| Tip says its own name in a reply | The echo canceller takes it out. Also, no hit counts while our own voice says it, and 300 ms after |")
b=sub(b,"| The shortcut while waiting | The quiet stream closes and the default microphone opens. 800 ms of pre-roll come from the ring |","| The shortcut while waiting | The quiet stream closes and the default microphone opens, as fast as today |")
b=sub(b,"- `voice/name.rs`: 20 transcripts from the prototype with cost and cut, and 20 that are not the name.\n","- `voice/name.rs`: the tests in Appendix B, and the 120 \"Hey …\" sentences: no more than 9 may pass.\n")
b=sub(b,"the name and a pause; not the name after all gives no `Final`;","the name and a pause; a trial that fails emits nothing at all; a second hit during a trial;")
b=sub(b,"`ring` never holds more than two seconds.","`ring` never holds more than two seconds, or six during a trial.")
b=sub(b,"| The detector, for each second of sound | 0.5 ms of processor time (0.29 measured) |\n| Last sound of the name until the hollow opens | 150 ms |","| The detector, for each second of sound | 0.5 ms of processor time (0.31 measured) |\n| The end of the name until the hollow opens | 0.5 s (0 to 0.5 measured) |")
b=sub(b,"`wake.rs`, `name.rs`, `recognizer/choice.rs`","`wake.rs`, `name.rs`, `swift/Name.swift`, `recognizer/choice.rs`")
b=sub(b,"| 4 | The name: `wake.rs`, `name.rs`, the waiting state, `agent/name.rs`, the switch | medium. The detector and the check are finished code |","| 4 | The name: `wake.rs`, `name.rs`, the waiting state, `agent/name.rs`, hidden | medium. The detector and the check are finished code |\n| 4b | More voices, new weights, the gate, then the switch | medium, and it needs a free Mac and people |")
b=sub(b,'FINISH.md: this covers "a wake word" and "more languages" in section 4.','FINISH.md, section 4: "more languages" can be ticked after step 6. "A wake word" only after 4b.')
b=sub(b,"`voice/wake.rs`: the numbers for one short clip match a stored list to 0.001.","`voice/wake.rs`: the numbers for one clip of 15 s match a stored list to 0.001 after the first ten.")
E='''
## Appendix A: `voice/src/wake.rs`

Run `cargo fmt` over it. Add `realfft`, which the crate already has.

```rust
'''+open('ws/../wake/src/lib.rs').read().replace("pub mod name;\n\n","").strip()+'''
```

## Appendix B: `voice/src/name.rs`

```rust
'''+open('wake/src/name.rs').read().strip()+'''
```

## Appendix C: the patch for `policy`

Made against `asked.rs` and `lexicon.rs` as of 29 December, 17:12. The whole files and `requests.tsv` are in `keep/`.

```diff
'''+open('keep/policy.diff').read().strip()+'''
```

## Appendix D: `harness/src/tongues.rs`

`fastpath.rs` gets two things for it: `plain_char(c) -> Option<char>`, which is the inside of `plain` for one letter and `None` for punctuation, and

```rust
/// The same in the person's other languages, given as `he-IL`. English always works.
pub fn parse_in(words: &str, apps: &[AppInfo], search_url: &str, languages: &[String]) -> Option<Match> {
    use crate::tongues::{Said, of};
    parse(words, apps, search_url).or_else(|| {
        let command = of(languages).find_map(|t| match t.read(words.trim(), plain_char)? {
            Said::Id(id) => whole(id.english(), apps, search_url),
            Said::Open(name) => find_app(&name, apps)
                .map(Command::Open)
                .or_else(|| spoken_url(&name).map(Command::Url)),
            Said::Quit(name) => find_app(&name, apps).map(|a| Command::Quit(Some(a))),
            Said::Write(text) => Some(Command::Type(text)),
            Said::Search(query) => Some(Command::Url(search_url.replace("{}", &encode(&query)))),
        })?;
        Some(Match { command, rest: None })
    })
}
```

```rust
// Run `cargo fmt` over it.
'''+open('ws/crates/harness/src/tongues.rs').read().strip()+'''
```

## Sources

- macOS 27.3 licence, section 2F "Voices; Live Captions": `/System/Library/CoreServices/Setup Assistant.app/Contents/Resources/en.lproj/OSXSoftwareLicense.rtf` on this Mac.
- `Speech.swiftinterface` and `AudioHardware.h` in the macOS 27.3 SDK. No API for a wake word of one's own was found there or in Apple's documentation.
- [Phonon and `ptts`](https://github.com/gradium-ai/xn-ptts), [ZONOS3-Mini](https://huggingface.co/Zyphra/ZONOS3-Mini), [LiveKit WakeWord 2](https://livekit.com/blog/livekit-wakeword-2), [Supertonic 3, mirror](https://huggingface.co/mlx-community/supertonic-3), [open-weights speech arena](https://artificialanalysis.ai/text-to-speech/leaderboard/open-weights).
'''
def fix(t,x,y):
    assert x in t,x[:60]
    return t.replace(x,y,1)
i=b.index("Prototypes: `/private");j=b.index("Prototypes: `/private",i+5);b=b[:i]+b[j:]
b=fix(b,"| Undo in the text | macOS words | macOS words | macOS words | macOS words | macOS words |\n","")
b=fix(b,"| The lid is closed with a display attached | The built-in microphone is off by hardware. It delivers silence, `STALL` reports it, and it goes on with a wired one if there is one |","| The lid is closed with a display attached | The hardware switches the built-in microphone off. `open_quietly` then takes a wired one, or gives `NoMicrophone`. Read the lid from `AppleClamshellState` of `IOPMrootDomain`. Not tried |")
b=fix(b,"the four tests in Appendix D: every language","the tests in Appendix D: every language")
b=fix(b,"| First sound, quiet Mac | 12 ms | 11 to 24 ms |\n| First sound, very busy Mac (load 20) | 12 ms, once 1.9 s | 124 ms, at worst 550 ms |","| First sound, fairly quiet Mac | 18 ms, the first time 446 ms (earlier research) | 11 to 24 ms |\n| First sound, very busy Mac (load about 20) | 12 ms, the first time 1.9 s | 124 ms, at worst 550 ms |")
a=fix(a,"- `session/mod.rs` and `turn.rs` call `parse_in` in the three places that call `parse`.","- `session/mod.rs`, `turn.rs` and `model.rs` each call `parse` once. They call `parse_in` instead.")
a=fix(a,"- In the tour nothing changes. Stop 7 gets one line below the shortcut: `Or turn on “Hey Tippamitt” in Settings.`","- In the tour nothing changes until the gate is passed. Then stop 7 gets one line below the shortcut: `Or turn on “Hey Tippamitt” in Settings.`")
n=sum(l.startswith('            ("') for l in open('ws/crates/harness/src/tongues.rs').read().split('fn people_say_it_like_this')[1].split('fn anything_else')[0].splitlines())
a=a.replace('SENT',str(n));b=b.replace('SENT',str(n))
s=a.rstrip()+"\n"+b.rstrip()+"\n"+E
assert "@" not in "".join(l for l in s.splitlines() if l.startswith("@@R"))
import re;print(re.findall(r"@[A-Z]+@",s))
open('/Users/rani/code/rust/localSkydive/docs/specs/voice-and-languages.md','w').write(s);print(len(s),s.count("\n"))
