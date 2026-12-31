use super::engine::Engine;
use super::*;
use crate::name::{NameTrial, Verdict};
use crate::{
    AudioInput, InputFormat, Leave, RATE, Recognizer, Speaker, Transcript, TurnModel, Update,
    Utterance, VoiceActivity,
};
use contract::voice::{EndedReason, VoiceFailure};
use std::sync::Mutex;

mod off;
mod own;

/// Everything the fakes share with a test.
#[derive(Default)]
struct World {
    // Microphone
    open: bool,
    opens: usize,
    unplugged: bool,
    forbidden: bool,
    moved: bool,
    stuck: bool,
    /// Opened for the name.
    quiet: bool,
    audio: Vec<f32>,
    // Recogniser
    is_loaded: bool,
    words: Vec<&'static str>,
    fed: Vec<f32>,
    utterances: usize,
    rests: usize,
    paused: usize,
    resumed: usize,
    /// Says what it heard after every pause, a little later.
    answers_pauses: bool,
    answer: Option<&'static str>,
    cancelled: usize,
    never_final: bool,
    /// Has heard something but does not say so yet.
    slow: bool,
    /// Shows words on the way and has none in the end.
    forgets: bool,
    /// Told before the words, one for each turn.
    languages: Vec<&'static str>,
    break_recognizer: bool,
    panic_on_feed: bool,
    vocabulary: Vec<String>,
    // The check of the name
    trials: usize,
    /// How much sound the trial was given.
    checked: usize,
    verdict: Option<Verdict>,
    // Loudspeaker
    talking: bool,
    said: Vec<String>,
    said_in: Vec<Option<String>>,
    fades: Vec<Duration>,
    echo: Vec<f32>,
    // Log
    events: Vec<VoiceEvent>,
}

type Shared = Arc<Mutex<World>>;

struct FakeInput(Shared);

impl AudioInput for FakeInput {
    fn open(&mut self, _: Leave) -> Result<InputFormat, VoiceError> {
        let mut w = self.0.lock().unwrap();
        if w.unplugged {
            return Err(VoiceError::NoMicrophone);
        }
        if w.forbidden {
            return Err(VoiceError::MicrophoneDenied);
        }
        w.open = true;
        w.quiet = false;
        w.opens += 1;
        w.moved = false;
        w.audio.clear();
        Ok(InputFormat {
            rate: RATE,
            channels: 1,
        })
    }
    fn open_quietly(&mut self, leave: Leave) -> Result<InputFormat, VoiceError> {
        let format = self.open(leave)?;
        self.0.lock().unwrap().quiet = true;
        Ok(format)
    }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let mut w = self.0.lock().unwrap();
        out.append(&mut w.audio);
        if w.unplugged {
            Err(VoiceError::DeviceLost)
        } else {
            Ok(())
        }
    }
    fn moved(&mut self) -> bool {
        self.0.lock().unwrap().moved
    }
    fn close(&mut self) -> Result<(), VoiceError> {
        let mut w = self.0.lock().unwrap();
        if w.stuck && w.open {
            return Err(VoiceError::StillOpen);
        }
        w.open = false;
        Ok(())
    }
    fn is_open(&self) -> bool {
        self.0.lock().unwrap().open
    }
}

struct FakeRecognizer(Shared);

impl Recognizer for FakeRecognizer {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        self.0.lock().unwrap().is_loaded = true;
        Ok(())
    }
    fn rest(&mut self) {
        self.0.lock().unwrap().rests += 1;
    }
    fn let_go(&mut self) {
        self.0.lock().unwrap().is_loaded = false;
    }
    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        let mut w = self.0.lock().unwrap();
        w.utterances += 1;
        w.vocabulary = vocabulary.to_vec();
        Ok(Box::new(FakeUtterance {
            world: self.0.clone(),
            words: w.words.clone(),
            voiced: 0,
            shown: 0,
            finished: false,
            done: false,
        }))
    }
}

/// Hears one word per 200 ms of loud audio, and commits all but the newest.
struct FakeUtterance {
    world: Shared,
    words: Vec<&'static str>,
    voiced: usize,
    shown: usize,
    finished: bool,
    done: bool,
}

impl Utterance for FakeUtterance {
    fn feed(&mut self, samples: &[f32]) {
        let mut w = self.world.lock().unwrap();
        if w.panic_on_feed {
            drop(w);
            panic!("recogniser crashed on purpose");
        }
        assert!(!self.finished, "audio after finish");
        w.fed.extend_from_slice(samples);
        self.voiced += samples.iter().filter(|s| s.abs() > 0.01).count();
    }
    fn paused(&mut self) {
        self.world.lock().unwrap().paused += 1;
    }
    fn resumed(&mut self) {
        self.world.lock().unwrap().resumed += 1;
    }
    fn answers_pauses(&self) -> bool {
        self.world.lock().unwrap().answers_pauses
    }
    fn finish(&mut self) {
        assert!(
            !self.world.lock().unwrap().open
                || self.words.is_empty()
                || self.shown > 0
                || self.voiced > 0
        );
        self.finished = true;
    }
    fn poll(&mut self) -> Option<Update> {
        let mut w = self.world.lock().unwrap();
        if w.break_recognizer {
            return Some(Update::Failed(VoiceError::Recognition("broken".into())));
        }
        if let Some(language) = w.languages.pop() {
            return Some(Update::Language(language.into()));
        }
        if let Some(answer) = w.answer.take() {
            return Some(Update::Heard(Transcript {
                committed: answer.into(),
                tentative: String::new(),
            }));
        }
        let known = (self.voiced / (RATE as usize / 5)).min(self.words.len());
        if known > self.shown && !w.slow {
            self.shown = known;
            let (last, rest) = self.words[..known].split_last()?;
            let committed: String = rest.iter().map(|w| format!("{w} ")).collect();
            return Some(Update::Heard(Transcript {
                committed,
                tentative: (*last).into(),
            }));
        }
        if self.finished && !self.done && !w.never_final {
            self.done = true;
            if w.forgets {
                return Some(Update::Done(String::new()));
            }
            return Some(Update::Done(self.words[..known].join(" ")));
        }
        None
    }
}

impl Drop for FakeUtterance {
    fn drop(&mut self) {
        if !self.done {
            self.world
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cancelled += 1;
        }
    }
}

struct FakeSpeaker(Shared);

impl Speaker for FakeSpeaker {
    fn warm_up(&mut self) {}
    fn set_language(&mut self, language: Option<&str>) {
        let mut w = self.0.lock().unwrap();
        w.said_in.push(language.map(String::from));
    }
    fn say(&mut self, text: &str) -> Result<(), VoiceError> {
        let mut w = self.0.lock().unwrap();
        w.said.push(text.into());
        w.talking = true;
        Ok(())
    }
    fn fade_out(&mut self, time: Duration) {
        let mut w = self.0.lock().unwrap();
        w.fades.push(time);
        w.talking = false;
    }
    fn talking(&self) -> bool {
        self.0.lock().unwrap().talking
    }
    fn pump(&mut self, _: Instant) -> Result<(), VoiceError> {
        Ok(())
    }
    fn played(&mut self, out: &mut Vec<f32>) {
        out.append(&mut self.0.lock().unwrap().echo);
    }
}

struct FakeCheck(Shared);
struct FakeTrial(Shared);

impl NameCheck for FakeCheck {
    fn begin(&mut self, heard: &[f32]) -> Result<Box<dyn NameTrial>, VoiceError> {
        let mut w = self.0.lock().unwrap();
        w.trials += 1;
        w.checked = heard.len();
        Ok(Box::new(FakeTrial(self.0.clone())))
    }
}

impl NameTrial for FakeTrial {
    fn feed(&mut self, samples: &[f32]) {
        self.0.lock().unwrap().checked += samples.len();
    }
    fn poll(&mut self) -> Verdict {
        self.0.lock().unwrap().verdict.unwrap_or(Verdict::Open)
    }
}

fn parts(world: &Shared) -> Parts {
    Parts {
        input: Box::new(FakeInput(world.clone())),
        recognizer: Box::new(FakeRecognizer(world.clone())),
        speaker: Box::new(FakeSpeaker(world.clone())),
        activity: Box::new(EnergyVad::new()),
        turn: Box::new(TextTurn),
    }
}

fn sink(world: &Shared) -> EventSink {
    let world = world.clone();
    Box::new(move |event| {
        world
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .events
            .push(event)
    })
}

/// Drives an engine with 10 ms steps of made-up time.
struct Rig {
    engine: Engine,
    world: Shared,
    meter: Arc<LevelMeter>,
    now: Instant,
    phase: usize,
}

const STEP: usize = RATE as usize / 100;

impl Rig {
    fn new(words: &[&'static str]) -> Self {
        Self::with(words, SessionConfig::default())
    }

    fn with(words: &[&'static str], config: SessionConfig) -> Self {
        let world = Shared::default();
        world.lock().unwrap().words = words.to_vec();
        Self::with_parts(parts(&world), world, config)
    }

    fn with_parts(parts: Parts, world: Shared, config: SessionConfig) -> Self {
        let meter = Arc::new(LevelMeter::default());
        let hearing = Hearing::new(true);
        let engine = Engine::new(parts, hearing, config, sink(&world), meter.clone());
        Self {
            engine,
            world,
            meter,
            now: Instant::now(),
            phase: 0,
        }
    }

    fn start(&mut self, mode: Mode) {
        self.engine.start(mode, self.now);
    }

    fn finish(&mut self) {
        self.engine.finish(self.now);
    }

    fn stop(&mut self) {
        self.engine.stop(self.now);
    }

    /// The worker sleeps until somebody wants something.
    fn is_idle(&self) -> bool {
        self.engine.pace(self.now).is_none()
    }

    /// Real sound, in pieces as the microphone delivers it.
    fn hear(&mut self, sound: &[f32]) {
        for piece in sound.chunks(STEP) {
            self.step(piece.to_vec());
        }
    }

    fn step(&mut self, audio: Vec<f32>) {
        {
            let mut w = self.world.lock().unwrap();
            if w.open {
                w.audio = audio;
            }
        }
        self.now += Duration::from_millis(10);
        self.engine.tick(self.now);
    }

    fn speak(&mut self, ms: usize) {
        for _ in 0..ms / 10 {
            let audio = voice(self.phase);
            self.phase += STEP;
            self.step(audio);
        }
    }

    fn quiet(&mut self, ms: usize) {
        for _ in 0..ms / 10 {
            self.step(vec![0.0002; STEP]);
        }
    }

    /// Time passes but the device delivers nothing.
    fn stall(&mut self, ms: usize) {
        for _ in 0..ms / 10 {
            self.step(Vec::new());
        }
    }

    fn set(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().unwrap());
    }

    fn get<T>(&self, read: impl FnOnce(&World) -> T) -> T {
        read(&self.world.lock().unwrap())
    }

    fn take_events(&self) -> Vec<VoiceEvent> {
        std::mem::take(&mut self.world.lock().unwrap().events)
    }

    fn is_open(&self) -> bool {
        self.get(|w| w.open)
    }
}

/// 10 ms that sounds enough like a voice for the energy detector.
fn voice(from: usize) -> Vec<f32> {
    (from..from + STEP)
        .map(|i| {
            let t = i as f32 / RATE as f32 * std::f32::consts::TAU;
            0.1 * (t * 180.0).sin() + 0.06 * (t * 540.0).sin() + 0.03 * (t * 1_900.0).sin()
        })
        .collect()
}

fn opened() -> VoiceEvent {
    VoiceEvent::Mic { open: true }
}
fn closed() -> VoiceEvent {
    VoiceEvent::Mic { open: false }
}
fn partial(committed: &str, tentative: &str) -> VoiceEvent {
    VoiceEvent::Partial {
        committed: committed.into(),
        tentative: tentative.into(),
    }
}
fn last(text: &str) -> VoiceEvent {
    VoiceEvent::Final { text: text.into() }
}
fn paused(text: &str) -> VoiceEvent {
    VoiceEvent::Paused { text: text.into() }
}
fn ended(reason: EndedReason) -> VoiceEvent {
    VoiceEvent::Ended { reason }
}
fn is_failure(event: &VoiceEvent) -> bool {
    matches!(event, VoiceEvent::Failed { .. })
}
fn failure(event: &VoiceEvent) -> VoiceFailure {
    match event {
        VoiceEvent::Failed { kind, .. } => *kind,
        other => panic!("expected a failure, got {other:?}"),
    }
}
/// The last event before the end, and why it ended.
fn last_words(events: &[VoiceEvent]) -> (&VoiceEvent, EndedReason) {
    match events {
        [.., before, VoiceEvent::Ended { reason }] => (before, *reason),
        other => panic!("listening did not end: {other:?}"),
    }
}

#[test]
fn push_to_talk_reports_partials_then_closes_then_the_final_text() {
    let mut rig = Rig::new(&["open", "Safari"]);
    rig.engine.set_vocabulary(vec!["Safari".into()]);
    rig.start(Mode::PushToTalk);
    rig.quiet(100);
    rig.speak(500);
    assert!(rig.meter.read().speaking && rig.meter.read().level > 0.5);
    // A long pause must not end the turn while the key is down.
    rig.quiet(3_000);
    assert!(rig.is_open());
    rig.finish();
    rig.quiet(300);
    assert_eq!(
        rig.take_events(),
        [
            opened(),
            partial("", "open"),
            partial("open ", "Safari"),
            paused("open Safari"),
            closed(),
            last("open Safari"),
            ended(EndedReason::Finished)
        ]
    );
    assert_eq!(rig.get(|w| w.vocabulary.clone()), ["Safari"]);
    assert_eq!(
        rig.meter.read(),
        contract::voice::Levels::default(),
        "a closed microphone shows no level"
    );
    assert!(rig.is_idle());
}

#[test]
fn the_end_of_the_last_word_is_kept_when_the_key_goes_up_early() {
    let mut rig = Rig::new(&["stop"]);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.finish();
    rig.speak(100);
    assert!(rig.is_open());
    rig.speak(100);
    assert!(!rig.is_open());
    assert_eq!(
        rig.get(|w| w.fed.len()),
        450 * STEP / 10,
        "300 ms plus the 150 ms tail"
    );
}

#[test]
fn pressing_again_quickly_keeps_the_first_turn() {
    let mut rig = Rig::new(&["first"]);
    rig.set(|w| w.never_final = true);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.finish();
    rig.quiet(200);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.take_events();
    rig.set(|w| w.never_final = false);
    rig.quiet(20);
    assert_eq!(
        rig.take_events(),
        [last("first"), partial("", "first")],
        "turns must not mix"
    );

    // Again, this time before the tail of the second turn is over.
    rig.finish();
    rig.start(Mode::PushToTalk);
    rig.quiet(20);
    assert_eq!(rig.take_events(), [closed(), opened(), last("first")]);
}

#[test]
fn silence_gets_an_answer_and_stop_gets_none() {
    let mut rig = Rig::new(&["hello"]);
    rig.start(Mode::PushToTalk);
    rig.quiet(500);
    rig.finish();
    rig.quiet(300);
    let events = rig.take_events();
    assert_eq!(events[..2], [opened(), closed()]);
    assert_eq!(events.len(), 4);
    assert_eq!(failure(&events[2]), VoiceFailure::NothingHeard);
    assert_eq!(events[3], ended(EndedReason::Finished));

    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.stop();
    rig.quiet(500);
    assert_eq!(
        rig.take_events(),
        [
            opened(),
            partial("", "hello"),
            closed(),
            ended(EndedReason::Stopped)
        ]
    );
    assert_eq!(rig.get(|w| w.cancelled), 1);
}

#[test]
fn hands_free_finds_turns_and_keeps_their_beginning() {
    let mut rig = Rig::new(&["open", "Safari"]);
    rig.start(Mode::HandsFree);
    rig.quiet(2_000);
    assert_eq!(
        rig.get(|w| w.utterances),
        0,
        "silence must not reach the recogniser"
    );
    rig.speak(600);
    // "Safari" sounds finished, so 0.9 s of silence is enough.
    rig.quiet(1_000);
    assert_eq!(
        rig.take_events(),
        [
            opened(),
            partial("", "open"),
            partial("open ", "Safari"),
            paused("open Safari"),
            last("open Safari")
        ]
    );
    assert!(rig.is_open());
    assert_eq!(rig.get(|w| w.paused), 1);
    let voiced = rig.get(|w| w.fed.iter().filter(|s| s.abs() > 0.01).count());
    assert!(
        voiced as f32 > 0.85 * 600.0 * STEP as f32 / 10.0,
        "the first syllable was lost: {voiced}"
    );
    assert!(
        rig.get(|w| w.fed[..6_000].iter().all(|s| s.abs() < 0.01)),
        "the pre-roll is missing"
    );

    rig.speak(300);
    rig.finish();
    rig.quiet(200);
    assert_eq!(
        rig.take_events(),
        [
            partial("", "open"),
            closed(),
            last("open"),
            ended(EndedReason::Finished)
        ]
    );
}

#[test]
fn an_open_sentence_gets_more_time_and_then_is_forced_to_end() {
    let mut rig = Rig::new(&["send", "this", "to"]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.speak(700);
    rig.quiet(2_300);
    assert!(
        !rig.take_events()
            .iter()
            .any(|e| matches!(e, VoiceEvent::Final { .. })),
        "cut off in the middle of a thought"
    );
    rig.quiet(500);
    assert_eq!(rig.take_events(), [last("send this to")]);
}

#[test]
fn a_resumed_turn_stays_one_turn() {
    let mut rig = Rig::new(&["send", "it", "to", "Alex"]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.speak(420);
    rig.quiet(600);
    rig.speak(500);
    rig.quiet(1_000);
    let events = rig.take_events();
    let finals: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, VoiceEvent::Final { .. }))
        .collect();
    assert_eq!(finals, [&last("send it to Alex")]);
    assert_eq!(rig.get(|w| w.utterances), 1);
}

#[test]
fn pauses_are_reported_with_the_newest_text_and_withdrawn_when_speech_goes_on() {
    for mode in [Mode::PushToTalk, Mode::HandsFree] {
        let mut rig = Rig::new(&["send", "it", "to", "Alex"]);
        rig.start(mode);
        rig.quiet(300);
        rig.speak(420);
        rig.quiet(400);
        rig.speak(500);
        rig.quiet(400);
        rig.finish();
        rig.quiet(300);
        let events: Vec<_> = rig
            .take_events()
            .into_iter()
            .filter(|e| !matches!(e, VoiceEvent::Partial { .. } | VoiceEvent::Mic { .. }))
            .collect();
        assert_eq!(
            events,
            [
                paused("send it"),
                VoiceEvent::Resumed,
                paused("send it to Alex"),
                last("send it to Alex"),
                ended(EndedReason::Finished)
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn a_pause_waits_for_words_and_follows_a_slow_recogniser() {
    let mut rig = Rig::new(&["open", "Safari"]);
    rig.set(|w| w.slow = true);
    rig.start(Mode::PushToTalk);
    rig.quiet(500);
    assert_eq!(rig.take_events(), [opened()], "silence is not a pause");
    rig.speak(500);
    rig.quiet(500);
    assert_eq!(rig.take_events(), [], "nothing to think about yet");
    rig.set(|w| w.slow = false);
    rig.quiet(10);
    assert_eq!(
        rig.take_events(),
        [partial("open ", "Safari"), paused("open Safari")]
    );
    rig.quiet(500);
    assert_eq!(rig.take_events(), [], "the same words are sent once");
}

#[test]
fn the_end_is_reported_only_when_nothing_is_owed_and_a_new_start_replaces_it() {
    let mut rig = Rig::new(&["first"]);
    rig.set(|w| w.never_final = true);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.finish();
    rig.quiet(1_000);
    assert!(
        !rig.take_events()
            .iter()
            .any(|e| matches!(e, VoiceEvent::Ended { .. })),
        "the final words are still to come"
    );
    rig.start(Mode::PushToTalk);
    rig.set(|w| w.never_final = false);
    rig.quiet(100);
    assert_eq!(rig.take_events(), [opened(), last("first")]);
    rig.stop();
    assert_eq!(rig.take_events(), [closed(), ended(EndedReason::Stopped)]);
    rig.stop();
    assert_eq!(rig.take_events(), [], "there was nothing left to end");
}

#[test]
fn words_that_come_to_nothing_count_as_lost() {
    let mut rig = Rig::new(&["hello"]);
    rig.set(|w| w.forgets = true);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.finish();
    rig.quiet(300);
    let events = rig.take_events();
    assert_eq!(failure(last_words(&events).0), VoiceFailure::WordsLost);
}

#[test]
fn the_interface_learns_when_the_app_talks() {
    let mut rig = Rig::new(&[]);
    rig.engine.say("Done.", None);
    rig.quiet(20);
    assert_eq!(rig.take_events(), [VoiceEvent::Talking { on: true }]);
    rig.set(|w| w.talking = false);
    assert!(!rig.is_idle(), "the end is still to be reported");
    rig.quiet(20);
    assert_eq!(rig.take_events(), [VoiceEvent::Talking { on: false }]);
    assert!(rig.is_idle());
}

#[test]
fn a_missing_permission_is_told_apart_from_silence() {
    let mut rig = Rig::new(&[]);
    rig.set(|w| w.forbidden = true);
    rig.start(Mode::PushToTalk);
    let events = rig.take_events();
    assert_eq!(
        failure(&events[0]),
        VoiceFailure::MicrophoneAccess,
        "{events:?}"
    );
}

/// The shortcut opens the hands-free microphone at once, and is found to be held only a moment later.
#[test]
fn a_held_key_makes_one_turn_of_everything_whatever_the_pauses() {
    for spoken_before in [200, 0] {
        let mut rig = Rig::new(&["delete the first", "but not the second"]);
        rig.start(Mode::HandsFree);
        rig.speak(spoken_before);
        rig.quiet(100);
        rig.engine.hold(rig.now);
        rig.speak(400);
        rig.quiet(6_000);
        rig.speak(400);
        let events = rig.take_events();
        let is_final = |e: &VoiceEvent| matches!(e, VoiceEvent::Final { .. });
        assert!(!events.iter().any(is_final), "{events:?}");
        assert_eq!(rig.get(|w| w.utterances), 1);
        rig.engine.finish(rig.now);
        rig.quiet(500);
        let events = rig.take_events();
        let ends = events.iter().filter(|e| is_final(e)).count();
        assert_eq!(ends, 1, "{events:?}");
        assert!(!rig.get(|w| w.open), "the microphone closes with the key");
    }
}

#[test]
fn holding_changes_nothing_without_an_open_microphone_or_after_the_key_is_up() {
    let mut rig = Rig::new(&["yes"]);
    rig.engine.hold(rig.now);
    assert!(!rig.get(|w| w.open));
    rig.start(Mode::HandsFree);
    rig.speak(400);
    rig.engine.finish(rig.now);
    rig.engine.hold(rig.now);
    rig.quiet(500);
    assert_eq!(rig.get(|w| w.utterances), 1);
    assert!(!rig.get(|w| w.open));
}

#[test]
fn a_noise_without_words_says_nothing() {
    let mut rig = Rig::new(&[]);
    rig.start(Mode::HandsFree);
    rig.speak(300);
    rig.quiet(2_000);
    assert_eq!(rig.take_events(), [opened()]);
}

#[test]
fn speaking_over_the_app_starts_a_turn_and_leaves_it_to_others_to_silence_it() {
    let mut rig = Rig::new(&["wait", "stop"]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.engine.say("Here is a long answer.", None);
    rig.quiet(500);
    rig.speak(120);
    rig.quiet(300);
    assert_eq!(rig.get(|w| w.utterances), 0, "a cough is no turn");

    rig.take_events();
    rig.speak(500);
    // It may be a television. What the words mean is not for this crate to say.
    assert!(rig.get(|w| w.talking && w.fades.is_empty()));
    rig.engine.hush();
    assert_eq!(rig.get(|w| w.fades.clone()), [Duration::from_millis(30)]);
    rig.engine.say("Talking over the person.", None);
    assert_eq!(rig.get(|w| w.said.len()), 1);
    rig.quiet(1_000);
    let events = rig.take_events();
    assert_eq!(
        events.last(),
        Some(&last("wait stop")),
        "the words that interrupted belong to the turn"
    );
}

#[test]
fn the_apps_own_voice_is_not_an_interruption() {
    let mut rig = Rig::new(&["ghost"]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.engine.say("A long answer.", None);
    // Speech-like bursts from the loudspeaker reach the microphone 40 ms later and quieter.
    let mut seed = 1_u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let mut smooth = 0.0;
    let mut line = std::collections::VecDeque::from(vec![0.0; 4 * STEP]);
    for step in 0..800 {
        let loud = if step % 40 < 28 { 0.4 } else { 0.0 };
        let block: Vec<f32> = (0..STEP)
            .map(|_| {
                smooth += 0.4 * (noise() - smooth);
                loud * smooth
            })
            .collect();
        line.extend(&block);
        let heard: Vec<f32> = line.drain(..STEP).map(|s| 0.2 * s + 0.0002).collect();
        rig.set(|w| w.echo = block);
        rig.step(heard);
    }
    assert_eq!(rig.get(|w| w.utterances), 0, "the app heard itself");
    // The person can still be heard over it.
    for _ in 0..80 {
        let block: Vec<f32> = (0..STEP).map(|_| 0.05 * noise()).collect();
        line.extend(&block);
        let person = voice(rig.phase);
        rig.phase += STEP;
        let heard = line
            .drain(..STEP)
            .zip(person)
            .map(|(s, p)| 0.2 * s + p)
            .collect();
        rig.set(|w| w.echo = block);
        rig.step(heard);
    }
    assert_eq!(rig.get(|w| w.utterances), 1);
}

/// A television next door, once the person has said something.
#[test]
fn others_who_talk_all_the_time_are_left_out_and_the_person_is_not() {
    let mut rig = Rig::new(&["one", "two", "three"]);
    rig.start(Mode::HandsFree);
    rig.speak(700);
    rig.quiet(2_000);
    assert_eq!(rig.get(|w| w.utterances), 1);
    let far = |rig: &mut Rig, times: usize| {
        for _ in 0..times {
            let sound: Vec<f32> = voice(rig.phase).iter().map(|s| 0.25 * s).collect();
            rig.phase += STEP;
            rig.step(sound);
        }
    };
    far(&mut rig, 1_200);
    let before = rig.get(|w| w.utterances);
    assert_eq!(before, 2, "for the first seconds nobody can tell");
    rig.take_events();
    rig.set(|w| w.fed.clear());
    rig.speak(300);
    far(&mut rig, 150);
    assert_eq!(rig.get(|w| w.utterances), before + 1);
    let events = rig.take_events();
    assert!(
        matches!(events.last(), Some(VoiceEvent::Final { .. })),
        "their pause is a pause although the others go on: {events:?}"
    );
    let fed = rig.get(|w| w.fed.len());
    assert!(fed < RATE as usize * 2, "little of the others: {fed}");
}

/// A second person at the other end of the room, who presses the shortcut on the keyboard.
#[test]
fn whoever_presses_is_heard_from_anywhere_although_the_microphone_was_open() {
    let mut rig = Rig::new(&["one", "two", "three", "four"]);
    rig.start(Mode::HandsFree);
    rig.speak(700);
    rig.quiet(2_000);
    let far = |rig: &mut Rig, times: usize| {
        for _ in 0..times {
            let sound: Vec<f32> = voice(rig.phase).iter().map(|s| 0.25 * s).collect();
            rig.phase += STEP;
            rig.step(sound);
        }
    };
    far(&mut rig, 1_200);
    rig.quiet(2_000);
    let before = rig.get(|w| w.utterances);
    far(&mut rig, 100);
    assert_eq!(rig.get(|w| w.utterances), before, "somebody else");
    rig.quiet(1_000);
    rig.start(Mode::HandsFree);
    far(&mut rig, 100);
    rig.quiet(2_000);
    assert_eq!(rig.get(|w| w.utterances), before + 1);
}

/// Nobody has asked for it, so nobody has to say it again.
#[test]
fn endless_talk_in_the_room_is_no_request_that_was_too_long() {
    let mut config = SessionConfig::default();
    config.endpoint.longest = Duration::from_secs(4);
    let mut rig = Rig::with(&["on", "and", "on"], config);
    rig.engine.join(Mode::HandsFree, rig.now);
    rig.speak(10_000);
    assert!(rig.is_open());
    let events = rig.take_events();
    assert!(!events.iter().any(is_failure), "{events:?}");
    assert!(rig.get(|w| w.utterances) >= 2);
    // He does not wait for the end of it either.
    rig.engine.say("Sending to Sam.", None);
    assert_eq!(rig.get(|w| w.said.len()), 1);
}

#[test]
fn pressing_the_key_silences_the_app_at_once() {
    let mut rig = Rig::new(&["hi"]);
    rig.engine.say("Blah blah.", None);
    rig.start(Mode::PushToTalk);
    assert_eq!(rig.get(|w| w.fades.len()), 1);
    assert_eq!(rig.take_events(), [opened()], "a key press is not speech");
}

#[test]
fn the_microphone_closes_when_nobody_speaks() {
    let config = SessionConfig {
        idle_limit: Duration::from_secs(5),
        ..SessionConfig::default()
    };
    let mut rig = Rig::with(&["hello"], config.clone());
    rig.start(Mode::HandsFree);
    rig.quiet(4_000);
    rig.speak(300);
    rig.quiet(4_500);
    assert!(rig.is_open(), "speech restarts the limit");
    rig.engine.say("Still talking.", None);
    rig.quiet(6_000);
    assert!(rig.is_open(), "the app is still talking");
    rig.set(|w| w.talking = false);
    rig.quiet(5_100);
    assert!(!rig.is_open());
    assert_eq!(
        last_words(&rig.take_events()),
        (&closed(), EndedReason::Idle)
    );

    let mut held = Rig::with(&["hello"], config);
    held.start(Mode::PushToTalk);
    held.quiet(5_100);
    assert!(!held.is_open());
    let events = held.take_events();
    assert_eq!(events[1], closed(), "{events:?}");
    assert_eq!(failure(&events[2]), VoiceFailure::NothingHeard);
    assert_eq!(events[3..], [ended(EndedReason::Idle)]);
}

/// They press after a long silence, and need a moment to find the words.
#[test]
fn a_press_on_an_open_microphone_leaves_the_whole_time_to_begin() {
    let mut rig = Rig::new(&["hello"]);
    rig.start(Mode::HandsFree);
    rig.quiet(29_000);
    rig.start(Mode::HandsFree);
    rig.quiet(29_000);
    assert!(rig.is_open());
    assert_eq!(rig.take_events(), [opened()]);
    rig.quiet(1_100);
    assert_eq!(rig.take_events(), [closed(), ended(EndedReason::Idle)]);
}

#[test]
fn a_key_that_never_comes_up_cannot_record_for_ever() {
    let mut config = SessionConfig::default();
    config.endpoint.longest = Duration::from_secs(4);
    let mut rig = Rig::with(&["hello"], config);
    rig.start(Mode::PushToTalk);
    rig.speak(500);
    rig.quiet(3_600);
    assert!(!rig.is_open());
    assert_eq!(
        last_words(&rig.take_events()),
        (&last("hello"), EndedReason::Finished)
    );
}

#[test]
fn a_request_cut_off_by_the_time_limit_is_never_reported_as_whole() {
    for mode in [Mode::PushToTalk, Mode::HandsFree] {
        let mut config = SessionConfig::default();
        config.endpoint.longest = Duration::from_secs(4);
        let mut rig = Rig::with(&["delete", "everything"], config);
        rig.start(mode);
        // The person goes on: "... except the invoices".
        rig.speak(6_000);
        rig.quiet(2_000);
        let events = rig.take_events();
        let (before, reason) = last_words(&events);
        assert_eq!(failure(before), VoiceFailure::TooLong, "{mode:?}");
        assert_eq!(reason, EndedReason::Failed);
        assert!(
            !events.iter().any(|e| matches!(e, VoiceEvent::Final { .. })),
            "{mode:?}: {events:?}"
        );
        assert!(!rig.is_open());
    }
}

#[test]
fn losing_the_device_while_speaking_never_yields_half_a_request() {
    let mut rig = Rig::new(&["delete", "nothing"]);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.set(|w| w.unplugged = true);
    rig.quiet(500);
    let events = rig.take_events();
    assert_eq!(events[..3], [opened(), partial("", "delete"), closed()]);
    assert_eq!(failure(&events[3]), VoiceFailure::WordsLost);
    assert_eq!(events[4..], [ended(EndedReason::Failed)]);
    assert!(!rig.is_open() && rig.is_idle());

    // Hands-free goes on with whatever microphone is there next.
    rig.set(|w| w.unplugged = false);
    rig.start(Mode::HandsFree);
    rig.quiet(2_000);
    rig.speak(300);
    rig.take_events();
    // Delivers nothing for 3 s, as some devices do instead of reporting an error.
    rig.stall(3_010);
    let events = rig.take_events();
    assert!(
        events[0] == closed() && is_failure(&events[1]) && events[2] == opened(),
        "{events:?}"
    );
    rig.speak(500);
    rig.quiet(1_000);
    assert_eq!(rig.take_events().last(), Some(&last("delete nothing")));
}

#[test]
fn losing_the_device_as_the_key_goes_up_is_still_a_loss() {
    for mode in [Mode::PushToTalk, Mode::HandsFree] {
        let mut rig = Rig::new(&["delete", "nothing"]);
        rig.start(mode);
        rig.speak(300);
        rig.finish();
        rig.set(|w| w.unplugged = true);
        rig.quiet(300);
        let events = rig.take_events();
        let (before, _) = last_words(&events);
        assert_eq!(failure(before), VoiceFailure::WordsLost, "{events:?}");
        assert!(!events.iter().any(|e| matches!(e, VoiceEvent::Final { .. })));
        assert_eq!(
            rig.get(|w| w.opens),
            1,
            "the person was done, so it stays closed"
        );

        let mut stalled = Rig::new(&["delete", "nothing"]);
        stalled.start(mode);
        stalled.speak(300);
        stalled.stall(1_000);
        stalled.finish();
        stalled.stall(200);
        let events = stalled.take_events();
        assert_eq!(failure(last_words(&events).0), VoiceFailure::WordsLost);
        assert!(!stalled.is_open());
    }
}

/// The headset that is pulled off was close to the mouth, and the Mac is not.
#[test]
fn how_loud_somebody_was_at_a_lost_microphone_says_nothing_about_the_next_one() {
    let mut rig = Rig::new(&["one", "two", "three"]);
    rig.start(Mode::HandsFree);
    rig.speak(700);
    rig.quiet(2_000);
    rig.speak(300);
    rig.stall(3_010);
    assert_eq!(rig.get(|w| w.opens), 2);
    rig.take_events();
    rig.set(|w| w.fed.clear());
    // Six seconds of short words.
    for _ in 0..15 {
        for _ in 0..30 {
            let sound: Vec<f32> = voice(rig.phase).iter().map(|s| 0.25 * s).collect();
            rig.phase += STEP;
            rig.step(sound);
        }
        rig.quiet(100);
    }
    let events = rig.take_events();
    assert!(
        !events.iter().any(|e| matches!(e, VoiceEvent::Final { .. })),
        "in the middle of it: {events:?}"
    );
    rig.quiet(2_000);
    assert_eq!(rig.take_events().last(), Some(&last("one two three")));
    let fed = rig.get(|w| w.fed.len());
    assert!(fed >= RATE as usize * 5, "{fed}");
}

/// The worker looks at the clock before it opens the microphone and again afterwards.
#[test]
fn a_microphone_that_takes_long_to_open_is_opened_once() {
    let mut rig = Rig::new(&["hello"]);
    rig.start(Mode::HandsFree);
    rig.now += Duration::from_secs(4);
    rig.step(Vec::new());
    rig.speak(300);
    rig.quiet(2_000);
    assert_eq!(rig.get(|w| w.opens), 1);
    assert_eq!(rig.take_events().last(), Some(&last("hello")));
    rig.stall(3_100);
    assert_eq!(rig.get(|w| w.opens), 2, "it still counts as lost later on");
}

#[test]
fn switching_devices_waits_for_a_quiet_moment() {
    let mut rig = Rig::new(&["open", "Safari"]);
    rig.start(Mode::HandsFree);
    rig.quiet(1_500);
    rig.speak(200);
    rig.set(|w| w.moved = true);
    rig.speak(300);
    assert_eq!(rig.get(|w| w.opens), 1);
    rig.quiet(1_000);
    assert_eq!(rig.get(|w| w.opens), 2);
    let events = rig.take_events();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, VoiceEvent::Mic { .. }))
            .count(),
        3,
        "{events:?}"
    );
    assert!(
        events.contains(&last("open Safari")),
        "no words were lost: {events:?}"
    );
}

#[test]
fn a_flapping_device_ends_the_session() {
    let mut rig = Rig::new(&[]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.set(|w| w.moved = true);
    rig.quiet(100);
    assert!(!rig.is_open());
    let events = rig.take_events();
    let (before, reason) = last_words(&events);
    assert_eq!(
        failure(before),
        VoiceFailure::Microphone,
        "nothing was said"
    );
    assert_eq!(reason, EndedReason::Failed);
}

#[test]
fn a_microphone_that_does_not_close_is_shown_as_open() {
    let mut rig = Rig::new(&["hello"]);
    rig.start(Mode::PushToTalk);
    rig.quiet(100);
    rig.set(|w| w.stuck = true);
    rig.stop();
    let events = rig.take_events();
    assert!(
        events[0] == opened() && is_failure(&events[1]) && events.len() == 2,
        "{events:?}"
    );
    assert!(!rig.is_idle(), "it has to keep checking");
    rig.set(|w| w.open = false);
    rig.quiet(10);
    assert_eq!(
        rig.take_events(),
        [closed(), ended(EndedReason::Stopped)],
        "it is not over while the microphone is open"
    );
    assert!(rig.is_idle());
}

#[test]
fn every_failure_closes_the_microphone() {
    let mut broken = Rig::new(&["hello"]);
    broken.start(Mode::PushToTalk);
    broken.speak(100);
    broken.set(|w| w.break_recognizer = true);
    broken.quiet(10);
    assert!(!broken.is_open());
    let events = broken.take_events();
    assert!(is_failure(last_words(&events).0));

    let mut missing = Rig::new(&[]);
    missing.set(|w| w.unplugged = true);
    missing.start(Mode::HandsFree);
    let events = missing.take_events();
    assert!(
        events.len() == 2 && last_words(&events).1 == EndedReason::Failed,
        "never claim it was open: {events:?}"
    );

    let mut slow = Rig::new(&["hello"]);
    slow.set(|w| w.never_final = true);
    slow.start(Mode::PushToTalk);
    slow.speak(300);
    slow.finish();
    slow.quiet(5_500);
    let events = slow.take_events();
    let (before, reason) = last_words(&events);
    assert_eq!(failure(before), VoiceFailure::WordsLost);
    assert_eq!(reason, EndedReason::Finished);
    assert!(
        !events.iter().any(|e| matches!(e, VoiceEvent::Final { .. })),
        "a guess must not be reported as final"
    );
    assert!(slow.is_idle());
}

fn wait_for(world: &Shared, ready: impl Fn(&World) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready(&world.lock().unwrap_or_else(|e| e.into_inner())) {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn dropping_the_session_closes_the_microphone_first() {
    let world = Shared::default();
    let session = VoiceSession::spawn(
        parts(&world),
        Hearing::new(true),
        SessionConfig::default(),
        sink(&world),
    )
    .unwrap();
    session.start(Mode::HandsFree).unwrap();
    wait_for(&world, |w| w.open);
    drop(session);
    let w = world.lock().unwrap();
    assert!(!w.open);
    assert_eq!(w.events, [opened(), closed(), ended(EndedReason::Stopped)]);
}

#[test]
fn a_crash_closes_the_microphone_and_is_reported() {
    let world = Shared::default();
    let session = VoiceSession::spawn(
        parts(&world),
        Hearing::new(true),
        SessionConfig::default(),
        sink(&world),
    )
    .unwrap();
    session.start(Mode::PushToTalk).unwrap();
    wait_for(&world, |w| w.open);
    {
        let mut w = world.lock().unwrap();
        w.panic_on_feed = true;
        w.audio = vec![0.0; 2_000];
    }
    wait_for(&world, |w| w.events.len() == 4);
    let events = world
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .events
        .clone();
    assert_eq!(events[1], closed(), "{events:?}");
    assert_eq!(failure(&events[2]), VoiceFailure::Internal);
    assert_eq!(events[3], ended(EndedReason::Failed));
    wait_for(&world, |_| session.stop() == Err(VoiceError::Stopped));
}

#[test]
fn speech_that_was_not_understood_is_not_taken_for_silence() {
    let mut rig = Rig::new(&[]);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.finish();
    rig.quiet(300);
    let events = rig.take_events();
    assert_eq!(
        failure(last_words(&events).0),
        VoiceFailure::WordsLost,
        "a task must not go on after an unheard \"stop\""
    );
}

#[test]
fn a_pause_is_reported_with_the_text_read_for_it() {
    let mut rig = Rig::new(&["open", "Safari"]);
    rig.set(|w| w.answers_pauses = true);
    rig.start(Mode::HandsFree);
    rig.speak(500);
    rig.quiet(300);
    let told = |events: &[VoiceEvent]| -> Vec<VoiceEvent> {
        let mut events = events.to_vec();
        events.retain(|e| matches!(e, VoiceEvent::Paused { .. } | VoiceEvent::Resumed));
        events
    };
    assert_eq!(
        told(&rig.take_events()),
        [],
        "the older text may lack the last words"
    );
    rig.set(|w| w.answer = Some("open Safari now"));
    rig.quiet(20);
    assert_eq!(told(&rig.take_events()), [paused("open Safari now")]);

    // The same text again is an answer too.
    rig.speak(300);
    rig.quiet(300);
    rig.set(|w| w.answer = Some("open Safari now"));
    rig.quiet(20);
    assert_eq!(
        told(&rig.take_events()),
        [VoiceEvent::Resumed, paused("open Safari now")]
    );
    assert_eq!(rig.get(|w| (w.paused, w.resumed)), (2, 1));
}

/// Certain that nobody ever spoke.
struct Deaf;

impl VoiceActivity for Deaf {
    fn probability(&mut self, _: &[f32]) -> f32 {
        0.0
    }
    fn reset(&mut self) {}
    fn heard_nobody(&self) -> bool {
        true
    }
}

#[test]
fn words_made_up_from_a_noise_are_not_reported() {
    let world = Shared::default();
    world.lock().unwrap().words = vec!["yes"];
    let parts = Parts {
        activity: Box::new(Deaf),
        ..parts(&world)
    };
    let mut rig = Rig::with_parts(parts, world, SessionConfig::default());
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.finish();
    rig.quiet(300);
    let events = rig.take_events();
    assert_eq!(failure(last_words(&events).0), VoiceFailure::NothingHeard);
    assert!(!events.iter().any(|e| matches!(e, VoiceEvent::Final { .. })));
}

/// Is told about pauses, and never finds a turn finished.
struct Undecided(Arc<Mutex<Vec<bool>>>);

impl TurnModel for Undecided {
    fn pause(&mut self, paused: bool) {
        self.0.lock().unwrap().push(paused);
    }
    fn finished(&mut self, _: &str) -> f32 {
        0.0
    }
}

#[test]
fn the_turn_model_hears_about_pauses() {
    let told = Arc::new(Mutex::new(Vec::new()));
    let world = Shared::default();
    let parts = Parts {
        turn: Box::new(Undecided(told.clone())),
        ..parts(&world)
    };
    let mut rig = Rig::with_parts(parts, world, SessionConfig::default());
    rig.start(Mode::HandsFree);
    rig.speak(300);
    rig.quiet(400);
    rig.speak(300);
    rig.quiet(1_200);
    assert_eq!(*told.lock().unwrap(), [true, false, true]);
    assert!(rig.get(|w| {
        w.events
            .iter()
            .all(|e| !matches!(e, VoiceEvent::Final { .. }))
    }));
}

#[cfg(feature = "parakeet")]
#[test]
fn new_stages_take_over_between_two_turns() {
    use crate::session::Part;
    let mut rig = Rig::new(&["one"]);
    let other = Shared::default();
    other.lock().unwrap().words = vec!["two"];
    let told = Arc::new(Mutex::new(Vec::new()));
    rig.start(Mode::HandsFree);
    rig.speak(300);
    let recognizer = Box::new(FakeRecognizer(other.clone()));
    rig.engine.adopt(Part::Recognizer(recognizer));
    let model = Box::new(Undecided(told.clone()));
    rig.engine.adopt(Part::Turn(model));
    rig.speak(200);
    rig.quiet(1_000);
    let finals = |rig: &Rig| -> Vec<VoiceEvent> {
        let mut events = rig.take_events();
        events.retain(|e| matches!(e, VoiceEvent::Final { .. }));
        events
    };
    assert_eq!(finals(&rig), [last("one")]);
    assert!(
        told.lock().unwrap().is_empty(),
        "it never heard the first turn"
    );

    rig.speak(300);
    rig.quiet(1_000);
    assert_eq!(finals(&rig), [], "the new model does not find it finished");
    rig.quiet(1_700);
    assert_eq!(finals(&rig), [last("two")]);
    assert_eq!(*told.lock().unwrap(), [true]);
    assert_eq!(rig.get(|w| (w.utterances, w.opens)), (1, 1));
    assert_eq!(other.lock().unwrap().utterances, 1);
}

#[test]
fn the_language_is_told_before_the_words_and_only_when_it_changes() {
    let mut rig = Rig::new(&["תפתח", "פתקים"]);
    rig.set(|w| w.languages = vec!["he-IL", "he-IL", "en-US"]);
    rig.start(Mode::PushToTalk);
    rig.speak(500);
    rig.finish();
    rig.quiet(300);
    let told: Vec<_> = rig
        .take_events()
        .into_iter()
        .filter(|e| !matches!(e, VoiceEvent::Mic { .. } | VoiceEvent::Paused { .. }))
        .collect();
    let language = |code: &str| VoiceEvent::Language { code: code.into() };
    assert_eq!(
        told,
        [
            language("en-US"),
            language("he-IL"),
            partial("", "תפתח"),
            partial("תפתח ", "פתקים"),
            last("תפתח פתקים"),
            ended(EndedReason::Finished)
        ]
    );
}

#[test]
fn an_answer_is_said_in_its_language() {
    let mut rig = Rig::new(&[]);
    rig.engine.say("סיימתי.", Some("he-IL"));
    rig.engine.say("Done.", None);
    assert_eq!(rig.get(|w| w.said_in.clone()), [Some("he-IL".into()), None]);
}

// Waiting for the name. The detector is the real one, and hears a real recording.

/// Where "Hey Tippamitt" ends in the recording, and where the command behind it ends.
const NAME_END: f32 = 12.0;

/// The last seconds of the recording: a little prose, the name and a command.
fn called_for() -> Vec<f32> {
    let bytes = include_bytes!("../../tests/data/hey-tippamitt.wav");
    let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
    let (samples, _) = bytes[data..].as_chunks::<2>();
    samples
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
        .collect()
}

fn at(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

fn waits(on: bool) -> VoiceEvent {
    VoiceEvent::NameWatch { on }
}

impl Rig {
    fn wait_for_name(&mut self) {
        let check = Box::new(FakeCheck(self.world.clone()));
        self.engine.wait_for_name(Some(check));
        self.quiet(10);
        assert_eq!(self.take_events(), [waits(true), opened()]);
        assert!(self.get(|w| w.quiet));
    }

    /// Plays the recording up to `seconds` after the name.
    fn call(&mut self, seconds: f32) -> Vec<f32> {
        let mut sound = called_for();
        let rest = sound.split_off(at(NAME_END + seconds));
        self.hear(&sound);
        rest
    }
}

/// The end of the name in the sound that a trial began with, when it ended just now.
fn named(rig: &Rig, ago: f32) -> Option<Verdict> {
    let end = rig.get(|w| w.checked) as f32 / RATE as f32 - ago;
    Some(Verdict::Name { end })
}

#[test]
fn the_name_opens_the_hollow_and_one_breath_is_enough() {
    let mut rig = Rig::new(&["empty", "the", "trash"]);
    rig.wait_for_name();
    let rest = rig.call(0.2);
    assert_eq!(rig.get(|w| w.trials), 1);
    assert_eq!(rig.take_events(), [], "a trial is nobody's business");
    let verdict = named(&rig, 0.2);
    rig.set(|w| w.verdict = verdict);
    rig.hear(&rest);
    rig.quiet(2_000);
    let events = rig.take_events();
    assert_eq!(events[..2], [waits(false), VoiceEvent::Called]);
    assert!(
        !events[..events.len() - 1].contains(&closed()),
        "the microphone stays open: {events:?}"
    );
    assert!(
        events.iter().any(|e| matches!(e, VoiceEvent::Final { .. })),
        "{events:?}"
    );
    let fed = rig.get(|w| w.fed.len()) as f32 / RATE as f32;
    assert!(
        fed < 4.5,
        "{fed} s, so the name and the prose are not in it"
    );
    assert_eq!(rig.get(|w| w.opens), 1);
}

#[test]
fn the_name_and_nothing_else_closes_without_a_word() {
    let mut rig = Rig::new(&[]);
    rig.wait_for_name();
    rig.call(0.0);
    let verdict = named(&rig, 0.0);
    rig.set(|w| w.verdict = verdict);
    rig.quiet(8_000);
    let events = rig.take_events();
    assert_eq!(
        events,
        [
            waits(false),
            VoiceEvent::Called,
            closed(),
            ended(EndedReason::Idle),
            waits(true),
            opened()
        ],
        "and then it waits again"
    );
}

#[test]
fn what_was_not_the_name_leaves_no_trace() {
    for verdict in [
        Some(Verdict::Other),
        // It said so about words that were spoken long before.
        Some(Verdict::Name { end: 0.1 }),
        // Never answers.
        None,
    ] {
        let mut rig = Rig::new(&["empty"]);
        rig.wait_for_name();
        rig.set(|w| w.verdict = verdict);
        let rest = rig.call(0.2);
        rig.hear(&rest);
        rig.quiet(4_000);
        assert_eq!(rig.take_events(), [], "{verdict:?}");
        assert_eq!(rig.get(|w| (w.trials, w.utterances)), (1, 0));
        // And only two seconds are kept.
        rig.call(0.2);
        assert_eq!(rig.get(|w| w.trials), 2);
        let given = rig.get(|w| w.checked) as f32 / RATE as f32;
        assert!(given < 3.0, "{given} s");
    }
}

#[test]
fn the_shortcut_takes_over_and_waiting_goes_on_afterwards() {
    let mut rig = Rig::new(&["open"]);
    rig.wait_for_name();
    // In the middle of a trial.
    rig.call(0.1);
    rig.start(Mode::PushToTalk);
    assert_eq!(rig.take_events(), [waits(false), closed(), opened()]);
    assert!(!rig.get(|w| w.quiet), "the person's own microphone");
    rig.speak(300);
    rig.finish();
    rig.quiet(300);
    let events = rig.take_events();
    assert_eq!(
        events[events.len() - 4..],
        [
            last("open"),
            ended(EndedReason::Finished),
            waits(true),
            opened()
        ]
    );
}

#[test]
fn stop_does_not_end_the_waiting_and_switching_it_off_does() {
    let mut rig = Rig::new(&["open"]);
    rig.wait_for_name();
    rig.stop();
    rig.quiet(100);
    assert_eq!(rig.take_events(), []);
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    rig.take_events();
    rig.stop();
    rig.quiet(20);
    assert_eq!(
        rig.take_events(),
        [closed(), ended(EndedReason::Stopped), waits(true), opened()]
    );
    rig.engine.wait_for_name(None);
    assert_eq!(rig.take_events(), [waits(false), closed()]);
    rig.quiet(100);
    assert!(rig.is_idle() && !rig.is_open());
}

#[test]
fn without_a_microphone_it_tries_again_and_complains_to_nobody() {
    let mut rig = Rig::new(&[]);
    rig.set(|w| w.unplugged = true);
    let check = Box::new(FakeCheck(rig.world.clone()));
    rig.engine.wait_for_name(Some(check));
    rig.quiet(4_000);
    assert!(rig.engine.pace(rig.now).unwrap() > Duration::from_millis(500));
    rig.set(|w| w.unplugged = false);
    rig.quiet(500);
    assert_eq!(rig.take_events(), [], "not before five seconds");
    rig.quiet(600);
    assert_eq!(rig.take_events(), [waits(true), opened()]);

    // Lost while waiting.
    rig.set(|w| w.unplugged = true);
    rig.quiet(1_000);
    assert_eq!(rig.take_events(), [waits(false), closed()]);
    rig.set(|w| w.unplugged = false);
    rig.quiet(4_500);
    assert_eq!(rig.take_events(), [waits(true), opened()]);
}

#[test]
fn a_silent_device_is_lost_and_a_better_one_is_taken() {
    let mut rig = Rig::new(&[]);
    rig.wait_for_name();
    rig.stall(3_100);
    assert_eq!(rig.take_events(), [waits(false), closed()]);
    rig.quiet(5_100);
    assert_eq!(rig.take_events(), [waits(true), opened()]);
    rig.set(|w| w.moved = true);
    rig.quiet(20);
    assert_eq!(
        rig.take_events(),
        [waits(false), closed(), waits(true), opened()]
    );
}

#[test]
fn tip_does_not_answer_to_itself() {
    let mut rig = Rig::new(&[]);
    rig.wait_for_name();
    rig.engine.say("Tippamitt is ready.", None);
    rig.call(0.2);
    assert_eq!(rig.get(|w| w.trials), 0);
    rig.set(|w| w.talking = false);
    rig.quiet(3_000);
    rig.call(0.2);
    assert_eq!(rig.get(|w| w.trials), 1, "but afterwards to the person");
}

#[test]
fn the_worker_sleeps_longer_while_it_only_waits() {
    let mut rig = Rig::new(&[]);
    rig.wait_for_name();
    let pace = |rig: &Rig| rig.engine.pace(rig.now).unwrap();
    assert_eq!(pace(&rig), Duration::from_millis(80));
    rig.call(0.1);
    assert_eq!(pace(&rig), TICK, "somebody may be waiting for the answer");
}

#[test]
fn dropping_the_engine_ends_the_waiting() {
    let mut rig = Rig::new(&[]);
    rig.wait_for_name();
    let world = rig.world.clone();
    drop(rig);
    let world = world.lock().unwrap();
    assert!(!world.open);
    assert_eq!(world.events, [waits(false), closed()]);
}

/// Nothing is loaded here: there are no files, and a refused one is not tried again.
#[cfg(feature = "parakeet")]
#[test]
fn other_languages_get_another_recogniser_after_the_turn() {
    use super::upgrade::Upgrade;
    let mut rig = Rig::new(&["one"]);
    let (inbox, _worker) = channel();
    let mut upgrade = Upgrade::new(vec!["en-US".into()], inbox, Arc::default());
    rig.start(Mode::PushToTalk);
    rig.speak(300);
    upgrade.set_languages(vec!["en-US".into(), "he-IL".into()], &mut rig.engine);
    rig.speak(300);
    rig.finish();
    rig.quiet(300);
    assert_eq!(rig.get(|w| w.utterances), 1, "the turn in hand is not cut");
    assert!(rig.take_events().contains(&last("one")));
    let same = vec!["en-US".into(), "he-IL".into()];
    upgrade.set_languages(same, &mut rig.engine);
}

#[test]
fn the_recogniser_never_rests_while_somebody_is_heard() {
    let mut rig = Rig::new(&["one"]);
    rig.engine.rest();
    assert_eq!(rig.get(|w| w.rests), 1);
    for mode in [Mode::PushToTalk, Mode::HandsFree] {
        rig.start(mode);
        rig.engine.rest();
        rig.speak(300);
        rig.engine.rest();
        rig.finish();
        rig.engine.rest();
        assert_eq!(rig.get(|w| w.rests), 1, "{mode:?}");
        rig.quiet(1_500);
        assert!(rig.take_events().contains(&last("one")), "{mode:?}");
    }
    rig.engine.rest();
    assert_eq!(rig.get(|w| w.rests), 2);
}

#[test]
fn the_last_of_the_apps_own_voice_does_not_start_a_turn() {
    let mut rig = Rig::new(&["ghost"]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.engine.say("Done.", None);
    rig.quiet(500);
    rig.set(|w| w.talking = false);
    // The room and a Bluetooth loudspeaker are a little behind.
    rig.speak(150);
    rig.quiet(1_500);
    assert_eq!(rig.get(|w| w.utterances), 0);
    rig.speak(300);
    assert_eq!(rig.get(|w| w.utterances), 1, "the person is heard as ever");
}

#[test]
fn the_apps_own_words_are_not_a_request() {
    let sentence = ["I", "moved", "the", "design", "review"];
    let mut rig = Rig::new(&sentence);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.engine
        .say("Done. I moved the design review to Friday.", None);
    // The echo was not taken out, for example because the loudspeaker is very loud.
    rig.speak(1_100);
    rig.quiet(1_500);
    let events = rig.take_events();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, VoiceEvent::Final { .. } | VoiceEvent::Paused { .. })),
        "{events:?}"
    );
    // The same words from the person, once he has finished, are theirs.
    rig.set(|w| w.talking = false);
    rig.quiet(1_000);
    rig.speak(1_100);
    rig.quiet(1_500);
    assert_eq!(
        rig.take_events().last(),
        Some(&last("I moved the design review"))
    );

    // A short answer over the question counts, although the question has the word, too.
    let mut rig = Rig::new(&["Thursday"]);
    rig.start(Mode::HandsFree);
    rig.quiet(300);
    rig.engine.say("Tuesday or Thursday?", None);
    rig.speak(500);
    rig.quiet(1_500);
    assert_eq!(rig.take_events().last(), Some(&last("Thursday")));
}

#[test]
fn the_microphone_can_open_while_the_app_is_asking() {
    let mut rig = Rig::new(&["Thursday"]);
    rig.engine.say("Which day?", None);
    rig.engine.join(Mode::HandsFree, rig.now);
    rig.quiet(300);
    assert!(rig.is_open());
    assert!(
        rig.get(|w| w.talking && w.fades.is_empty()),
        "it was cut off"
    );
}
