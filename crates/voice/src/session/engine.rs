//! The session state machine. It has no thread and no clock of its own, so tests can drive it.

use super::front::{Echo, FrontEnd, Heard, Way, power};
use super::near::Near;
use super::own::{Own, OwnSounds, Sounding};
use super::waiting::Name;
use super::{EventSink, Part, TICK};
use crate::{
    AudioInput, Decision, EndReason, Endpoint, EndpointConfig, FRAME, Hearing, Hysteresis,
    InputFormat, LevelMeter, Recognizer, Speaker, Transcript, TurnModel, Update, Utterance,
    VoiceActivity, VoiceError, duration, samples,
};
use contract::voice::{EndedReason, Levels, VoiceEvent, VoiceFailure};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// One turn, from `start` until `finish`.
    PushToTalk,
    /// Finds turns by itself until stopped or idle.
    HandsFree,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionConfig {
    /// Closes the microphone after this long without speech.
    pub idle_limit: Duration,
    /// Keeps recording briefly after the key goes up, because people let go early.
    pub release_tail: Duration,
    /// Audio from before speech was detected that still belongs to the turn.
    pub pre_roll: Duration,
    /// Speech needed to start a turn.
    pub onset: Duration,
    /// Speech needed to start a turn while the app talks, so that it does not hear itself. `None` turns speaking over it
    /// off; `start` always silences it.
    pub barge_in: Option<Duration>,
    pub fade: Duration,
    pub endpoint: EndpointConfig,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            idle_limit: Duration::from_secs(30),
            release_tail: Duration::from_millis(150),
            pre_roll: Duration::from_millis(800),
            onset: Duration::from_millis(64),
            barge_in: Some(Duration::from_millis(200)),
            fade: Duration::from_millis(30),
            endpoint: EndpointConfig::default(),
        }
    }
}

/// The replaceable stages of a session.
pub struct Parts {
    pub input: Box<dyn AudioInput>,
    pub recognizer: Box<dyn Recognizer>,
    pub speaker: Box<dyn Speaker>,
    pub activity: Box<dyn VoiceActivity>,
    pub turn: Box<dyn TurnModel>,
}

/// An open microphone that delivers nothing for this long counts as lost.
const STALL: Duration = Duration::from_secs(3);
/// The same when the key goes up, where waiting longer would mean guessing that all is well.
const RELEASE_STALL: Duration = Duration::from_millis(500);
/// Longest wait for the final text of a finished turn. After the microphone closes, the turn is
/// reported within this time, or as failed.
pub const FINAL_LIMIT: Duration = Duration::from_secs(5);
/// The end of our own voice is still in the room, or in a Bluetooth loudspeaker, for this long.
const ECHO_TAIL: Duration = Duration::from_millis(350);
/// Longest time for which a sound of our own keeps a turn from beginning. What is said over it is not lost: it comes a
/// little later.
const OWN_SOUND_LIMIT: Duration = Duration::from_secs(2);
/// Time to notice that somebody has been speaking all along.
const SETTLE: Duration = Duration::from_millis(300);
/// Speech is at least this likely.
const HEARD: f32 = 0.5;
/// The same as [`SessionConfig::pre_roll`] where others talk all the time.
const SHORT_PRE_ROLL: Duration = Duration::from_millis(300);
/// How long our own words are remembered, to tell them from the person's.
const OWN_WORDS: Duration = Duration::from_secs(30);

/// A microphone lost again this soon after reopening is not worth another try.
const REOPEN_GAP: Duration = Duration::from_secs(1);
/// After Tip's name the person goes on within this time, or did not mean it.
const NAME_IDLE: Duration = Duration::from_secs(5);

/// What the person reads when their words do not arrive.
mod told {
    use contract::say;

    pub fn lost_words() -> String {
        say!("The microphone was interrupted while you were speaking. Please say that again.")
    }
    pub fn too_long() -> String {
        say!("That was too long for one request, so I did nothing. Please say it in shorter parts.")
    }
    pub fn nothing_heard() -> String {
        say!("I did not hear anything.")
    }
    pub fn not_understood() -> String {
        say!("I could not make out what you said. Please say that again.")
    }
    pub fn idle() -> String {
        say!("I stopped listening because it was quiet for a while.")
    }
    pub fn crashed() -> String {
        say!("I lost what you said. Please say that again.")
    }
    pub fn no_final() -> String {
        say!("I was too slow to follow. Please say that again.")
    }
}

pub(super) struct Listening {
    mode: Mode,
    /// The name opened the microphone, and no word has followed yet.
    pub is_called: bool,
    /// The person has pressed something or called him, and what is being said is for him. Afterwards the microphone is open
    /// for whatever is said in the room.
    pub asked: bool,
    front: FrontEnd,
    gate: Hysteresis,
    endpoint: Endpoint,
    /// Samples that do not fill a frame yet.
    pub pending: Heard,
    pre_roll: VecDeque<f32>,
    /// A sound of ours makes it hard to notice the person, or did a moment ago.
    unsure_until: Option<Instant>,
    started: Instant,
    /// Later than `started` if the device changed.
    opened: Instant,
    last_speech: Instant,
    /// `None` until somebody has looked. Opening may have taken seconds, and that is no silence of the device.
    last_audio: Option<Instant>,
    /// Set once the key is up.
    release: Option<Instant>,
    /// Speech was detected in the current push-to-talk turn.
    heard_speech: bool,
    /// Time since speech in the current push-to-talk turn.
    silence: Duration,
    /// The person paused within the current turn.
    paused: bool,
    /// The recogniser is about to say what it heard up to the pause.
    pause_answer_due: bool,
    /// The text last sent with `Paused`, until `Resumed` or the end of the turn.
    paused_on: Option<String>,
}

struct Turn {
    utterance: Box<dyn Utterance>,
    /// The app was talking meanwhile, so it may be the app itself.
    over_voice: bool,
    /// See [`Listening::asked`].
    asked: bool,
    heard: Transcript,
    /// What was reported last, such as `he-IL`.
    language: Option<String>,
    /// When the audio ended. `None` while the person may still be talking.
    finished: Option<Instant>,
    expect: Expect,
}

/// What the recogniser should find in a turn that ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// Anything. The turn ended by itself, so nobody waits for an answer.
    Anything,
    /// The key went up after speech. No text means that words were lost, and one may have been "stop".
    Words,
    /// The key went up and nobody seemed to speak.
    Silence,
    /// The key went up and certainly nobody spoke, so any text is made up.
    Noise,
}

pub(super) struct Engine {
    pub(super) parts: Parts,
    /// Gives leave to open the microphone, unless it is off.
    pub(super) hearing: Hearing,
    config: SessionConfig,
    events: EventSink,
    meter: Arc<LevelMeter>,
    vocabulary: Vec<String>,
    /// Never waits while `listening` or `turns` hold anything.
    pub(super) name: Option<Name>,
    pub(super) listening: Option<Listening>,
    /// Oldest first. Only the last one can be unfinished, and only the first one is reported on,
    /// so events of different turns never mix.
    turns: VecDeque<Turn>,
    /// What the person was last told about the microphone.
    mic_shown: bool,
    talking_shown: bool,
    /// Our own voice could be heard until then.
    voice_until: Option<Instant>,
    /// The other sounds of ours.
    own: Option<Own>,
    pub(super) sounding: Option<Sounding>,
    /// What the last microphone knew about the room.
    pub(super) way: Way,
    /// Who of those in the room the person is.
    near: Near,
    /// What we said lately.
    told: VecDeque<(Instant, String)>,
    /// Why listening is over. Reported once nothing is recorded or owed any more.
    pub(super) ending: Option<EndedReason>,
    pub(super) raw: Vec<f32>,
    /// Stages waiting for the end of the current turn.
    next: Vec<Part>,
}

impl Engine {
    pub fn new(
        parts: Parts,
        hearing: Hearing,
        config: SessionConfig,
        events: EventSink,
        meter: Arc<LevelMeter>,
    ) -> Self {
        Self {
            parts,
            hearing,
            config,
            events,
            meter,
            vocabulary: Vec::new(),
            name: None,
            listening: None,
            turns: VecDeque::new(),
            mic_shown: false,
            talking_shown: false,
            voice_until: None,
            own: None,
            sounding: None,
            way: Way::default(),
            near: Near::default(),
            told: VecDeque::new(),
            ending: None,
            raw: Vec::new(),
            next: Vec::new(),
        }
    }

    /// Replaces a stage, at once or as soon as the current turn is over.
    pub fn adopt(&mut self, part: Part) {
        self.next.push(part);
        self.change_over();
    }

    fn change_over(&mut self) {
        if !self.turns.is_empty() || self.mid_speech() {
            return;
        }
        for part in self.next.drain(..) {
            match part {
                Part::Recognizer(recognizer) => self.parts.recognizer = recognizer,
                #[cfg(feature = "parakeet")]
                Part::Activity(activity) => self.parts.activity = activity,
                #[cfg(feature = "parakeet")]
                Part::Turn(turn) => self.parts.turn = turn,
            }
        }
    }

    /// How long to wait before the next `tick`. `None` if there is nothing to do.
    pub fn pace(&self, now: Instant) -> Option<Duration> {
        let waits = self.name.as_ref().is_some_and(Name::is_waiting);
        let busy = self.listening.is_some()
            || !self.turns.is_empty()
            || (self.mic_shown && !waits)
            || self.ending.is_some()
            || self.talking_shown
            || self.parts.speaker.talking();
        if busy {
            Some(TICK)
        } else {
            self.name.as_ref().map(|n| n.pace(now))
        }
    }

    pub fn warm_up(&mut self) {
        self.prepare_to_hear();
        self.parts.speaker.warm_up();
    }

    /// Loads what understands speech, unless the microphone is off.
    pub fn prepare_to_hear(&mut self) {
        // `begin` reports the same problem when it matters.
        if self.hearing.is_on()
            && let Err(e) = self.parts.recognizer.prepare()
        {
            tracing::warn!(error = %e, "speech recognition is not ready");
        }
    }

    /// The microphone is off from now on, and what was half said is dropped. What understands speech stays until
    /// [`rest`](Self::rest): somebody who typed one request may speak the next.
    pub fn stop_hearing(&mut self, now: Instant) {
        self.wait_for_name(None);
        self.stop(now);
    }

    /// The only way to a microphone. `quietly` as in [`AudioInput::open_quietly`].
    pub(super) fn open_input(&mut self, quietly: bool) -> Result<InputFormat, VoiceError> {
        let leave = self.hearing.leave()?;
        let input = &mut self.parts.input;
        let format = if quietly {
            input.open_quietly(leave)
        } else {
            input.open(leave)
        }?;
        // It takes a moment, and the person may have begun to type meanwhile.
        if self.hearing.may_open() {
            return Ok(format);
        }
        self.parts.input.close()?;
        Err(VoiceError::MicrophoneOff)
    }

    /// Memory is wanted elsewhere. Nothing changes for somebody who is speaking. While the microphone is off everything
    /// goes, also what takes longer to come back.
    pub fn rest(&mut self) {
        if self.listening.is_some() || !self.turns.is_empty() {
            return;
        }
        if self.hearing.is_on() {
            self.parts.recognizer.rest();
        } else {
            self.parts.recognizer.let_go();
        }
    }

    pub fn set_vocabulary(&mut self, words: Vec<String>) {
        self.vocabulary = words;
    }

    /// Like [`start`](Self::start), but the app goes on talking.
    pub fn join(&mut self, mode: Mode, now: Instant) {
        self.begin_listening(mode, now, false);
    }

    pub fn start(&mut self, mode: Mode, now: Instant) {
        self.begin_listening(mode, now, true);
    }

    fn begin_listening(&mut self, mode: Mode, now: Instant, hush: bool) {
        if self
            .listening
            .as_ref()
            .is_some_and(|l| l.mode == mode && l.release.is_none())
        {
            if hush {
                self.hush();
                self.is_asked(now);
            }
            return;
        }
        // A turn that was finished still gets its text, even while its tail is being recorded.
        if self.listening.as_ref().is_some_and(|l| l.release.is_some()) {
            self.release(now);
        }
        self.drop_open_turn();
        self.close_mic();
        if hush {
            self.hush();
        }
        self.ending = None;
        let opened = self.open(mode, hush, now).and_then(|()| match mode {
            Mode::PushToTalk => self.begin_turn(&[]),
            Mode::HandsFree => Ok(()),
        });
        if let Err(e) = opened {
            self.fail(&e);
            self.settle(now);
        }
    }

    /// The person has pressed something while the microphone was open, and what they say from here on is for him. What others
    /// were just saying is dropped.
    fn is_asked(&mut self, now: Instant) {
        let Some(listening) = &mut self.listening else {
            return;
        };
        // They have as long to begin as after a press that opens it.
        (listening.asked, listening.last_speech) = (true, now);
        let Some(turn) = self.turns.back_mut().filter(|t| t.finished.is_none()) else {
            return;
        };
        if turn.asked || !self.near.is_among_others() {
            turn.asked = true;
            return;
        }
        listening.endpoint = Endpoint::new(self.config.endpoint.clone());
        (listening.paused, listening.paused_on) = (false, None);
        if !turn.heard.is_empty() && self.turns.len() == 1 {
            self.emit(VoiceEvent::Partial {
                committed: String::new(),
                tentative: String::new(),
            });
        }
        self.drop_open_turn();
    }

    /// Hands-free listening becomes push-to-talk without losing a word.
    pub fn hold(&mut self, now: Instant) {
        let Some(listening) = &mut self.listening else {
            return;
        };
        if listening.mode == Mode::PushToTalk || listening.release.is_some() {
            return;
        }
        let in_turn = listening.endpoint.in_turn();
        (listening.mode, listening.asked) = (Mode::PushToTalk, true);
        if let Some(turn) = self.turns.back_mut().filter(|t| t.finished.is_none()) {
            turn.asked = true;
        }
        (listening.started, listening.heard_speech) = (now, in_turn);
        let opening: Vec<f32> = listening.pre_roll.drain(..).collect();
        if !in_turn && let Err(e) = self.begin_turn(&opening) {
            self.fail(&e);
            self.settle(now);
        }
    }

    pub fn finish(&mut self, now: Instant) {
        let tail = self.config.release_tail;
        if let Some(listening) = &mut self.listening {
            listening.release.get_or_insert(now + tail);
        }
    }

    /// Tip goes on waiting for its name, if it did.
    pub fn stop(&mut self, now: Instant) {
        if self.listening.is_some() || !self.turns.is_empty() {
            self.ending = Some(EndedReason::Stopped);
        } else if self.name.as_ref().is_some_and(Name::is_waiting) {
            return;
        }
        self.turns.clear();
        self.close_mic();
        self.settle(now);
    }

    /// The app plays these, and nobody should take them for speech.
    pub fn share(&mut self, sounds: Box<dyn OwnSounds>) {
        match Own::new(sounds) {
            Ok(own) => self.own = Some(own),
            Err(e) => tracing::error!(error = %e, "our own sounds will be heard"),
        }
    }

    /// Closes everything, for good.
    fn end(&mut self) {
        self.wait_for_name(None);
        self.stop(Instant::now());
    }

    /// `language` such as `he-IL`, or `None` for the person's first one.
    pub fn say(&mut self, text: &str, language: Option<&str>) {
        // Others may talk all the time, and he does not wait for them.
        let open = self.turns.back_mut().filter(|t| t.finished.is_none());
        if let Some(turn) = open {
            if turn.asked {
                return;
            }
            turn.over_voice = true;
        }
        if let Some(name) = &mut self.name {
            name.will_say(text);
        }
        self.parts.speaker.set_language(language);
        match self.parts.speaker.say(text) {
            Ok(()) => self.told.push_back((Instant::now(), text.to_owned())),
            Err(e) => tracing::warn!(error = %e, "could not speak"),
        }
    }

    pub fn hush(&mut self) {
        if self.parts.speaker.talking() {
            self.parts.speaker.fade_out(self.config.fade);
        }
    }

    /// Call again after [`pace`](Self::pace).
    pub fn tick(&mut self, now: Instant) {
        let is_heard = self.listening.is_some() || self.name.as_ref().is_some_and(Name::is_waiting);
        if is_heard && !self.hearing.may_open() {
            self.stop_hearing(now);
        }
        if let Err(e) = self.parts.speaker.pump(now) {
            tracing::warn!(error = %e, "speech output stopped");
        }
        if self.parts.speaker.talking() {
            self.voice_until = Some(now + ECHO_TAIL);
        } else if self.voice_until.is_some_and(|at| now >= at) {
            self.voice_until = None;
        }
        let mut played = Vec::new();
        self.parts.speaker.played(&mut played);
        if let Some(own) = &mut self.own
            && own.mix_into(&mut played)
        {
            let began = self.sounding.map_or(now, |s| s.began);
            let until = now + ECHO_TAIL;
            self.sounding = Some(Sounding { began, until });
        }
        self.sounding.take_if(|s| now >= s.until);
        if self.listening.is_some() {
            self.listen(&played, now);
        } else {
            self.listen_for_name(&played, now);
        }
        self.report(now);
        self.change_over();
        self.tell_own_sounds();
        self.show_mic();
        self.show_talking();
        self.settle(now);
    }

    fn listen(&mut self, played: &[f32], now: Instant) {
        let mut raw = std::mem::take(&mut self.raw);
        raw.clear();
        let read = self.parts.input.read(&mut raw);
        let result = self.hear(&raw, played, now);
        self.raw = raw;
        if let Err(e) = result {
            return self.fail(&e);
        }
        let Some(listening) = &mut self.listening else {
            return;
        };
        let last_audio = *listening.last_audio.get_or_insert(now);
        let released = listening.release.is_some_and(|at| now >= at);
        // Checked before the release, so that a turn with missing words is never reported.
        let patience = if released { RELEASE_STALL } else { STALL };
        if read.is_err() || now.duration_since(last_audio) >= patience {
            return self.device_lost(now);
        }
        if released {
            return self.release(now);
        }
        let patience = if listening.is_called && !listening.endpoint.in_turn() {
            NAME_IDLE
        } else {
            self.config.idle_limit
        };
        if now.duration_since(listening.last_speech) >= patience {
            let kind = if self.mid_speech() {
                VoiceFailure::WordsLost
            } else {
                VoiceFailure::NothingHeard
            };
            let unfinished = self.drop_open_turn();
            self.close_mic();
            self.ending = Some(EndedReason::Idle);
            if unfinished {
                self.tell_failure(kind, &told::idle());
            }
            return;
        }
        if listening.mode == Mode::PushToTalk
            && now.duration_since(listening.started) >= self.config.endpoint.longest
        {
            let talking_on =
                now.duration_since(listening.last_speech) < self.config.endpoint.confident;
            return if talking_on {
                self.give_up(VoiceFailure::TooLong, &told::too_long())
            } else {
                self.release(now)
            };
        }
        // Wait for a quiet moment, so that switching loses no words.
        if !self.mid_speech() && self.parts.input.moved() {
            self.reopen(now);
        }
    }

    /// What of ours the microphone may be hearing.
    pub(super) fn echo(&self) -> Echo {
        if self.parts.speaker.talking() || self.voice_until.is_some() {
            Echo::Voice
        } else if self.sounding.is_some() {
            Echo::Sound
        } else {
            Echo::None
        }
    }

    /// Runs new audio through the pipeline.
    fn hear(&mut self, raw: &[f32], played: &[f32], now: Instant) -> Result<(), VoiceError> {
        let talking = self.parts.speaker.talking();
        let echo = self.echo();
        let Some(listening) = &mut self.listening else {
            return Ok(());
        };
        if echo != Echo::None {
            listening.front.played(played, echo);
        }
        if talking {
            listening.last_speech = now;
        }
        if raw.is_empty() {
            return Ok(());
        }
        listening.last_audio = Some(now);
        let speaking = listening.gate.speaking();
        listening
            .front
            .process(raw, echo, speaking, &self.meter, &mut listening.pending)?;
        self.digest(now)
    }

    /// Takes the clean audio one frame at a time.
    pub(super) fn digest(&mut self, now: Instant) -> Result<(), VoiceError> {
        let Some(listening) = &mut self.listening else {
            return Ok(());
        };
        let pending = &mut listening.pending;
        let whole = pending.clean.len() / FRAME * FRAME;
        let clean: Vec<f32> = pending.clean.drain(..whole).collect();
        let sound: Vec<f32> = pending.sound.drain(..whole).collect();
        for (clean, sound) in clean.chunks(FRAME).zip(sound.chunks(FRAME)) {
            self.frame(clean, sound, now)?;
        }
        Ok(())
    }

    /// `clean` tells whether somebody speaks, and `frame` is what they said.
    fn frame(&mut self, clean: &[f32], frame: &[f32], now: Instant) -> Result<(), VoiceError> {
        let echo = self.echo();
        let Some(listening) = &mut self.listening else {
            return Ok(());
        };
        let is_mixed = match echo {
            Echo::None => false,
            Echo::Sound => !listening.front.hears_nothing_of_us(),
            Echo::Voice => true,
        };
        let onset = match (is_mixed, self.config.barge_in) {
            (false, _) => self.config.onset,
            (true, Some(onset)) => onset,
            (true, None) => Duration::MAX,
        };
        let mut probability = self.parts.activity.probability(clean);
        if let Some(own) = self.sounding.filter(|_| !listening.gate.speaking()) {
            let is_long = now.duration_since(own.began) >= OWN_SOUND_LIMIT;
            if !is_long && !listening.front.knows_room() && !listening.front.is_beyond_us(frame) {
                probability = 0.0;
            }
            listening.unsure_until = Some(now + SETTLE);
        }
        listening.unsure_until.take_if(|at| now >= *at);
        let loud = power(frame);
        if !listening.asked && !self.near.may_be_them(loud, probability >= HEARD) {
            probability = 0.0;
        }
        let speaking = listening.gate.update(probability, frames(onset));
        if speaking {
            listening.last_speech = now;
            if listening.asked && echo == Echo::None {
                self.near.learn(loud);
            }
        }
        if listening.mode == Mode::PushToTalk {
            listening.heard_speech |= speaking;
            listening.silence = if speaking {
                Duration::ZERO
            } else {
                listening.silence + duration(frame.len())
            };
            let paused = listening.heard_speech && listening.silence >= self.config.endpoint.pause;
            self.feed(frame);
            self.pause(paused);
            return Ok(());
        }

        let turn = &mut self.parts.turn;
        let heard = self
            .turns
            .back()
            .filter(|t| t.finished.is_none())
            .map(|t| &t.heard);
        let finished = || turn.finished(&heard.map(Transcript::full).unwrap_or_default());
        match listening
            .endpoint
            .advance(speaking, duration(frame.len()), finished)
        {
            Decision::Started => {
                // The person speaks up among others, whose last words are not theirs.
                if !listening.asked && self.near.is_among_others() {
                    let extra = listening
                        .pre_roll
                        .len()
                        .saturating_sub(samples(SHORT_PRE_ROLL));
                    listening.pre_roll.drain(..extra);
                }
                let mut opening: Vec<f32> = listening.pre_roll.drain(..).collect();
                opening.extend_from_slice(frame);
                self.begin_turn(&opening)?;
                if let Some(turn) = self.turns.back_mut() {
                    turn.over_voice = echo == Echo::Voice;
                }
            }
            // The rest would become a turn of its own, and neither half says what the person meant.
            Decision::Ended(EndReason::TooLong) if speaking && listening.asked => {
                self.give_up(VoiceFailure::TooLong, &told::too_long())
            }
            Decision::Ended(reason) => {
                tracing::debug!(?reason, "turn ended");
                self.feed(frame);
                self.end_turn(now, Expect::Anything);
            }
            Decision::Paused => {
                self.feed(frame);
                self.pause(true);
            }
            Decision::Resumed => {
                self.feed(frame);
                self.pause(false);
            }
            Decision::Continue if listening.endpoint.in_turn() => self.feed(frame),
            Decision::Continue => {
                listening.pre_roll.extend(frame);
                // Whatever was said while it was hard to tell the person from us still counts.
                let kept = match listening.unsure_until {
                    Some(_) => self.config.pre_roll.max(OWN_SOUND_LIMIT + SETTLE),
                    None => self.config.pre_roll,
                };
                let extra = listening.pre_roll.len().saturating_sub(samples(kept));
                listening.pre_roll.drain(..extra);
            }
        }
        Ok(())
    }

    fn begin_turn(&mut self, opening: &[f32]) -> Result<(), VoiceError> {
        let utterance = self.parts.recognizer.begin(&self.vocabulary)?;
        self.turns.push_back(Turn {
            utterance,
            over_voice: false,
            asked: self.listening.as_ref().is_some_and(|l| l.asked),
            heard: Transcript::default(),
            language: None,
            finished: None,
            expect: Expect::Anything,
        });
        self.parts.turn.begin();
        self.feed(opening);
        Ok(())
    }

    /// Passes audio to the open turn, if there is one.
    fn feed(&mut self, audio: &[f32]) {
        if let Some(turn) = self.turns.back_mut().filter(|t| t.finished.is_none())
            && !audio.is_empty()
        {
            turn.utterance.feed(audio);
            for frame in audio.chunks(FRAME) {
                self.parts.turn.hear(frame);
            }
        }
    }

    fn pause(&mut self, paused: bool) {
        let Some(listening) = self.listening.as_mut().filter(|l| l.paused != paused) else {
            return;
        };
        (listening.paused, listening.pause_answer_due) = (paused, false);
        self.parts.turn.pause(paused);
        if let Some(turn) = self.turns.back_mut().filter(|t| t.finished.is_none()) {
            if paused {
                turn.utterance.paused();
                listening.pause_answer_due = turn.utterance.answers_pauses();
            } else {
                turn.utterance.resumed();
            }
        }
        if paused {
            self.tell_pause();
        } else if listening.paused_on.take().is_some() {
            self.emit(VoiceEvent::Resumed);
        }
    }

    /// Says what was heard up to a pause, and again when the recogniser catches up during it.
    fn tell_pause(&mut self) {
        let (Some(listening), Some(turn)) = (&mut self.listening, self.turns.front()) else {
            return;
        };
        let text = turn.heard.full().trim().to_owned();
        let news = listening.paused_on.as_ref() != Some(&text);
        let settled = listening.paused && !listening.pause_answer_due;
        if !settled || turn.finished.is_some() || text.is_empty() || !news {
            return;
        }
        listening.paused_on = Some(text.clone());
        self.emit(VoiceEvent::Paused { text });
    }

    fn end_turn(&mut self, now: Instant, expect: Expect) {
        if let Some(listening) = &mut self.listening {
            (listening.paused, listening.paused_on) = (false, None);
        }
        self.near.learnt();
        if let Some(turn) = self.turns.back_mut().filter(|t| t.finished.is_none()) {
            // After a cough they still have something to say.
            if let Some(listening) = &mut self.listening
                && !turn.heard.is_empty()
            {
                listening.asked = false;
            }
            turn.utterance.finish();
            turn.finished = Some(now);
            turn.expect = expect;
        }
    }

    /// The key is up and the tail is recorded. The microphone closes before the text is worked out.
    fn release(&mut self, now: Instant) {
        if let Some(listening) = &mut self.listening {
            let rest = std::mem::take(&mut listening.pending);
            self.feed(&rest.sound);
        }
        let expect = if self.parts.activity.heard_nobody() {
            Expect::Noise
        } else if self.mid_speech() {
            Expect::Words
        } else {
            Expect::Silence
        };
        self.close_mic();
        self.end_turn(now, expect);
        self.ending = Some(EndedReason::Finished);
    }

    /// Nothing of ours sounds while somebody speaks.
    fn tell_own_sounds(&mut self) {
        let speaks = self.listening.as_ref().is_some_and(|l| {
            let in_turn = match l.mode {
                Mode::PushToTalk => l.heard_speech && l.silence < self.config.endpoint.pause,
                Mode::HandsFree => l.endpoint.in_turn(),
            };
            in_turn || l.gate.speaking()
        });
        if let Some(own) = &mut self.own {
            own.tell(speaks);
        }
    }

    fn mid_speech(&self) -> bool {
        self.listening.as_ref().is_some_and(|l| match l.mode {
            Mode::PushToTalk => {
                l.heard_speech
                    || self
                        .turns
                        .back()
                        .is_some_and(|t| t.finished.is_none() && !t.heard.is_empty())
            }
            Mode::HandsFree => l.endpoint.in_turn(),
        })
    }

    /// Words may be missing from an interrupted turn, and half a request can mean the opposite of
    /// the whole one. So it is never reported as final.
    fn device_lost(&mut self, now: Instant) {
        let interrupted = self.mid_speech();
        let carry_on = self
            .listening
            .as_ref()
            .is_some_and(|l| l.mode == Mode::HandsFree && l.release.is_none());
        if !interrupted {
            return self.reopen(now);
        }
        self.give_up(VoiceFailure::WordsLost, &told::lost_words());
        if carry_on {
            self.ending = None;
            // As in `reopen`.
            self.near = Near::default();
            if let Err(e) = self.open(Mode::HandsFree, false, now) {
                self.fail(&e);
            }
        }
    }

    /// Moves to the current default input. An open push-to-talk turn carries on.
    fn reopen(&mut self, now: Instant) {
        let Some(old) = self.listening.take() else {
            return;
        };
        self.close_mic();
        if now.duration_since(old.opened) < REOPEN_GAP {
            return self.fail(&VoiceError::DeviceLost);
        }
        // Nobody knows how loud they are at the next one.
        self.near = Near::default();
        if let Err(e) = self.open(old.mode, old.asked, now) {
            return self.fail(&e);
        }
        if let Some(listening) = &mut self.listening {
            // Limits keep counting, or a flapping device could hold the microphone open for ever.
            listening.started = old.started;
            listening.last_speech = old.last_speech;
            listening.release = old.release;
        }
    }

    fn open(&mut self, mode: Mode, asked: bool, now: Instant) -> Result<(), VoiceError> {
        let format = self.open_input(false)?;
        if let Some(own) = &mut self.own {
            own.forget();
        }
        self.parts.activity.reset();
        // The microphone is live from here on, whatever happens next.
        self.show_mic();
        let front = FrontEnd::new(format, std::mem::take(&mut self.way))?;
        self.listening = Some(Listening {
            asked,
            ..self.listening(mode, front, now)
        });
        Ok(())
    }

    pub(super) fn listening(&self, mode: Mode, front: FrontEnd, now: Instant) -> Listening {
        Listening {
            mode,
            is_called: false,
            asked: false,
            front,
            gate: Hysteresis::default(),
            endpoint: Endpoint::new(self.config.endpoint.clone()),
            pending: Heard::default(),
            pre_roll: VecDeque::new(),
            unsure_until: None,
            started: now,
            opened: now,
            last_speech: now,
            last_audio: None,
            release: None,
            heard_speech: false,
            silence: Duration::ZERO,
            paused: false,
            pause_answer_due: false,
            paused_on: None,
        }
    }

    pub(super) fn close_mic(&mut self) {
        if let Some(listening) = self.listening.take() {
            self.way = listening.front.way();
        }
        let waited = self.name.as_mut().is_some_and(Name::close);
        let closed = self.parts.input.close();
        self.meter.write(&Levels::default());
        if let Err(e) = closed {
            tracing::error!(error = %e, "the microphone is still open");
            self.tell_failure(e.kind(), &e.in_plain_words());
        }
        if waited {
            self.emit(VoiceEvent::NameWatch { on: false });
        }
        self.show_mic();
    }

    /// Reports the state of the device itself, never what was asked of it. While closing is
    /// unconfirmed, this runs on every tick until the system lets go.
    pub(super) fn show_mic(&mut self) {
        let open = self.parts.input.is_open();
        if open != self.mic_shown {
            self.mic_shown = open;
            self.emit(VoiceEvent::Mic { open });
        }
    }

    fn show_talking(&mut self) {
        let on = self.parts.speaker.talking();
        if on != self.talking_shown {
            self.talking_shown = on;
            self.emit(VoiceEvent::Talking { on });
        }
    }

    /// Something broke. Never leave the microphone open behind an error.
    pub(super) fn fail(&mut self, error: &VoiceError) {
        if *error == VoiceError::MicrophoneOff {
            // Nothing went wrong.
            self.turns.clear();
            self.close_mic();
            self.ending = Some(EndedReason::Stopped);
            return;
        }
        tracing::warn!(%error, "listening stopped");
        self.give_up(error.kind(), &error.in_plain_words());
    }

    fn give_up(&mut self, kind: VoiceFailure, message: &str) {
        self.drop_open_turn();
        self.close_mic();
        self.ending = Some(EndedReason::Failed);
        self.tell_failure(kind, message);
    }

    fn tell_failure(&self, kind: VoiceFailure, message: &str) {
        self.emit(VoiceEvent::Failed {
            kind,
            message: message.into(),
        });
    }

    /// Reports the end once it is really over: the device is closed and no text is owed. Then Tip waits for its name, if it
    /// should.
    fn settle(&mut self, now: Instant) {
        let over = self.listening.is_none() && self.turns.is_empty() && !self.parts.input.is_open();
        if over {
            if let Some(reason) = self.ending.take() {
                self.emit(VoiceEvent::Ended { reason });
            }
            self.begin_waiting(now);
        }
    }

    /// Returns whether there was one.
    fn drop_open_turn(&mut self) -> bool {
        self.turns
            .pop_back_if(|turn| turn.finished.is_none())
            .is_some()
    }

    /// Passes on what the recogniser has to say about the oldest turn.
    fn report(&mut self, now: Instant) {
        while self
            .told
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) >= OWN_WORDS)
        {
            self.told.pop_front();
        }
        while let Some(turn) = self.turns.front_mut() {
            let mut update = turn.utterance.poll();
            if turn.over_voice {
                let own = |text: &str| self.told.iter().any(|(_, told)| repeats(text, told));
                match &mut update {
                    Some(Update::Heard(heard)) if own(&heard.full()) => {
                        *heard = Transcript::default();
                    }
                    Some(Update::Done(text)) if own(text) => {
                        tracing::debug!("the app heard itself");
                        text.clear();
                    }
                    _ => {}
                }
            }
            match update {
                Some(Update::Language(code)) => {
                    if turn.language.as_ref() != Some(&code) {
                        turn.language = Some(code.clone());
                        self.emit(VoiceEvent::Language { code });
                    }
                    continue;
                }
                Some(Update::Heard(heard)) => {
                    let changed = heard != turn.heard;
                    turn.heard = heard;
                    if let Some(listening) = &mut self.listening
                        && turn.finished.is_none()
                    {
                        listening.pause_answer_due = false;
                    }
                    if changed {
                        let Transcript {
                            committed,
                            tentative,
                        } = turn.heard.clone();
                        if let Some(listening) =
                            self.listening.as_mut().filter(|_| self.turns.len() == 1)
                        {
                            // Quiet speech that only the recogniser noticed is still speech.
                            listening.last_speech = now;
                            listening.is_called = false;
                        }
                        self.emit(VoiceEvent::Partial {
                            committed,
                            tentative,
                        });
                    }
                    self.tell_pause();
                }
                Some(Update::Done(text)) if turn.finished.is_some() => {
                    let (expect, had_text) = (turn.expect, !turn.heard.is_empty());
                    let text = text.trim();
                    // Some requests are written down only once they are over.
                    if let Some(listening) = &mut self.listening
                        && turn.asked
                        && !text.is_empty()
                    {
                        listening.asked = false;
                    }
                    self.turns.pop_front();
                    match expect {
                        Expect::Noise => {
                            self.tell_failure(VoiceFailure::NothingHeard, &told::nothing_heard())
                        }
                        _ if !text.is_empty() => self.emit(VoiceEvent::Final { text: text.into() }),
                        Expect::Silence if !had_text => {
                            self.tell_failure(VoiceFailure::NothingHeard, &told::nothing_heard())
                        }
                        Expect::Words | Expect::Silence => {
                            self.tell_failure(VoiceFailure::WordsLost, &told::not_understood())
                        }
                        Expect::Anything if had_text => self.emit(VoiceEvent::Partial {
                            committed: String::new(),
                            tentative: String::new(),
                        }),
                        Expect::Anything => {}
                    }
                    continue;
                }
                Some(Update::Done(_)) => {
                    let e = VoiceError::Recognition("it stopped early".into());
                    self.turns.clear();
                    return self.fail(&e);
                }
                Some(Update::Failed(e)) => {
                    self.turns.clear();
                    return self.fail(&e);
                }
                None => {}
            }
            let late = self
                .turns
                .front()
                .and_then(|t| t.finished)
                .is_some_and(|at| now.duration_since(at) >= FINAL_LIMIT);
            if !late {
                return;
            }
            self.turns.pop_front();
            self.tell_failure(VoiceFailure::WordsLost, &told::no_final());
        }
    }

    pub(super) fn emit(&self, event: VoiceEvent) {
        (self.events)(event);
    }
}

/// Covers every way out, including a panic in one of the stages.
impl Drop for Engine {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.turns.clear();
            self.give_up(VoiceFailure::Internal, &told::crashed());
            self.name = None;
            self.settle(Instant::now());
        } else {
            self.end();
        }
    }
}

/// Whether `heard` is a part of what the app itself was saying. One or two words may well be the person's answer.
fn repeats(heard: &str, told: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        text.split_whitespace()
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (heard, told) = (words(heard), words(told));
    if heard.len() < 3 {
        return false;
    }
    // The longest row of words that both have in the same order.
    let mut row = vec![0_usize; told.len() + 1];
    for word in &heard {
        let mut diagonal = 0;
        for (j, other) in told.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if word == other {
                diagonal + 1
            } else {
                above.max(row[j])
            };
            diagonal = above;
        }
    }
    row[told.len()] * 5 >= heard.len() * 4
}

fn frames(time: Duration) -> u32 {
    u32::try_from(time.as_micros().div_ceil(duration(FRAME).as_micros()))
        .unwrap_or(u32::MAX)
        .max(1)
}
