# Voice and languages: the name, ten languages, a better voice

| | What the person gets |
|---|---|
| **The name** | "Hey Tippamitt, open Safari", in one breath and without a key. Off until it is turned on |
| **Languages** | Speak any of ten languages. Tip notices which one, answers in it, and its fast commands work in it. The interface is in English, Hebrew, Spanish, French, German and Japanese |
| **The voice** | Spoken replies in English in a voice that sounds like a person, 65 MB. Other languages use the best voice that is on the Mac |

**The main decisions**

1. **The name is "Hey Tippamitt", and only that.** "Hey Tip" is offered nowhere. With the same training it was heard far less often at the same number of false alarms (section 9).
2. **A detector of our own finds the name, and the speech recogniser confirms it.** The detector is @WPARAMS@ parameters in plain Rust and takes 0.03% of one core. Apple's recogniser cannot do this alone: it writes "Hey superman" or "Hey, temperament", and contextual words do not change that.
3. **No Apple voice may train the detector that we ship.** The macOS 27.3 licence, section 2F, allows system voices for "personal, non-commercial use" only. Training used Phonon 31M alone (Apache-2.0). `say` voices were used only to measure.
4. **Tip knows the language from two recognisers that listen at once**, the ones for the person's own macOS languages. The surer one wins. There is no language model and no menu to pick from.
5. **Final steps in other languages get a second opinion.** Word lists alone got 11 of 68 new sentences wrong. Two kinds of mistake would have sent or deleted something that the person had forbidden. Section 5 fixes those and adds a check by the model that costs no waiting time.

Left out: other names, a name per language, training on the person's own voice, "stop" without the name, translation of replies, a voice for every language, voice cloning, a voice picker.

## 1. What the person says and sees

### The name

Settings › Talking to Tip, below the shortcut:

> **Answer to “Hey Tippamitt”** (switch, off)
> The microphone stays on for its name. Nothing is written down or kept until you say it.

| Moment | What happens |
|---|---|
| Turned on | macOS shows its orange dot and keeps showing it. That is honest: the microphone is on. The sidebar says **Awake** / `Listening for “Hey Tippamitt”`. The menu bar shows Tip with one ear up, and its status line reads the same |
| "Hey Tippamitt, open Safari" | The hollow opens within 150 ms of the last sound of the name. The words appear without the name. The request ends by itself, as in hands-free mode |
| "Hey Tippamitt" and a pause | The hollow is open and waits 5 seconds. Then it closes without a message |
| Something that only sounded like it | The hollow opens and closes again as soon as the words are known. No message, no task, nothing in Activity |
| During work | The name is the same as pressing the shortcut: Tip lets go and listens. "Hey Tippamitt, stop" works |
| While Tip talks | The name still works. Tip's own voice is taken out of the sound first |
| Another app uses a microphone, the screen is locked or asleep, Low Power Mode, or only a Bluetooth microphone | The microphone is really off. The sidebar says **Asleep** and why: `Not during calls`, `Not while the Mac saves power`, `Not with a Bluetooth microphone alone`. It comes back by itself |

- **No sound when it wakes**, because taps are off while the microphone records. The hollow is the answer.
- **Asleep still means that the microphone is truly off** (DESIGN.md). While Tip waits for its name it is awake: pose `resting`, never `asleep`.
- The built-in microphone is used, even if AirPods are the default. Opening a Bluetooth microphone would drop their music to telephone quality for as long as the setting is on.
- In the tour nothing changes. Stop 7 gets one line below the shortcut: `Or turn on “Hey Tippamitt” in Settings.`

### Languages

Nobody picks a language. Tip listens in the first two languages of System Settings › Language & Region that macOS can recognise on this Mac, and English is one of them if it is anywhere in that list.

| Moment | What happens |
|---|---|
| The Mac speaks one language | Exactly as today |
| It speaks two, such as English and Hebrew | Each request may be in either. The words appear in the language that is being spoken |
| macOS has not got a language yet | One row in Settings › Languages: **Hebrew** `macOS can add this for free. It downloads from Apple.` with the button **Add**. Until then Tip hears the others |
| Tip answers | In the language of the request: `say`, questions, the result and the spoken reply |
| The interface | In the first language that we have. Settings › Languages › **Tippamitt in**: `Same as macOS` (default) or one of the six |

### The voice

Settings › Talking to Tip:

> **Spoken replies** (switch, off)
> Tip answers out loud, too. English gets a better voice, a 65 MB download.

Turning it on starts the download and speaks with the Mac's voice until it is there. If the best voice that the Mac has for the person's other language is the smallest kind, one quiet line follows: `Hebrew sounds better with an enhanced voice. Get one in System Settings › Accessibility › Read & Speak.`

## 2. How it works

```
waiting    built-in microphone ─► 2 s ring in memory ─► Wake (every 80 ms) ──fires──┐
                                                                                    ▼
listening  same stream, from 1.7 s before the fire ─► recogniser A ─┐        VoiceEvent::Called
                                                   ─► recogniser B ─┴► surer one ─► Name::cut ─► Final
```

The microphone is not reopened when the name is heard. That is what makes one breath work.

## 3. The name

### `crates/voice/src/wake.rs`, Appendix A

`Wake::hear(&[f32; 160]) -> Option<[f32; 2]>`: 32 mel bands every 10 ms, a level that rises at once and falls 4 dB a second, one convolution and six separable ones. It answers every 20 ms. Everything is causal, so it keeps a few frames and nothing else. The second output is "Hey Tip" and is ignored; it made the first one better at telling the two apart.

- Weights: `crates/voice/assets/hey-tippamitt.bin`, 155 KB, `include_bytes!`. Copy the file from the prototype folder (section 9) **first**, because that folder does not survive a restart.
- `THRESHOLD: f32 = @TH@`. After a fire, nothing for 2 s.

### `crates/voice/src/name.rs`, Appendix B

The recogniser never writes the name correctly, but what it writes sounds like it: "Hey, tipper mate", "Hey, to permit". So:

- `Name::cost(text) -> f32` compares the consonants of the first words with `h t p m t`. Letters made at the same place count as one (t and d, p and b). Vowels do not count. Above **2.7** it was not the name.
- `Name::cut(text) -> &str` drops the first one to six words that fit best, and prefers to end at a comma.
- Hebrew, Arabic and kana are mapped to the same seven classes by a table. Chinese is not, so there only the detector decides, and the audio begins 150 ms before the fire.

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

// engine.rs
struct Waiting {
    front: FrontEnd,
    wake: Wake,
    /// The last two seconds, clean. The only sound that is kept, and only here.
    ring: VecDeque<f32>,
    pending: Vec<f32>,
    last_audio: Instant,
}
pub(super) struct Engine { /* … */ waits: bool, waiting: Option<Waiting>, }
struct Listening { /* … */ called: bool }
```

- **Pace.** `Worker::run` waits `engine.pace()` for a command: 10 ms as today, 80 ms while only `waiting` is set. Commands still arrive at once.
- **Entering.** In `settle`, when nothing is recorded or owed and `waits` is set. If the stream is open and came from `open_quietly`, keep it. Otherwise open it. Emit `Waiting { on: true }` before `Mic { open: true }`.
- **Firing.** Take the stream over into `Listening` with `mode: HandsFree`, `called: true` and the ring as `pre_roll`, so that the turn begins with the name in it. `begin_turn` at once. Emit `Waiting { on: false }`, then `Called`. `idle_limit` is 5 s until the first word after the name.
- **Partials.** While `called`, send `Name::cut(text)`, and send nothing until something is left.
- **The end of the turn.** If `cost(text) > 2.7`, or nothing is left and nobody goes on for 5 s: emit `Ended { reason: NotCalled }` and no `Final`. Otherwise `Final` with the cut text. "Hey Tippamitt" alone, then the request after a pause, is one turn: the endpoint does not end a turn in which nothing is left yet.
- **`start` from the key** closes the quiet stream and opens the default input, as today.
- **Failure.** If the microphone cannot open, try again after 5 s, 30 s and then every 60 s. One `tracing::warn!`, no message to the person: they did not ask for anything just now.
- `Drop`, `stop` and `Shutdown` close it. `stop` does not clear `waits`: Tip waits for its name again after a stop.

### `contract`

```rust
pub enum VoiceEvent {
    // …
    /// The microphone is open only to hear the name. Sent before `Mic`.
    Waiting { on: bool },
    /// The name was heard, and the person goes on speaking.
    Called,
    /// The language of what is being said, such as `he-IL`. Before the first `Partial` in it, and again if it changes.
    Language { code: String },
}
pub enum EndedReason { /* … */ /// It was not the name after all.
    NotCalled }

pub enum UiEvent {
    // …
    /// Tip hears nothing but its name now. `off` says why it does not, when it was asked to.
    Waiting { on: bool, off: Option<WaitOff> },
}
#[serde(rename_all = "snake_case")]
pub enum WaitOff { InUse, Locked, Power, Bluetooth, NoAccess }
```

### `app`

- `Settings.wake_word: bool`, default `false`. A change calls `Core::follow_name`.
- `agent/name.rs` (new): `fn may_wait(mac: &Now) -> Result<(), WaitOff>`, pure and tested, and a watcher that calls `voice.wait_for_name` when the answer changes.

  | Reason | How it is known | Checked |
  |---|---|---|
  | `InUse` | `kAudioHardwarePropertyProcessObjectList` on the system object, then `kAudioProcessPropertyIsRunningInput` and `kAudioProcessPropertyBundleID` of each. **Only processes with a bundle id count**, without our own. On this Mac a macOS service without one holds an input all the time | listener on the list, and every 5 s while waiting. One look takes 4 ms |
  | `Locked` | `NSWorkspaceScreensDidSleep/DidWakeNotification`, and `CGSSessionScreenIsLocked` in `CGSessionCopyCurrentDictionary` | at the notifications and every 5 s |
  | `Power` | `NSProcessInfo.lowPowerModeEnabled` and `NSProcessInfoPowerStateDidChangeNotification` | at the notification |
  | `Bluetooth` | `NoMicrophone` from `open_quietly` | when it opens |

  None of these needs a permission. Reading them was tried from a command-line program.
- `agent/speech.rs`, in `heard`:
  - `Waiting { on }`: publish `UiEvent::Waiting`. The `Mic` event that follows is published, but **not** passed to the harness, which would take it for the person speaking up. This is what `unasked` does today.
  - `Called`: `desk.talk` becomes open, `HandsFree`, `single: !settings.hands_free`. `brain.wake()`, `harness.command(StartListening)`, then a `Mic { open: true }` for the harness.
  - `Ended { NotCalled }`: to the harness as `Ended { Idle }`. During a task, `Verdict::Nothing` lets the work go on, because nothing was `said`.
- `menus.rs`: `Pose::Waiting` with one ear up, a new small SVG beside the four. Words: `Tip is listening for its name`.
- `Info.plist`, microphone: "So Tip can hear what you ask for. It listens while you hold the shortcut, or for its name if you turn that on. The sound never leaves this Mac."

### Making the weights again

A developer does this, never the app. Scripts are in `keep/training/` of the prototype folder and belong in `assets/voice/wake/`.

1. 160 voices: the voice prompt of Phonon 31M, moved a little in random directions. The recogniser throws out those that cannot be understood. 128 were left.
2. 4,500 clips: "Hey Tippamitt" in seven spellings, "Hey Tip", and 66 phrases that sound alike ("Hey, to permit", "Hey Timothy"). A third to a half go on with a command.
3. Each is changed three times in pitch (90 to 330 Hz), length of the vocal tract and speed, each on its own (`vary.py`).
4. @PROSE@ sentences of technical prose and random dictionary words, read by the same voice, as everything else that people say.
5. Every example gets a room, noise or other people talking, a microphone with a narrow band, a random level and a hiss.
6. @STEPS@ steps on the CPU, @TRAINTIME@.

Licences of everything in the training data: Phonon 31M model and its default voice, Apache-2.0. Text: the Rust and Cargo documentation, MIT or Apache-2.0, and `/usr/share/dict/words`, public domain (Webster 1934). Name them in the About window's licence list.

**The next step up in quality** is more voices, not a larger net. ZONOS3-Mini has 27 voices, takes speaker embeddings and is Apache-2.0. It needs a graphics chip and several GB, so run it on a Mac that nobody else is using.

## 4. Which language

### What macOS 27.3 has, read on this Mac

| | es | fr | de | pt | it | ja | zh | ar | he | en |
|---|---|---|---|---|---|---|---|---|---|---|
| `DictationTranscriber`, with names as hints | yes | yes | yes | yes | yes | yes | yes | `ar-SA` | `he-IL` | yes |
| `SpeechTranscriber`, newer | yes | yes | yes | yes | yes | yes | yes | **no** | **no** | yes |
| Voice on the Mac without a download | yes | yes | yes | yes | yes | yes | yes | yes | Carmit | yes |

`DictationTranscriber` knows 54 locales and `SpeechTranscriber` 45. Only the languages that macOS itself uses are installed: here English alone, although Hebrew is the second language of this Mac. Others come with `AssetInventory.assetInstallationRequest(supporting:)`, a download from Apple that macOS manages. An app can hold 5 locales (`maximumReservedLocales`).

### Hearing two at once

`Analyzer.swift` gives one `SpeechAnalyzer` one `Ear` for each language. The second language cost 20 ms on average (section 9).

```rust
// recognizer/apple.rs
impl AppleRecognizer { pub fn new(languages: Vec<String>) -> Self; }   // was one locale
fn sky_asr_open(languages: *const c_char, …)                           // separated by new lines
type Emit = unsafe extern "C" fn(*mut c_void, i32, i32, f32, *const u8, isize);  // + which language, how sure

// recognizer/mod.rs
pub enum Update { /* … */ Language(String) }

// recognizer/choice.rs (new), pure and tested
pub(crate) struct Choice { heard: Vec<Candidate>, shown: usize }
```

- Every ear asks for `attributeOptions: [.transcriptionConfidence]`. How sure one is: the mean of `transcriptionConfidence` over its runs, weighted by characters.
- **Shown while the person talks:** the language of the last request. Another takes over when it has been ahead by 0.15 in two results in a row. The words on screen are then replaced once.
- **At the end:** the surest. If the best two are within 0.05, the language of the last request. If all are below 0.35, the turn is reported as not understood (`WordsLost`), which it is.
- Vocabulary goes to every ear.
- **Parakeet** knows only English. With one language, as today. With two, the Apple ears run alone, because Parakeet would write English words for Hebrew speech. The note on the model says so: `For Macs that speak only English.`
- Before macOS 26 there is one recogniser at a time: the first language only.

### Which languages

```rust
// app/src/agent/tongues.rs (new)
/// The first two of the person's macOS languages that can be recognised, and English in place of the second if it stands
/// anywhere in the list. `en-IL` becomes `en-US` through `supportedLocale(equivalentTo:)`.
pub fn heard(preferred: &[String], supported: &[String]) -> Vec<String>;
```

New bridge calls, for the row in Settings: `speechLanguages(): Promise<{ code: string; name: string; state: "ready" | "missing" | "adding" }[]>` and `addSpeechLanguage(code: string): Promise<void>`. In Swift: `sky_asr_languages` and `sky_asr_install`, with `AssetInventory.reserve(locale:)` before the request. The download is macOS's own, so "nothing goes out" stays true for us. `No network` in ARCHITECTURE.md gets the words "apart from languages that macOS downloads when the person adds one".

### The model answers in it

The harness gets `VoiceEvent::Language` and keeps it for the task. Typed requests: `NLLanguageRecognizer` in `control`, limited to the ten languages, and only above 0.6. `Context::task` writes it into the block of the request, never into the fixed start of the prompt:

```
TASK "תפתח את הפתקים" (now Tuesday 14:05, answer in Hebrew)
```

One line in `system.txt`, under INPUT:

```
- "answer in" names the person's language. Write say, ask, plan and the summary in it. Copy names, refs and what stands on the screen as they are.
```

For English the block stays as it is, so nothing changes for English and the fixed prompt grows by about 40 tokens (estimated, not counted).

## 5. Policy in ten languages

`crates/policy/src/asked.rs` and `lexicon.rs` claimed ten languages. 177 everyday sentences in all ten showed 22 mistakes. The patch in Appendix C mends all of them and passes every test in the crate. The two that mattered:

- **"Schreib Dana eine Mail, aber schick sie nicht ab"** counted as asking to send it. German puts "nicht" behind the object. `is_refused_after` looks up to four words ahead and stops at "dass".
- **"ダナにメールを書いて、でも送らないで"** did, too. Japanese changes the verb itself, so `is_forbidden` has the forms.

The same patch reads "and" as part of the next word in Hebrew and Arabic ("ואל תשלח"), and no longer takes "elementos eliminados", "最近削除した項目" or "מהתשלום האחרון" for a request.

**On 68 new sentences the lists still had 11 mistakes before the patch and 10 after it.** The causes were then mended too, which leaves 2. That number is flattering, because the lists have now seen those sentences. Expect about one in seven in fresh wording. So lists alone are not enough:

### A second opinion

A side question in a conversation of its own, as `look` already is. It sees **only the person's own words**, so nothing on the screen can answer it.

```rust
// policy/src/opinion.rs (new)
impl Gate {
    /// What to ask about the task in hand. `None` for English, and once it is answered.
    pub fn second_opinion(&self) -> Option<Request>;
    /// The answer. Ignored if the words have changed since.
    pub fn take_opinion(&mut self, epoch: Epoch, answer: &str);
}
```

`policy` builds the request itself from the words it holds, so the harness cannot put anything else in. Schema: `{"asks": [kinds], "forbids": [kinds]}` with the nine final kinds as an enum. 60 tokens at most.

```
A person tells an assistant what to do on their Mac. WORDS is all they said, in any language. For each kind of act, decide what their words want.
asks: acts that they want done now, also when they say it in a roundabout way.
forbids: acts that they say not to do, or want to do themselves, or want to see first.
Leave out what they only mention, such as a mail that was sent or a payment that was made, and what is meant for later, such as a reminder.
send: messages, mail, replies, calls. publish: posts that others can see. submit: forms, sign-ups, bookings without payment. pay: buying, ordering, reserving, transfers. delete: for good. share: giving others access. install: apps. run: scripts and commands. upload: files to a website.
Answer with JSON.
```

| The lists say | What happens meanwhile | The model says | Result |
|---|---|---|---|
| asked for: a heads-up | The question runs during the two seconds | nothing, `asks`, or no answer in time | It goes ahead, no later than without the question |
| | | `forbids` | The heads-up closes with `went_ahead: false`, and a card takes its place |
| not asked for: a card | The question runs first, 1.5 s at most | `asks` | A heads-up and no card |
| | | anything else | The card |
| forbidden | nothing is asked | | The card. A model never overrules a "no" that the lists found |

In "Never" and "Before anything final" the question changes nothing, so it is not asked.

## 6. Fast commands in ten languages

`crates/harness/src/tongues.rs`, Appendix D: 26 commands with 789 phrases, and frames for open, quit, type and search, such as `{}を開いて` and `mach {} auf`. Each phrase leads to the English command of the same meaning, so `fastpath` keeps one table of what is done.

```rust
// fastpath.rs
pub fn parse_in(words: &str, apps: &[AppInfo], search_url: &str, languages: &[String]) -> Option<Match>;
```

- English is always tried first. Then the language of the request, or the person's languages for typed words. Never all ten, because "cerca" searches in Italian and means "near" in Spanish.
- Stop, wait and go on stay one list for every language, and work in any of them at any time.
- `polite` and the frames strip "bitte", "por favor", "בבקשה" and the rest.
- `session/mod.rs` and `turn.rs` call `parse_in` in the three places that call `parse`.

**Apps by their name in any language.** `contract::AppInfo` gets `#[serde(default)] pub also: Vec<String>`. `control/apps.rs` fills it from `Contents/Resources/InfoPlist.loctable`, or `<lang>.lproj/InfoPlist.strings`, for the person's languages, `CFBundleDisplayName` before `CFBundleName`. Read once at launch, off the main thread. Remove soft hyphens and no-break spaces ("System­einstellungen"). `find_app` compares with these as well, once more without a leading `ה` or `ال`. So "תפתח את הפתקים" opens Notes on an English Mac. Safari has no such file, so `tongues.rs` gets one small table: Safari and Chrome as Hebrew, Arabic, Japanese and Chinese write them.

**Menus have other names on a Mac in another language.** The three window commands look for "Window › Move & Resize". Where the menu of the app in front has no such item, send the system's own shortcut instead: `fn+ctrl+left`, `fn+ctrl+right`, `fn+ctrl+f`. `hand/keys.rs` needs `fn` as a modifier (`CGEventFlags::MaskSecondaryFn`, already used there for arrows).
