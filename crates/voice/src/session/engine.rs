//! The session state machine. It has no thread and no clock of its own, so tests can drive it.

use super::front::FrontEnd;
use super::waiting::Name;
use super::{EventSink, Part, TICK};
use crate::{
    AudioInput, Decision, EndReason, Endpoint, EndpointConfig, FRAME, Hysteresis, LevelMeter,
    Recognizer, Speaker, Transcript, TurnModel, Update, Utterance, VoiceActivity, VoiceError,
    duration, samples,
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
    /// Speech needed to interrupt the app while it talks. `None` turns interrupting by voice off;
    /// `start` always interrupts.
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
/// A microphone lost again this soon after reopening is not worth another try.
const REOPEN_GAP: Duration = Duration::from_secs(1);
/// After Tip's name the person goes on within this time, or did not mean it.
const NAME_IDLE: Duration = Duration::from_secs(5);

const LOST_WORDS: &str =
    "The microphone was interrupted while you were speaking. Please say that again.";
const TOO_LONG: &str =
    "That was too long for one request, so I did nothing. Please say it in shorter parts.";
const NOTHING_HEARD: &str = "I did not hear anything.";
const NOT_UNDERSTOOD: &str = "I could not make out what you said. Please say that again.";
const IDLE: &str = "I stopped listening because it was quiet for a while.";
const CRASHED: &str = "Voice input stopped because of an internal error.";
const NO_FINAL: &str = "Speech recognition took too long. Please say that again.";

pub(super) struct Listening {
    mode: Mode,
    /// The name opened the microphone, and no word has followed yet.
    pub is_called: bool,
    front: FrontEnd,
    gate: Hysteresis,
    endpoint: Endpoint,
    /// Clean samples that do not fill a frame yet.
    pub pending: Vec<f32>,
    pre_roll: VecDeque<f32>,
    started: Instant,
    /// Later than `started` if the device changed.
    opened: Instant,
    last_speech: Instant,
    last_audio: Instant,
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
    /// Why listening is over. Reported once nothing is recorded or owed any more.
    pub(super) ending: Option<EndedReason>,
    pub(super) raw: Vec<f32>,
    /// Stages waiting for the end of the current turn.
    next: Vec<Part>,
}

impl Engine {
    pub fn new(
        parts: Parts,
        config: SessionConfig,
        events: EventSink,
        meter: Arc<LevelMeter>,
    ) -> Self {
        Self {
            parts,
            config,
            events,
            meter,
            vocabulary: Vec::new(),
            name: None,
            listening: None,
            turns: VecDeque::new(),
            mic_shown: false,
            talking_shown: false,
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
        // `begin` reports the same problem when it matters.
        if let Err(e) = self.parts.recognizer.prepare() {
            tracing::warn!(error = %e, "speech recognition is not ready");
        }
        self.parts.speaker.warm_up();
    }

    pub fn set_vocabulary(&mut self, words: Vec<String>) {
        self.vocabulary = words;
    }

    pub fn start(&mut self, mode: Mode, now: Instant) {
        if self
            .listening
            .as_ref()
            .is_some_and(|l| l.mode == mode && l.release.is_none())
        {
            return;
        }
        // A turn that was finished still gets its text, even while its tail is being recorded.
        if self.listening.as_ref().is_some_and(|l| l.release.is_some()) {
            self.release(now);
        }
        self.drop_open_turn();
        self.close_mic();
        self.hush();
        self.ending = None;
        let opened = self.open(mode, now).and_then(|()| match mode {
            Mode::PushToTalk => self.begin_turn(&[]),
            Mode::HandsFree => Ok(()),
        });
        if let Err(e) = opened {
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

    /// Closes everything, for good.
    fn end(&mut self) {
        self.wait_for_name(None);
        self.stop(Instant::now());
    }

    /// `language` such as `he-IL`, or `None` for the person's first one.
    pub fn say(&mut self, text: &str, language: Option<&str>) {
        if self
            .turns
            .back()
            .is_some_and(|turn| turn.finished.is_none())
        {
            return;
        }
        if let Some(name) = &mut self.name {
            name.will_say(text);
        }
        self.parts.speaker.set_language(language);
        if let Err(e) = self.parts.speaker.say(text) {
            tracing::warn!(error = %e, "could not speak");
        }
    }

    pub fn hush(&mut self) {
        if self.parts.speaker.talking() {
            self.parts.speaker.fade_out(self.config.fade);
        }
    }

    /// Call again after [`pace`](Self::pace).
    pub fn tick(&mut self, now: Instant) {
        if let Err(e) = self.parts.speaker.pump(now) {
            tracing::warn!(error = %e, "speech output stopped");
        }
        let mut played = Vec::new();
        self.parts.speaker.played(&mut played);
        if self.listening.is_some() {
            self.listen(&played, now);
        } else {
            self.listen_for_name(&played, now);
        }
        self.report(now);
        self.change_over();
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
        let Some(listening) = &self.listening else {
            return;
        };
        let released = listening.release.is_some_and(|at| now >= at);
        // Checked before the release, so that a turn with missing words is never reported.
        let patience = if released { RELEASE_STALL } else { STALL };
        if read.is_err() || now.duration_since(listening.last_audio) >= patience {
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
                self.tell_failure(kind, IDLE);
            }
            return;
        }
        if listening.mode == Mode::PushToTalk
            && now.duration_since(listening.started) >= self.config.endpoint.longest
        {
            let talking_on =
                now.duration_since(listening.last_speech) < self.config.endpoint.confident;
            return if talking_on {
                self.give_up(VoiceFailure::TooLong, TOO_LONG)
            } else {
                self.release(now)
            };
        }
        // Wait for a quiet moment, so that switching loses no words.
        if !self.mid_speech() && self.parts.input.moved() {
            self.reopen(now);
        }
    }

    /// Runs new audio through the pipeline.
    fn hear(&mut self, raw: &[f32], played: &[f32], now: Instant) -> Result<(), VoiceError> {
        let talking = self.parts.speaker.talking();
        let Some(listening) = &mut self.listening else {
            return Ok(());
        };
        if talking {
            listening.front.played(played);
            listening.last_speech = now;
        }
        if raw.is_empty() {
            return Ok(());
        }
        listening.last_audio = now;
        let speaking = listening.gate.speaking();
        listening
            .front
            .process(raw, talking, speaking, &self.meter, &mut listening.pending)?;
        self.digest(now)
    }

    /// Takes the clean audio one frame at a time.
    pub(super) fn digest(&mut self, now: Instant) -> Result<(), VoiceError> {
        let Some(listening) = &mut self.listening else {
            return Ok(());
        };
        let whole = listening.pending.len() / FRAME * FRAME;
        let clean: Vec<f32> = listening.pending.drain(..whole).collect();
        for frame in clean.chunks(FRAME) {
            self.frame(frame, now)?;
        }
        Ok(())
    }

    fn frame(&mut self, frame: &[f32], now: Instant) -> Result<(), VoiceError> {
        let talking = self.parts.speaker.talking();
        let Some(listening) = &mut self.listening else {
            return Ok(());
        };
        let onset = match (talking, self.config.barge_in) {
            (false, _) => self.config.onset,
            (true, Some(onset)) => onset,
            (true, None) => Duration::MAX,
        };
        let probability = self.parts.activity.probability(frame);
        let speaking = listening.gate.update(probability, frames(onset));
        if speaking {
            listening.last_speech = now;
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
                let mut opening: Vec<f32> = listening.pre_roll.drain(..).collect();
                opening.extend_from_slice(frame);
                if talking {
                    self.parts.speaker.fade_out(self.config.fade);
                    self.emit(VoiceEvent::BargeIn);
                }
                self.begin_turn(&opening)?;
            }
            // The rest would become a turn of its own, and neither half says what the person meant.
            Decision::Ended(EndReason::TooLong) if speaking => {
                self.give_up(VoiceFailure::TooLong, TOO_LONG)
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
                let extra = listening
                    .pre_roll
                    .len()
                    .saturating_sub(samples(self.config.pre_roll));
                listening.pre_roll.drain(..extra);
            }
        }
        Ok(())
    }

    fn begin_turn(&mut self, opening: &[f32]) -> Result<(), VoiceError> {
        let utterance = self.parts.recognizer.begin(&self.vocabulary)?;
        self.turns.push_back(Turn {
            utterance,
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
        if let Some(turn) = self.turns.back_mut().filter(|t| t.finished.is_none()) {
            turn.utterance.finish();
            turn.finished = Some(now);
            turn.expect = expect;
        }
    }

    /// The key is up and the tail is recorded. The microphone closes before the text is worked out.
    fn release(&mut self, now: Instant) {
        if let Some(listening) = &mut self.listening {
            let rest = std::mem::take(&mut listening.pending);
            self.feed(&rest);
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
        self.give_up(VoiceFailure::WordsLost, LOST_WORDS);
        if carry_on {
            self.ending = None;
            if let Err(e) = self.open(Mode::HandsFree, now) {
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
        if let Err(e) = self.open(old.mode, now) {
            return self.fail(&e);
        }
        if let Some(listening) = &mut self.listening {
            // Limits keep counting, or a flapping device could hold the microphone open for ever.
            listening.started = old.started;
            listening.last_speech = old.last_speech;
            listening.release = old.release;
        }
    }

    fn open(&mut self, mode: Mode, now: Instant) -> Result<(), VoiceError> {
        let format = self.parts.input.open()?;
        self.parts.activity.reset();
        // The microphone is live from here on, whatever happens next.
        self.show_mic();
        let front = FrontEnd::new(format)?;
        self.listening = Some(self.listening(mode, front, now));
        Ok(())
    }

    pub(super) fn listening(&self, mode: Mode, front: FrontEnd, now: Instant) -> Listening {
        Listening {
            mode,
            is_called: false,
            front,
            gate: Hysteresis::default(),
            endpoint: Endpoint::new(self.config.endpoint.clone()),
            pending: Vec::new(),
            pre_roll: VecDeque::new(),
            started: now,
            opened: now,
            last_speech: now,
            last_audio: now,
            release: None,
            heard_speech: false,
            silence: Duration::ZERO,
            paused: false,
            pause_answer_due: false,
            paused_on: None,
        }
    }

    pub(super) fn close_mic(&mut self) {
        self.listening = None;
        let waited = self.name.as_mut().is_some_and(Name::close);
        let closed = self.parts.input.close();
        self.meter.write(&Levels::default());
        if let Err(e) = closed {
            tracing::error!(error = %e, "the microphone is still open");
            self.tell_failure(e.kind(), &e.to_string());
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
        self.give_up(error.kind(), &error.to_string());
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
        while let Some(turn) = self.turns.front_mut() {
            let update = turn.utterance.poll();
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
                    self.turns.pop_front();
                    let text = text.trim();
                    match expect {
                        Expect::Noise => {
                            self.tell_failure(VoiceFailure::NothingHeard, NOTHING_HEARD)
                        }
                        _ if !text.is_empty() => self.emit(VoiceEvent::Final { text: text.into() }),
                        Expect::Silence if !had_text => {
                            self.tell_failure(VoiceFailure::NothingHeard, NOTHING_HEARD)
                        }
                        Expect::Words | Expect::Silence => {
                            self.tell_failure(VoiceFailure::WordsLost, NOT_UNDERSTOOD)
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
            self.tell_failure(VoiceFailure::WordsLost, NO_FINAL);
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
            self.give_up(VoiceFailure::Internal, CRASHED);
            self.name = None;
            self.settle(Instant::now());
        } else {
            self.end();
        }
    }
}

fn frames(time: Duration) -> u32 {
    u32::try_from(time.as_micros().div_ceil(duration(FRAME).as_micros()))
        .unwrap_or(u32::MAX)
        .max(1)
}
