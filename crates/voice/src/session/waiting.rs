//! Waiting for the name: the microphone is open, two seconds of sound are kept in memory, and nothing is written down.
//!
//! A tiny detector hears that it might be the name. Then a recogniser looks at the same sound. If it says yes, the request
//! begins in the sound right behind the name, so it can be said in one breath.

use super::engine::{Engine, Mode};
use super::front::{Echo, FrontEnd, Heard, Way};
use crate::name::{NameCheck, NameTrial, Verdict};
use crate::wake::{MIGHT, Wake};
use crate::{BLOCK, LevelMeter, RATE, VoiceError, duration, samples};
use contract::voice::VoiceEvent;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Sound kept while nothing happens. The name takes one second.
const KEPT: Duration = Duration::from_secs(2);
/// After this long without a yes it was not the name.
const TRIAL_LIMIT: Duration = Duration::from_millis(2_500);
/// The detector looks away for this long after it has heard something.
const REST: Duration = Duration::from_secs(2);
/// The detector fires about a third of a second before the name is over. An end that lies elsewhere belongs to other words.
const BEFORE_HIT: f32 = 1.0;
const AFTER_HIT: f32 = 0.7;
/// The request begins this much before the end of the name, because the two run into each other.
const OVERLAP: f32 = 0.06;
/// Waits before the microphone is tried again. The last one repeats.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(60),
];
/// Our own voice still rings in the room for this long.
const ECHO: Duration = Duration::from_millis(300);
/// How often new sound is looked at. Nobody waits for it.
const PACE: Duration = Duration::from_millis(80);
/// An open microphone that delivers nothing for this long counts as lost.
const STALL: Duration = Duration::from_secs(3);

/// Kept for as long as the name is wanted.
pub(super) struct Name {
    check: Box<dyn NameCheck>,
    waiting: Option<Waiting>,
    /// Not before then, after the microphone did not open.
    again: Option<Instant>,
    failures: usize,
    /// Nobody looks at the levels while Tip only waits.
    meter: LevelMeter,
    /// Tip is saying its own name, or was until just now.
    hears_itself: bool,
    talked: Option<Instant>,
}

struct Waiting {
    front: FrontEnd,
    wake: Wake,
    /// Clean sound. Two seconds, and during a trial everything since a little before its beginning.
    sound: VecDeque<f32>,
    /// Clean sound that the detector has not heard yet.
    pending: Vec<f32>,
    trial: Option<Trial>,
    /// Samples until the detector counts again.
    rest: usize,
    last_audio: Instant,
}

struct Trial {
    work: Box<dyn NameTrial>,
    /// When the detector fired, in seconds from the first sample it was given.
    hit: f32,
    began: Instant,
}

impl Name {
    pub fn new(check: Box<dyn NameCheck>) -> Self {
        Self {
            check,
            waiting: None,
            again: None,
            failures: 0,
            meter: LevelMeter::default(),
            hears_itself: false,
            talked: None,
        }
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// The microphone was closed.
    pub fn close(&mut self) -> bool {
        self.waiting.take().is_some()
    }

    /// Tip is about to say this.
    pub fn will_say(&mut self, text: &str) {
        self.hears_itself |= text.to_lowercase().contains("tippamitt");
    }

    /// How long the worker may sleep.
    pub fn pace(&self, now: Instant) -> Duration {
        match (&self.waiting, self.again) {
            (Some(w), _) if w.trial.is_some() => super::TICK,
            (Some(_), _) => PACE,
            (None, Some(again)) => again.saturating_duration_since(now).max(super::TICK),
            (None, None) => super::TICK,
        }
    }

    fn may_open(&self, now: Instant) -> bool {
        self.waiting.is_none() && self.again.is_none_or(|at| now >= at)
    }

    fn put_off(&mut self, now: Instant, why: &VoiceError) {
        let wait = RETRIES[self.failures.min(RETRIES.len() - 1)];
        // Nobody asked for anything just now, so nobody is told.
        if self.failures == 0 {
            tracing::warn!(error = %why, "cannot listen for the name, trying again later");
        }
        self.failures += 1;
        self.again = Some(now + wait);
    }

    fn follow_own_voice(&mut self, talking: bool, now: Instant) {
        if talking {
            self.talked = Some(now);
        } else if self.talked.is_none_or(|at| now.duration_since(at) >= ECHO) {
            self.hears_itself = false;
        }
    }
}

impl Waiting {
    /// Gives the detector what is new. Returns whether it heard something that counts.
    fn listen(&mut self) -> bool {
        let mut hit = false;
        let whole = self.pending.len() / BLOCK * BLOCK;
        let (hops, _) = self.pending[..whole].as_chunks::<BLOCK>();
        for hop in hops {
            let sure = self.wake.hear(hop);
            self.rest = self.rest.saturating_sub(BLOCK);
            if self.rest == 0 && sure.is_some_and(|s| s > MIGHT) {
                self.rest = samples(REST);
                hit = true;
            }
        }
        if let Some(trial) = &mut self.trial {
            trial.work.feed(&self.pending[..whole]);
        }
        self.sound.extend(self.pending.drain(..whole));
        if self.trial.is_none() {
            let extra = self.sound.len().saturating_sub(samples(KEPT));
            self.sound.drain(..extra);
        }
        hit
    }

    /// The sound right behind the name, once it is sure that it was the name.
    fn judge(&mut self, now: Instant) -> Option<Vec<f32>> {
        let trial = self.trial.as_mut()?;
        let verdict = match trial.work.poll() {
            Verdict::Open if now.duration_since(trial.began) >= TRIAL_LIMIT => Verdict::Other,
            verdict => verdict,
        };
        let end = match verdict {
            Verdict::Open => return None,
            Verdict::Name { end }
                if (trial.hit - BEFORE_HIT..=trial.hit + AFTER_HIT).contains(&end) =>
            {
                Some(end)
            }
            Verdict::Name { .. } | Verdict::Other => None,
        };
        self.trial = None;
        let from = ((end? - OVERLAP).max(0.0) * RATE as f32) as usize;
        Some(self.sound.iter().skip(from).copied().collect())
    }
}

impl Engine {
    /// `None` stops waiting for good. Nobody is waited for while the microphone is off.
    pub fn wait_for_name(&mut self, check: Option<Box<dyn NameCheck>>) {
        let check = check.filter(|_| self.hearing.is_on());
        match (&self.name, check) {
            (Some(_), Some(_)) | (None, None) => {}
            (None, Some(check)) => self.name = Some(Name::new(check)),
            (Some(name), None) => {
                if name.is_waiting() {
                    self.close_mic();
                }
                self.name = None;
            }
        }
    }

    /// Opens the microphone for the name. Only when nothing else is going on.
    pub(super) fn begin_waiting(&mut self, now: Instant) {
        if !self.name.as_ref().is_some_and(|n| n.may_open(now)) {
            return;
        }
        let opened = self.open_input(true).and_then(|format| {
            Ok(Waiting {
                front: FrontEnd::new(format, Way::default())?,
                wake: Wake::new()
                    .ok_or_else(|| VoiceError::Recognition("the detector is damaged".into()))?,
                sound: VecDeque::new(),
                pending: Vec::new(),
                trial: None,
                rest: 0,
                last_audio: now,
            })
        });
        let Some(name) = &mut self.name else { return };
        match opened {
            Ok(waiting) => {
                (name.waiting, name.again, name.failures) = (Some(waiting), None, 0);
                self.emit(VoiceEvent::NameWatch { on: true });
                self.show_mic();
            }
            Err(e) => {
                name.put_off(now, &e);
                self.close_mic();
            }
        }
    }

    /// The part of `tick` for this. `played` is what the loudspeaker played since the last one.
    pub(super) fn listen_for_name(&mut self, played: &[f32], now: Instant) {
        let talking = self.parts.speaker.talking();
        let echo = self.echo();
        let Some(name) = &mut self.name else { return };
        name.follow_own_voice(talking, now);
        let Some(waiting) = &mut name.waiting else {
            return;
        };
        if echo != Echo::None {
            waiting.front.played(played, echo);
        }
        let mut raw = std::mem::take(&mut self.raw);
        raw.clear();
        let read = self.parts.input.read(&mut raw);
        if !raw.is_empty() {
            waiting.last_audio = now;
        }
        let mut heard = Heard::default();
        let cleaned = waiting
            .front
            .process(&raw, echo, false, &name.meter, &mut heard);
        waiting.pending.append(&mut heard.clean);
        self.raw = raw;
        let stalled = now.duration_since(waiting.last_audio) >= STALL;
        let lost = read.and(cleaned).err();
        if let Some(e) = lost.or_else(|| stalled.then_some(VoiceError::DeviceLost)) {
            name.put_off(now, &e);
            return self.close_mic();
        }
        // A quieter microphone has come, or this one has become a Bluetooth one's neighbour. Opened again by `settle`.
        if waiting.trial.is_none() && self.parts.input.moved() {
            return self.close_mic();
        }

        let hit = waiting.listen();
        if hit && waiting.trial.is_none() && !name.hears_itself {
            let sound = waiting.sound.make_contiguous();
            match name.check.begin(sound) {
                Ok(work) => {
                    waiting.trial = Some(Trial {
                        work,
                        hit: duration(sound.len()).as_secs_f32(),
                        began: now,
                    });
                    tracing::debug!("that might have been the name");
                }
                Err(e) => tracing::warn!(error = %e, "the name cannot be checked"),
            }
        }
        if let Some(rest) = waiting.judge(now)
            && let Some(Waiting { front, .. }) = name.waiting.take()
        {
            tracing::debug!("it was the name");
            self.emit(VoiceEvent::NameWatch { on: false });
            self.emit(VoiceEvent::Called);
            self.take_over(front, rest, now);
        }
    }

    /// The same microphone listens to the request now.
    fn take_over(&mut self, front: FrontEnd, rest: Vec<f32>, now: Instant) {
        self.hush();
        self.ending = None;
        self.parts.activity.reset();
        let mut listening = self.listening(Mode::HandsFree, front, now);
        listening.pending = Heard {
            sound: rest.clone(),
            clean: rest,
        };
        (listening.is_called, listening.asked) = (true, true);
        self.listening = Some(listening);
        if let Err(e) = self.digest(now) {
            self.fail(&e);
        }
    }
}
