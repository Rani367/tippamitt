//! The microphone and the words that come from it.

use super::{Core, Desk, lock, name::Waiting, shelf, words};
use crate::{backend::Origin, sounds::Tap, types::Signal};
use contract::{
    ui::{Permission, UiCommand, UiEvent},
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
    /// Whatever was said is to be dropped. The voice session may still be reporting it, until it opens again.
    deaf: bool,
    /// Waiting for the name, between the times of listening.
    pub name: Waiting,
}

impl Default for Talk {
    fn default() -> Self {
        Self {
            number: 0,
            stage: Stage::Closed,
            mode: Mode::PushToTalk,
            single: false,
            unasked: false,
            deaf: false,
            name: Waiting::default(),
        }
    }
}

impl Talk {
    pub fn is_closed(&self) -> bool {
        self.stage == Stage::Closed
    }

    /// The talk key may be down.
    pub fn holds_key(&self) -> bool {
        !self.is_closed() && self.mode == Mode::PushToTalk
    }

    /// The name was heard, and the microphone that was open for it now listens to the person. False if the shortcut came at
    /// the same moment: then its own microphone is about to open, and this one to close.
    fn is_called(&mut self, hands_free: bool) -> bool {
        if !self.is_closed() || !self.name.has_microphone {
            return false;
        }
        self.name.has_microphone = false;
        self.number += 1;
        (self.stage, self.mode) = (Stage::Open, Mode::HandsFree);
        (self.single, self.unasked, self.deaf) = (!hands_free, false, false);
        true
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
        self.tap(desk, Tap::Listening);
        self.open_microphone(desk);
    }

    /// In hands-free mode a question can be answered by simply speaking, also after a long task.
    pub(super) fn listen_for_answer(self: &Arc<Self>, desk: &mut Desk) {
        let hands_free = lock(&self.settings).hands_free;
        if hands_free && desk.by_voice && desk.talk.is_closed() && !desk.practice {
            desk.talk.mode = Mode::HandsFree;
            (desk.talk.single, desk.talk.unasked) = (false, true);
            self.open_microphone(desk);
        }
    }

    /// Opens it after the tap has died away, with the names that are on screen now if they are there in time.
    fn open_microphone(self: &Arc<Self>, desk: &mut Desk) {
        desk.talk.number += 1;
        desk.talk.stage = Stage::Opening { finish: false };
        self.watch_person(desk);
        let (number, quiet) = (desk.talk.number, desk.loud_until);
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
        let (words, mode) = (desk.words.clone(), desk.talk.mode);
        let started = self.with_voice(|voice| {
            voice.set_vocabulary(words)?;
            voice.start(mode)?;
            if finish { voice.finish() } else { Ok(()) }
        });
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
        let (shelf, apps) = (self.shelf.clone(), self.app_names.get().cloned());
        spawn_blocking(move || {
            let mut names = shelf::names(&*shelf);
            // The list of apps takes too long to read here, and is there from the start.
            names.extend(apps.unwrap_or_default());
            words::gather(&*perceive, &gate, &names)
        })
    }

    /// Learns the names of the apps, once.
    pub(super) fn look_for_words_later(self: &Arc<Self>) {
        let core = self.clone();
        self.runtime.spawn_blocking(move || {
            let apps = core.perceive.installed_apps().unwrap_or_default();
            // Whoever speaks Hebrew says "פתקים", also on a Mac in English.
            let abroad = core.perceive.other_names();
            let names: Vec<String> = apps.into_iter().chain(abroad).map(|a| a.name).collect();
            let mut desk = lock(&core.desk);
            if desk.words.is_empty() {
                desk.words.clone_from(&names);
            }
            let _ = core.app_names.set(names);
        });
    }

    /// The key is up. What was said still counts.
    pub(super) fn finish_listening(&self, desk: &mut Desk) {
        match &mut desk.talk.stage {
            Stage::Closed => {}
            Stage::Opening { finish } => *finish = true,
            Stage::Open => {
                self.with_voice(VoiceSession::finish);
            }
        }
    }

    /// Whatever was said is dropped.
    pub(super) fn close_microphone(&self, desk: &mut Desk) {
        desk.talk.number += 1;
        desk.talk.stage = Stage::Closed;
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
        // The tour never waits for the name.
        self.wait_or_not(desk);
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
            VoiceEvent::Language { .. }
                | VoiceEvent::Partial { .. }
                | VoiceEvent::Paused { .. }
                | VoiceEvent::Resumed
                | VoiceEvent::BargeIn
                | VoiceEvent::Final { .. }
        );
        if desk.talk.deaf && is_speech {
            // The recogniser works on its own thread, and this was on its way when the person stopped.
            return;
        }
        match &event {
            // Nobody speaks up yet, so this is nothing for the harness. The microphone is open all the same, and the pages
            // say so.
            VoiceEvent::NameWatch { on } => {
                desk.talk.name.on = *on;
                let off = desk.talk.name.off();
                return self.publish(desk, UiEvent::NameWatch { on: *on, off });
            }
            VoiceEvent::Mic { open } if desk.talk.name.takes_microphone(*open) => {
                return self.publish(desk, UiEvent::Microphone { open: *open });
            }
            VoiceEvent::Called => return self.called(desk),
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
                desk.talk.stage = Stage::Closed;
                self.watch_person(desk);
            }
            _ => {}
        }
        if desk.practice {
            return self.rehearsed(desk, event);
        }
        match &event {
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
        if idle && desk.director.in_task() {
            self.listen_for_answer(desk);
        }
    }

    /// The name was heard. The same as pressing the shortcut, only that the microphone is open already and nobody will let
    /// go of a key.
    fn called(self: &Arc<Self>, desk: &mut Desk) {
        if desk.practice {
            // The tour began at the same moment.
            self.with_voice(VoiceSession::stop);
            return;
        }
        let hands_free = lock(&self.settings).hands_free;
        if !desk.talk.is_called(hands_free) {
            return;
        }
        self.watch_person(desk);
        self.brain.wake();
        self.harness.command(UiCommand::StartListening);
        self.show_microphone(desk, true);
        self.harness.voice(VoiceEvent::Mic { open: true });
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

    /// While the microphone is open. The last one is silent.
    async fn show_levels(&self) {
        let Some(meter) = lock(&self.voice).as_ref().map(VoiceSession::meter) else {
            return;
        };
        while self.mic.load(Ordering::SeqCst) {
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
            voice.use_phonon(super::ears::better_voice(&self.library));
            voice.use_models(Some(super::ears::files(&self.library, &self.places)))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting() -> Talk {
        let mut talk = Talk::default();
        talk.name.on = true;
        assert!(talk.name.takes_microphone(true));
        talk
    }

    #[test]
    fn the_name_is_the_same_as_the_shortcut_without_a_key() {
        for hands_free in [false, true] {
            let mut talk = waiting();
            talk.deaf = true;
            let before = talk.number;
            talk.name.on = false;
            assert!(talk.is_called(hands_free));
            assert_eq!((talk.stage, talk.mode), (Stage::Open, Mode::HandsFree));
            assert_eq!(talk.single, !hands_free, "one request, unless hands-free");
            assert!(!talk.deaf && !talk.unasked && !talk.holds_key());
            assert!(talk.number > before, "an older start is out of date");
            assert!(
                !talk.name.takes_microphone(false),
                "when it closes, the person's own listening is over"
            );
        }
    }

    #[test]
    fn the_shortcut_wins_over_the_name() {
        let mut talk = waiting();
        talk.stage = Stage::Opening { finish: false };
        assert!(!talk.is_called(false));
        assert_eq!(talk.stage, Stage::Opening { finish: false });
        assert!(talk.name.takes_microphone(false), "the quiet one closes");
        talk.name.on = false;
        assert!(!talk.name.takes_microphone(true), "and this is the other");
        assert!(!Talk::default().is_called(false));
    }
}
