//! The microphone and the words that come from it.

use super::{Core, Desk, lock, name::Waiting, shelf, words};
use crate::{backend::Origin, sounds::Ear, types::Signal};
use contract::{
    say,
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
/// How often to look whether Tip is still on screen while the microphone is open.
const GLANCE: Duration = Duration::from_millis(250);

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

/// How somebody is listened to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner {
    mode: Mode,
    single: bool,
}

/// The microphone stays open for whatever comes next.
const HANDS_FREE: Manner = Manner {
    mode: Mode::HandsFree,
    single: false,
};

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
    /// The person has asked to be heard, and has not said it yet.
    pressed: bool,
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
            pressed: false,
            by_key: false,
            announced: false,
            deaf: false,
            is_ending: false,
            is_owed: false,
            name: Waiting::default(),
        }
    }
}

impl Talk {
    pub fn is_closed(&self) -> bool {
        self.stage == Stage::Closed
    }

    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// As [`Self::manner`], once it is really open.
    pub fn manner_if_open(&self) -> Option<Manner> {
        self.manner().filter(|_| self.stage == Stage::Open)
    }

    /// The person has just asked to be heard, and the rest of the app may not know it yet.
    pub fn is_beginning(&self) -> bool {
        matches!(self.stage, Stage::Opening { .. }) && !self.unasked
    }

    /// How it would have to open again to go on. `None` if they are not listened to, or were just finished.
    pub fn manner(&self) -> Option<Manner> {
        let goes_on = match self.stage {
            Stage::Closed => false,
            Stage::Opening { finish } => !finish,
            Stage::Open => !self.is_ending,
        };
        goes_on.then_some(Manner {
            mode: self.mode,
            single: self.single,
        })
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

    /// This is still about the listening before: they called him again while the voice session was closing it.
    fn is_late(&self, event: &VoiceEvent) -> bool {
        match self.stage {
            Stage::Closed => false,
            Stage::Opening { .. } => {
                matches!(event, VoiceEvent::Final { .. } | VoiceEvent::Ended { .. })
            }
            // Whatever stops one closes it here first.
            Stage::Open => matches!(
                event,
                VoiceEvent::Ended {
                    reason: EndedReason::Stopped
                }
            ),
        }
    }

    /// The first words of another request, while the microphone was open anyway. Words during a task are for that task.
    fn begins_next(&self, phase: Phase, words: &[&str]) -> bool {
        let between = matches!(phase, Phase::Resting | Phase::Done | Phase::Stuck);
        between
            && !self.announced
            && !self.is_closed()
            && words.iter().any(|w| !w.trim().is_empty())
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
        (self.by_key, self.is_ending, self.is_owed) = (false, false, false);
        self.pressed = true;
        true
    }
}

fn words_of(event: &VoiceEvent) -> Option<String> {
    match event {
        VoiceEvent::Partial {
            committed,
            tentative,
        } => Some(format!("{committed}{tentative}")),
        VoiceEvent::Final { text } => Some(text.clone()),
        _ => None,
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
        let from_page = from == Origin::Page;
        let key = !from_page && !hands_free;
        desk.talk.mode = if key {
            Mode::PushToTalk
        } else {
            Mode::HandsFree
        };
        desk.talk.single = !key && (!hands_free || desk.practice);
        (desk.talk.unasked, desk.talk.pressed) = (false, true);
        desk.talk.by_key = from == Origin::Shortcut;
        // Whoever presses the key wants to speak at once, and the microphone never waits for a sound. The hollow is the
        // answer. After a click there is time for one.
        let mut from = Instant::now();
        if from_page {
            let cue = desk.cues.wakes(from);
            self.play(desk, cue);
            from = desk.words_from;
        }
        self.open_microphone(desk, from);
    }

    /// In hands-free mode a question can be answered by simply speaking, also after a long task.
    pub(super) fn listen_for_answer(self: &Arc<Self>, desk: &mut Desk) {
        let hands_free = lock(&self.settings).hands_free && self.hearing.may_open();
        if hands_free
            && desk.by_voice
            && !desk.practice
            && desk.talk.may_open_for_answer()
            && !self.waits_for_film(desk, HANDS_FREE)
        {
            self.listen_again(desk, HANDS_FREE, true);
        }
    }

    /// They have pressed the microphone button while something stands open that must not go for it, such as a question.
    pub(super) fn listen_beside(self: &Arc<Self>, desk: &mut Desk) {
        let single = !lock(&self.settings).hands_free;
        self.listen_again(
            desk,
            Manner {
                single,
                ..HANDS_FREE
            },
            true,
        );
        desk.talk.pressed = true;
    }

    /// Nobody has pressed the talk key for it. The sound of a question is one that an open microphone may hear. `unasked`:
    /// something stands open or goes on, and would not if the harness took this for them speaking up.
    pub(super) fn listen_again(self: &Arc<Self>, desk: &mut Desk, manner: Manner, unasked: bool) {
        (desk.talk.mode, desk.talk.single) = (manner.mode, manner.single);
        (desk.talk.unasked, desk.talk.pressed) = (unasked, !unasked);
        desk.talk.by_key = false;
        self.open_microphone(desk, Instant::now());
    }

    /// Opens it at this time, with the names that are on screen now if they are there soon after.
    fn open_microphone(self: &Arc<Self>, desk: &mut Desk, from: Instant) {
        desk.talk.number += 1;
        desk.talk.stage = Stage::Opening { finish: false };
        (desk.talk.is_ending, desk.talk.is_owed) = (false, false);
        self.forget_film(desk);
        self.follow_work(desk);
        self.watch_film(desk);
        let number = desk.talk.number;
        self.sounds.ear(Ear::Opening);
        let core = self.clone();
        self.runtime.spawn(async move {
            let mut names = core.look_for_words();
            let patience = from
                .saturating_duration_since(Instant::now())
                .max(NAMES_PATIENCE);
            let found = tokio::time::timeout(patience, &mut names).await;
            tokio::time::sleep_until(from.into()).await;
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
        let was_open = self.mic.load(Ordering::SeqCst);
        let started = self.with_voice(|voice| {
            voice.set_vocabulary(words)?;
            if unasked {
                // The question may still be read out.
                voice.join(mode)?;
            } else {
                voice.start(mode)?;
            }
            if finish { voice.finish() } else { Ok(()) }
        });
        if started {
            self.leave_with_tip(&desk);
            if was_open && !unasked && !desk.practice {
                // Nothing opens now that could tell the harness that they are being heard.
                self.harness.voice(VoiceEvent::Mic { open: true });
            }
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

    /// A microphone that stays open for the next request does so only while Tip is on screen.
    fn leave_with_tip(self: &Arc<Self>, desk: &Desk) {
        let Talk {
            number,
            mode,
            single,
            unasked,
            ..
        } = desk.talk;
        if mode == Mode::HandsFree && !single && !desk.practice {
            let core = self.clone();
            // Opened beside something that stands open, he is there already, and may leave before the first glance.
            let visit = Visit {
                was_there: unasked,
                ..Visit::default()
            };
            self.runtime
                .spawn(async move { core.close_when_tip_leaves(number, visit).await });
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

    /// The key turned out to be held, so it decides when the person is finished, and not a pause.
    pub(super) fn hold(&self, desk: &mut Desk) {
        if !desk.talk.by_key || desk.talk.mode == Mode::PushToTalk || desk.talk.is_closed() {
            return;
        }
        desk.talk.mode = Mode::PushToTalk;
        // One that is still opening starts that way.
        if desk.talk.stage == Stage::Open {
            self.with_voice(VoiceSession::hold);
        }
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
        self.rest.need(desk.need());
        self.with_voice(VoiceSession::stop);
        self.ear_is_closed();
    }

    /// They have pressed something, which takes the place of what they were saying. A hands-free microphone stays open for
    /// the next request.
    pub(super) fn pressed_instead(&self, desk: &mut Desk) {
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

    pub(super) fn practised(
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
                | VoiceEvent::Final { .. }
        );
        if desk.talk.deaf && is_speech {
            // The recogniser works on its own thread, and this was on its way when the person stopped.
            return;
        }
        if is_speech && !desk.practice && self.is_the_film(desk) {
            return;
        }
        // Others have been talking all the time, and these are more words of theirs.
        if let Some(words) = words_of(&event)
            && !desk.practice
            && desk.talk.begins_next(desk.director.phase(), &[&words])
            && !self.harness.may_begin_with(&words)
        {
            return;
        }
        if !self.hearing.may_open() {
            return self.heard_after_all(desk, event);
        }
        // What they left in the field may have been "stop".
        let has_left_words = desk.writing.has_left_words() && desk.director.has_work();
        if matches!(event, VoiceEvent::Final { .. } | VoiceEvent::Ended { .. }) {
            desk.talk.announced = false;
            if !desk.talk.is_late(&event) {
                (desk.talk.by_key, desk.talk.pressed) = (false, false);
            } else if matches!(event, VoiceEvent::Ended { .. }) {
                return;
            }
        }
        let mut is_owed = false;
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
            VoiceEvent::Talking { on } => self.sounds.tip(*on),
            VoiceEvent::Mic { open } => {
                desk.talk.deaf &= !open;
                self.show_microphone(desk, *open);
                // The harness takes an opening microphone for the person speaking up, and would drop the question or the work.
                // It also opens again by itself, when somebody puts on headphones.
                if *open && (desk.talk.unasked || !desk.talk.pressed) {
                    return;
                }
            }
            VoiceEvent::Final { .. } if desk.talk.single => {
                desk.talk.is_ending = desk.talk.stage == Stage::Open;
                self.with_voice(VoiceSession::finish);
            }
            // Starting again replaces the end, so this is about the last start.
            VoiceEvent::Ended { .. } if desk.talk.stage == Stage::Open => {
                is_owed = desk.talk.ended();
                self.ear_is_closed();
                self.follow_work(desk);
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
                // If he could not wake up while they spoke, he tries once more.
                self.brain.wake();
                if !desk.director.in_task() {
                    desk.retry = Retry::Ask(text.clone());
                }
            }
            // Taken away since the last look. They can type, and that is all there is to say.
            VoiceEvent::Failed {
                kind: VoiceFailure::MicrophoneAccess,
                ..
            } => return self.is_kept_out(desk),
            // The key was pressed and nothing was said. That needs no message, and `Ended` follows.
            VoiceEvent::Failed {
                kind: VoiceFailure::NothingHeard,
                ..
            } if !desk.director.in_task() => return,
            VoiceEvent::Failed { .. } if !desk.director.in_task() => desk.retry = Retry::Listen,
            _ => {}
        }
        let event = match event {
            VoiceEvent::Ended { .. } if has_left_words => {
                desk.writing.say_why();
                VoiceEvent::Ended {
                    reason: EndedReason::Failed,
                }
            }
            event => event,
        };
        let idle = matches!(
            event,
            VoiceEvent::Ended {
                reason: EndedReason::Idle
            }
        );
        self.harness.voice(event);
        // "Stop" has to work for as long as Tip does, also after a press that no words followed.
        let is_asked = desk.director.phase() == Phase::Asking;
        if (idle && desk.director.has_work()) || (is_owed && is_asked) {
            self.listen_for_answer(desk);
        }
    }

    /// The microphone is off by now, and this was still on its way. It must not disturb what they write.
    fn heard_after_all(self: &Arc<Self>, desk: &mut Desk, event: VoiceEvent) {
        match event {
            VoiceEvent::NameWatch { on } => {
                desk.talk.name.on = on;
                self.publish(desk, UiEvent::NameWatch { on, off: None });
            }
            VoiceEvent::Mic { open } => {
                desk.talk.name.takes_microphone(false);
                self.show_microphone(desk, open);
            }
            VoiceEvent::Talking { on } => self.sounds.tip(on),
            VoiceEvent::Ended { .. } => self.ear_is_closed(),
            // It could not be switched off, which nobody may keep from them.
            VoiceEvent::Failed {
                kind: VoiceFailure::Microphone,
                ..
            } => self.harness.voice(event),
            _ => {}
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
        self.forget_film(desk);
        self.watch_film(desk);
        self.follow_work(desk);
        self.brain.wake();
        self.harness.command(UiCommand::StartListening);
        self.show_microphone(desk, true);
        self.harness.voice(VoiceEvent::Mic { open: true });
        self.leave_with_tip(desk);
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
                if kind != VoiceFailure::NothingHeard {
                    let permission =
                        (kind == VoiceFailure::MicrophoneAccess).then_some(Permission::Microphone);
                    self.publish(
                        desk,
                        UiEvent::Problem {
                            title: say!("I could not hear you"),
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

    /// macOS does not let us have the microphone. The field is there all the same, and its button says that it is off.
    fn is_kept_out(self: &Arc<Self>, desk: &mut Desk) {
        self.access.store(false, Ordering::SeqCst);
        self.follow_microphone(desk);
        self.look_again.notify_one();
    }

    fn show_microphone(self: &Arc<Self>, desk: &mut Desk, open: bool) {
        self.mic.store(open, Ordering::SeqCst);
        self.sounds.ear(if open { Ear::Open } else { Ear::Closed });
        self.publish(desk, UiEvent::Microphone { open });
        if open {
            let core = self.clone();
            self.runtime.spawn(async move { core.show_levels().await });
        }
    }

    /// For one that never opened. An open one says itself when it is closed.
    fn ear_is_closed(&self) {
        if !self.mic.load(Ordering::SeqCst) {
            self.sounds.ear(Ear::Closed);
        }
    }

    /// Hands-free listening ends when Tip leaves the screen after a request. Nobody should be heard by somebody they
    /// cannot see.
    async fn close_when_tip_leaves(self: Arc<Self>, number: u64, mut visit: Visit) {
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
                self.follow_work(&desk);
            }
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

    /// Uses the voice files that are here. The session checks each one, and does without those it does not like. While the
    /// microphone is off none is needed for listening, and what is in use already goes with the rest of the memory.
    pub(super) fn use_voice_files(&self) {
        #[cfg(feature = "parakeet")]
        self.with_voice(|voice| {
            voice.use_phonon(super::ears::better_voice(&self.library));
            if !self.hearing.is_on() {
                return Ok(());
            }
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
            assert!(!talk.deaf && !talk.unasked && !talk.by_key);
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
    fn the_end_of_the_listening_before_is_not_the_end_of_this_one() {
        let at = |stage| Talk {
            stage,
            ..Talk::default()
        };
        let ended = |reason| VoiceEvent::Ended { reason };
        let last = VoiceEvent::Final { text: "hi".into() };
        for finish in [false, true] {
            let opening = at(Stage::Opening { finish });
            assert!(opening.is_late(&ended(EndedReason::Stopped)));
            assert!(opening.is_late(&ended(EndedReason::Finished)));
            assert!(opening.is_late(&last));
            assert!(!opening.is_late(&VoiceEvent::Mic { open: false }));
        }
        let open = at(Stage::Open);
        assert!(open.is_late(&ended(EndedReason::Stopped)));
        for reason in [
            EndedReason::Finished,
            EndedReason::Idle,
            EndedReason::Failed,
        ] {
            assert!(!open.is_late(&ended(reason)), "{reason:?}");
        }
        assert!(!open.is_late(&last));
        assert!(!at(Stage::Closed).is_late(&ended(EndedReason::Stopped)));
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
}
