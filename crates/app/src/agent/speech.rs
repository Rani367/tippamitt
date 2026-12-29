//! The microphone and the words that come from it.

use super::{Core, Desk, lock, words};
use crate::{backend::Origin, sounds::Tap, types::Signal};
use contract::{
    ui::{Permission, Phase, UiCommand, UiEvent},
    voice::{EndedReason, VoiceEvent, VoiceFailure},
};
use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
use tokio::task::{JoinHandle, spawn_blocking};
use voice::{Mode, VoiceSession};

/// How long the microphone waits for a fresh list of names. People need longer than this to begin to speak.
const NAMES_PATIENCE: Duration = Duration::from_millis(60);
/// About sixty times a second.
const TICK: Duration = Duration::from_millis(16);
/// The microphone waits this long at most for the sound that announces it. Longer, and the first word is cut off.
const LONGEST_TAP: Duration = Duration::from_millis(180);
/// How often to look whether Tip is still on screen while the microphone is open.
const GLANCE: Duration = Duration::from_millis(250);
/// A tap that had to wait longer than this for the microphone to close would only confuse.
const OWED: Duration = Duration::from_secs(1);

/// What "Try again" means when nothing runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Retry {
    #[default]
    Nothing,
    /// The words never arrived.
    Listen,
    Ask(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Closed,
    /// About to open, unless the number has moved on. `finish` if the key is up already.
    Opening {
        finish: bool,
    },
    Open,
}

/// One time of listening, from the wish for it to its end.
#[derive(Debug)]
pub struct Talk {
    number: u64,
    stage: Stage,
    mode: Mode,
    /// Nobody will let go of a key, and the microphone should not stay open: it closes after the first request.
    single: bool,
    /// Tip opened the microphone by itself, which is not the person speaking up.
    unasked: bool,
    /// It began with the talk key, which may still be down.
    by_key: bool,
    /// The harness knows that the person has begun the next request.
    announced: bool,
    /// Whatever was said is to be dropped. The voice session may still be reporting it, until it opens again.
    deaf: bool,
    /// The person has ended it, and the voice session has not said so yet.
    is_ending: bool,
    /// Tip asked something in that moment, so it opens again for the answer.
    is_owed: bool,
}

impl Default for Talk {
    fn default() -> Self {
        Self {
            number: 0,
            stage: Stage::Closed,
            mode: Mode::PushToTalk,
            single: false,
            unasked: false,
            by_key: false,
            announced: false,
            deaf: false,
            is_ending: false,
            is_owed: false,
        }
    }
}

impl Talk {
    pub fn is_closed(&self) -> bool {
        self.stage == Stage::Closed
    }

    /// Tip has asked something. Whether the microphone can open for the answer now. If it is just closing, that is made up
    /// for in [`Self::ended`].
    fn may_open_for_answer(&mut self) -> bool {
        self.is_owed = self.is_ending && !self.is_closed();
        self.is_closed()
    }

    /// The voice session is done. Whether it has to open again, because a question came while it was closing.
    fn ended(&mut self) -> bool {
        self.stage = Stage::Closed;
        self.is_ending = false;
        std::mem::take(&mut self.is_owed)
    }

    /// The first words of another request, while the microphone was open anyway. Words during a task are for that task.
    fn begins_next(&self, phase: Phase, words: &[&str]) -> bool {
        let between = matches!(phase, Phase::Resting | Phase::Done | Phase::Stuck);
        between
            && !self.announced
            && !self.is_closed()
            && words.iter().any(|w| !w.trim().is_empty())
    }

    /// The talk key may be down. It repeats like any other key, which must not count as taking over.
    pub fn holds_key(&self) -> bool {
        !self.is_closed() && (self.mode == Mode::PushToTalk || self.by_key)
    }
}

/// Whether Tip has been on screen, and has left.
#[derive(Default)]
struct Visit {
    was_there: bool,
    /// He has listened since the key went down.
    listened: bool,
}

impl Visit {
    fn is_over(&mut self, phase: Phase) -> bool {
        self.was_there |= phase != Phase::Resting;
        self.listened |= phase == Phase::Listening;
        self.was_there && phase == Phase::Resting
    }
}

impl Core {
    /// The person wants to speak. Letting go of the key ends it, or a silence when there is no key to let go of.
    pub(super) fn listen(self: &Arc<Self>, desk: &mut Desk, from: Origin) {
        let hands_free = lock(&self.settings).hands_free;
        let key = from == Origin::Shortcut && !hands_free;
        desk.talk.mode = if key {
            Mode::PushToTalk
        } else {
            Mode::HandsFree
        };
        desk.talk.single = !key && (!hands_free || desk.practice);
        desk.talk.unasked = false;
        desk.talk.by_key = from == Origin::Shortcut;
        self.tap(desk, Tap::Listening);
        self.open_microphone(desk);
    }

    /// In hands-free mode a question can be answered by simply speaking, also after a long task.
    pub(super) fn listen_for_answer(self: &Arc<Self>, desk: &mut Desk) {
        let hands_free = lock(&self.settings).hands_free;
        if hands_free && desk.by_voice && !desk.practice && desk.talk.may_open_for_answer() {
            desk.talk.mode = Mode::HandsFree;
            (desk.talk.single, desk.talk.unasked) = (false, true);
            desk.talk.by_key = false;
            self.open_microphone(desk);
        }
    }

    /// Opens it after the tap, with the names that are on screen now if they are there in time.
    fn open_microphone(self: &Arc<Self>, desk: &mut Desk) {
        desk.talk.number += 1;
        desk.talk.stage = Stage::Opening { finish: false };
        (desk.talk.is_ending, desk.talk.is_owed) = (false, false);
        self.watch_person(desk);
        let number = desk.talk.number;
        let quiet = desk.loud_until.min(Instant::now() + LONGEST_TAP);
        let core = self.clone();
        self.runtime.spawn(async move {
            let mut names = core.look_for_words();
            let patience = quiet
                .saturating_duration_since(Instant::now())
                .max(NAMES_PATIENCE);
            let found = tokio::time::timeout(patience, &mut names).await;
            tokio::time::sleep_until(quiet.into()).await;
            let late = found.is_err();
            if let Ok(Ok(words)) = found {
                lock(&core.desk).words = words;
            }
            core.start_voice(number);
            if late && let Ok(words) = names.await {
                lock(&core.desk).words = words;
            }
        });
    }

    fn start_voice(self: &Arc<Self>, number: u64) {
        let mut desk = lock(&self.desk);
        let Stage::Opening { finish } = desk.talk.stage else {
            return;
        };
        // Stopped, or started again, in the meantime.
        if desk.talk.number != number {
            return;
        }
        desk.talk.stage = Stage::Open;
        let (words, mode, unasked) = (desk.words.clone(), desk.talk.mode, desk.talk.unasked);
        let ringing = desk.loud_until.saturating_duration_since(Instant::now());
        let started = self.with_voice(|voice| {
            voice.set_vocabulary(words)?;
            if unasked {
                // The question may still be read out.
                voice.join(mode)?;
            } else {
                voice.start(mode)?;
            }
            if !ringing.is_zero() {
                voice.sounding(ringing)?;
            }
            if finish { voice.finish() } else { Ok(()) }
        });
        if started && mode == Mode::HandsFree && !desk.talk.single && !desk.practice {
            let core = self.clone();
            self.runtime
                .spawn(async move { core.close_when_tip_leaves(number).await });
        }
        if !started {
            drop(desk);
            // Nothing else would ever end this.
            self.heard(VoiceEvent::Failed {
                kind: VoiceFailure::Internal,
                message: "Listening does not work at the moment. Type instead, or quit Tippamitt and open it again.".into(),
            });
            self.heard(VoiceEvent::Ended {
                reason: EndedReason::Failed,
            });
        }
    }

    fn look_for_words(&self) -> JoinHandle<Vec<String>> {
        let (perceive, gate) = (self.perceive.clone(), self.gate());
        let names = self.app_names.get().cloned();
        spawn_blocking(move || {
            // The list of apps takes too long to read here, and is there from the start.
            words::gather(&*perceive, &gate, &names.unwrap_or_default())
        })
    }

    /// Learns the names of the apps, once.
    pub(super) fn look_for_words_later(self: &Arc<Self>) {
        let core = self.clone();
        self.runtime.spawn_blocking(move || {
            let apps = core.perceive.installed_apps().unwrap_or_default();
            let names: Vec<String> = apps.into_iter().map(|a| a.name).collect();
            let mut desk = lock(&core.desk);
            if desk.words.is_empty() {
                desk.words.clone_from(&names);
            }
            let _ = core.app_names.set(names);
        });
    }

    /// The key is up. What was said still counts.
    pub(super) fn finish_listening(&self, desk: &mut Desk) {
        desk.talk.by_key = false;
        match &mut desk.talk.stage {
            Stage::Closed => {}
            Stage::Opening { finish } => *finish = true,
            Stage::Open => {
                desk.talk.is_ending = true;
                self.with_voice(VoiceSession::finish);
            }
        }
    }

    /// Whatever was said is dropped.
    pub(super) fn close_microphone(&self, desk: &mut Desk) {
        desk.talk.number += 1;
        desk.talk.stage = Stage::Closed;
        (desk.talk.is_ending, desk.talk.is_owed) = (false, false);
        desk.talk.deaf = true;
        self.with_voice(VoiceSession::stop);
    }

    /// Typed words take the place of spoken ones. A hands-free microphone stays open for the next request.
    pub(super) fn typed_instead(&self, desk: &mut Desk) {
        if desk.talk.mode == Mode::PushToTalk || desk.talk.single {
            self.close_microphone(desk);
        }
    }

    // The tour.

    pub(super) fn practise(self: &Arc<Self>, desk: &mut Desk, on: bool) {
        if desk.practice == on {
            return;
        }
        if desk.practice {
            self.close_microphone(desk);
            self.end_practice(desk);
        } else if !desk.director.in_task() && !desk.talk.is_closed() {
            self.close_microphone(desk);
        }
        desk.practice = on;
    }

    pub(super) fn end_practice(self: &Arc<Self>, desk: &mut Desk) {
        self.practised(desk, false, "", "", false);
    }

    fn practised(
        self: &Arc<Self>,
        desk: &mut Desk,
        listening: bool,
        committed: &str,
        tentative: &str,
        done: bool,
    ) {
        self.publish(
            desk,
            UiEvent::Practice {
                listening,
                committed: committed.into(),
                tentative: tentative.into(),
                done,
            },
        );
    }

    // What the voice session reports, on its own thread.

    pub(super) fn heard(self: &Arc<Self>, event: VoiceEvent) {
        let mut desk = lock(&self.desk);
        let desk = &mut *desk;
        let is_speech = matches!(
            event,
            VoiceEvent::Partial { .. }
                | VoiceEvent::Paused { .. }
                | VoiceEvent::Resumed
                | VoiceEvent::BargeIn
                | VoiceEvent::Final { .. }
        );
        if desk.talk.deaf && is_speech {
            // The recogniser works on its own thread, and this was on its way when the person stopped.
            return;
        }
        if matches!(event, VoiceEvent::Final { .. } | VoiceEvent::Ended { .. }) {
            (desk.talk.announced, desk.talk.by_key) = (false, false);
        }
        let mut is_owed = false;
        match &event {
            VoiceEvent::Mic { open } => {
                desk.talk.deaf &= !open;
                self.show_microphone(desk, *open);
                // The harness takes an opening microphone for the person speaking up, and would drop the question.
                if *open && desk.talk.unasked {
                    return;
                }
            }
            VoiceEvent::Final { .. } if desk.talk.single => {
                self.with_voice(VoiceSession::finish);
            }
            // Starting again replaces the end, so this is about the last start.
            VoiceEvent::Ended { .. } if desk.talk.stage == Stage::Open => {
                is_owed = desk.talk.ended();
                self.watch_person(desk);
            }
            _ => {}
        }
        if desk.practice {
            return self.rehearsed(desk, event);
        }
        match &event {
            // The next request, with nothing pressed for it. From here on it is like the first one: Tip shows that it
            // listens, and gets ready.
            VoiceEvent::Partial {
                committed,
                tentative,
            } if desk
                .talk
                .begins_next(desk.director.phase(), &[committed, tentative]) =>
            {
                desk.talk.announced = true;
                self.brain.wake();
                self.harness.command(UiCommand::StartListening);
            }
            VoiceEvent::Final { text } => {
                desk.by_voice = true;
                if !desk.director.in_task() {
                    desk.retry = Retry::Ask(text.clone());
                }
            }
            // The key was pressed and nothing was said. That needs no message, and `Ended` follows.
            VoiceEvent::Failed {
                kind: VoiceFailure::NothingHeard,
                ..
            } if !desk.director.in_task() => return,
            VoiceEvent::Failed { kind, .. } => {
                if !desk.director.in_task() {
                    desk.retry = Retry::Listen;
                }
                self.ask_for_microphone(*kind);
            }
            _ => {}
        }
        let idle = matches!(
            event,
            VoiceEvent::Ended {
                reason: EndedReason::Idle
            }
        );
        self.harness.voice(event);
        // "Stop" has to work for as long as Tip does.
        let is_asked = desk.director.phase() == Phase::Asking;
        if (idle && desk.director.in_task()) || (is_owed && is_asked) {
            self.listen_for_answer(desk);
        }
    }

    fn rehearsed(self: &Arc<Self>, desk: &mut Desk, event: VoiceEvent) {
        match event {
            VoiceEvent::Mic { open: true } => self.practised(desk, true, "", "", false),
            VoiceEvent::Partial {
                committed,
                tentative,
            } => self.practised(desk, true, &committed, &tentative, false),
            VoiceEvent::Final { text } => self.practised(desk, false, &text, "", true),
            VoiceEvent::Failed { kind, message } => {
                self.ask_for_microphone(kind);
                if kind != VoiceFailure::NothingHeard {
                    let permission =
                        (kind == VoiceFailure::MicrophoneAccess).then_some(Permission::Microphone);
                    self.publish(
                        desk,
                        UiEvent::Problem {
                            title: "I could not hear you".into(),
                            fix: message,
                            permission,
                        },
                    );
                }
            }
            VoiceEvent::Ended { .. } => self.end_practice(desk),
            _ => {}
        }
    }

    /// The first time, macOS can still ask by itself.
    fn ask_for_microphone(&self, kind: VoiceFailure) {
        use crate::types::PermissionState;
        if kind == VoiceFailure::MicrophoneAccess {
            let mac = self.mac.clone();
            self.runtime.spawn_blocking(move || {
                if mac.permissions().microphone == PermissionState::Unknown
                    && let Err(fault) = mac.request(Permission::Microphone)
                {
                    tracing::warn!("{fault}");
                }
            });
        }
    }

    fn show_microphone(self: &Arc<Self>, desk: &mut Desk, open: bool) {
        self.mic.store(open, Ordering::SeqCst);
        self.publish(desk, UiEvent::Microphone { open });
        if open {
            let core = self.clone();
            self.runtime.spawn(async move { core.show_levels().await });
        } else if let Some((tap, since)) = desk.owed.take()
            && since.elapsed() < OWED
        {
            self.tap(desk, tap);
        }
    }

    /// Hands-free listening ends when Tip leaves the screen after a request. Nobody should be heard by somebody they
    /// cannot see.
    async fn close_when_tip_leaves(self: Arc<Self>, number: u64) {
        let mut visit = Visit::default();
        loop {
            tokio::time::sleep(GLANCE).await;
            let mut desk = lock(&self.desk);
            if desk.talk.number != number || desk.talk.is_closed() || desk.practice {
                return;
            }
            let phase = desk.director.phase();
            if visit.is_over(phase) {
                return self.finish_listening(&mut desk);
            }
            // A short press never says that it is over. Once Tip works again, it is, and the person's hands count.
            if desk.talk.by_key
                && visit.listened
                && matches!(phase, Phase::Thinking | Phase::Driving)
            {
                desk.talk.by_key = false;
                self.watch_person(&desk);
            }
        }
    }

    /// While the microphone is open. The last one is silent.
    async fn show_levels(&self) {
        let Some(meter) = lock(&self.voice).as_ref().map(VoiceSession::meter) else {
            return;
        };
        let mut covered = Instant::now();
        while self.mic.load(Ordering::SeqCst) {
            // A sound that begins while the microphone is open must not pass for speech.
            let loud = lock(&self.desk).loud_until;
            if loud > covered {
                covered = loud;
                let left = loud.saturating_duration_since(Instant::now());
                self.with_voice(|voice| voice.sounding(left));
            }
            let now = meter.read();
            self.hub.signal(Signal {
                level: now.level,
                speaking: now.speaking,
                bands: now.bands.to_vec(),
            });
            tokio::time::sleep(TICK).await;
        }
        self.hub.signal(Signal {
            level: 0.0,
            speaking: false,
            bands: vec![0.0; meter.read().bands.len()],
        });
    }

    /// Uses the voice files that are here. The session checks each one, and does without those it does not like.
    pub(super) fn use_voice_files(&self) {
        #[cfg(feature = "parakeet")]
        self.with_voice(|voice| {
            voice.use_models(Some(super::ears::files(&self.library, &self.places)))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_ends_when_tip_leaves_and_not_before_he_came() {
        let mut visit = Visit::default();
        let over = [
            Phase::Resting,
            Phase::Listening,
            Phase::Thinking,
            Phase::Done,
            Phase::Resting,
        ]
        .map(|phase| visit.is_over(phase));
        assert_eq!(over, [false, false, false, false, true]);
        assert!(visit.listened);
    }

    /// Both happen within milliseconds of each other, and on a busy Mac in either order.
    #[test]
    fn a_question_that_comes_while_the_microphone_closes_opens_it_again() {
        let open = || Talk {
            stage: Stage::Open,
            mode: Mode::HandsFree,
            ..Talk::default()
        };
        let mut talk = open();
        talk.is_ending = true;
        assert!(!talk.may_open_for_answer(), "not yet");
        assert!(talk.ended() && talk.is_closed());
        assert!(talk.may_open_for_answer() && !talk.ended(), "only once");
        // Whoever closes it while a question stands does not want to be heard.
        let mut talk = open();
        assert!(!talk.may_open_for_answer());
        talk.is_ending = true;
        assert!(!talk.ended());
    }

    #[test]
    fn the_next_request_is_announced_once_and_only_between_tasks() {
        let mut talk = Talk {
            stage: Stage::Open,
            mode: Mode::HandsFree,
            ..Talk::default()
        };
        for phase in [Phase::Done, Phase::Stuck, Phase::Resting] {
            assert!(talk.begins_next(phase, &["", "open"]), "{phase:?}");
        }
        for phase in [Phase::Driving, Phase::Asking, Phase::Listening] {
            assert!(!talk.begins_next(phase, &["", "open"]), "{phase:?}");
        }
        assert!(!talk.begins_next(Phase::Done, &["", " "]), "no words yet");
        talk.announced = true;
        assert!(!talk.begins_next(Phase::Done, &["open", "Safari"]));
    }

    #[test]
    fn the_held_key_is_no_hand_on_the_mac_in_either_mode() {
        for mode in [Mode::PushToTalk, Mode::HandsFree] {
            let mut talk = Talk {
                stage: Stage::Open,
                mode,
                by_key: true,
                ..Talk::default()
            };
            assert!(talk.holds_key(), "{mode:?}");
            talk.by_key = false;
            // Without a key nobody holds one, although the microphone stays open.
            assert_eq!(talk.holds_key(), mode == Mode::PushToTalk);
            talk.stage = Stage::Closed;
            assert!(!talk.holds_key());
        }
    }
}
