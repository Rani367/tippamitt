//! For somebody who types. The field stands below everything that Tip shows, and the first letter in it closes the
//! microphone. For the harness that is somebody who has begun to speak: work rests for as long as it takes, what they send
//! steers it, and a field that is left empty changes nothing.
//!
//! What they send turns the microphone off, and only its button turns it on again. The shell keeps that with the settings,
//! and [`Core::follow_microphone`] acts on it.

use super::{Core, Desk, UNCHECKED_SHOWN, lock, speech::Manner};
use crate::{
    backend::Origin,
    types::{PermissionKind, PermissionState},
};
use contract::{
    say,
    ui::{Phase, UiCommand, UiEvent},
    voice::{EndedReason, VoiceEvent},
};
use std::sync::{Arc, atomic::Ordering};
use voice::VoiceSession;

/// What goes on in the field, as the page tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub has_keyboard: bool,
    pub has_words: bool,
}

impl Field {
    fn is_written_in(self) -> bool {
        self.has_keyboard && self.has_words
    }
}

#[derive(Debug, Default)]
pub struct Writing {
    /// Tip waits for what they write, and the harness knows it.
    pub is_open: bool,
    field: Field,
    /// Work rests only because of the letters in the field.
    by_letters: bool,
    /// How the microphone was open before the first letter.
    before: Option<Manner>,
    /// The result would have gone by now, but they have turned to the field below it.
    holds_result: bool,
    /// They have pressed the microphone button, and macOS does not let us have it yet.
    wants_microphone: bool,
    /// Why Tip is about to stop, in words for somebody who writes.
    why: Option<String>,
}

impl Writing {
    /// Somebody is typing. No microphone is open.
    pub fn is_written_in(&self) -> bool {
        self.field.is_written_in()
    }

    /// There are words in the field that nobody is going to send, as far as one can tell.
    pub fn has_left_words(&self) -> bool {
        self.field.has_words && !self.field.has_keyboard
    }

    /// Words that were never sent stop the work: one of them may have been "stop".
    pub fn say_why(&mut self) {
        self.why = Some(say!(
            "You wrote something and did not send it, so I stopped. Send it, or let me carry on."
        ));
    }

    /// The harness says it in words that are meant for somebody who spoke.
    pub fn retell(&mut self, event: UiEvent) -> UiEvent {
        match event {
            UiEvent::Say { text } => UiEvent::Say {
                text: self.why.take().unwrap_or(text),
            },
            UiEvent::Phase { .. } => {
                self.why = None;
                event
            }
            _ => event,
        }
    }
}

impl Core {
    // The field.

    /// Tip waits for what they are about to type.
    pub(super) fn begin_writing(&self, desk: &mut Desk) {
        // Loading takes a few seconds, about as long as a sentence.
        self.brain.wake();
        // Whatever was half heard is taken back.
        self.harness.voice(VoiceEvent::Partial {
            committed: String::new(),
            tentative: String::new(),
        });
        self.harness.command(UiCommand::StartListening);
        // The harness knows this as "they have begun, and I wait for as long as it takes". No microphone is open.
        self.harness.voice(VoiceEvent::Mic { open: true });
        desk.writing.is_open = true;
        self.follow_work(desk);
    }

    /// They have left the field without sending anything. A task goes on, unless there were words in the field.
    pub(super) fn end_writing(self: &Arc<Self>, desk: &mut Desk) {
        let writing = self.leave_field(desk);
        if !writing.is_open {
            return;
        }
        let has_words = writing.field.has_words;
        if has_words {
            desk.writing.say_why();
        }
        self.harness.voice(VoiceEvent::Mic { open: false });
        self.harness.voice(VoiceEvent::Ended {
            reason: if has_words {
                EndedReason::Failed
            } else {
                EndedReason::Finished
            },
        });
        self.follow_work(desk);
    }

    /// Tip has gone, and the page has put aside what stood in the field. Nothing opens the microphone by itself any more,
    /// also not a late yes of macOS.
    pub(super) fn forget_field(self: &Arc<Self>, desk: &mut Desk) {
        desk.writing.field = Field::default();
        desk.writing.before = None;
        desk.writing.wants_microphone = false;
        self.pause(desk);
    }

    /// Nobody writes any more, whatever comes next. Returns how it was.
    pub(super) fn leave_field(self: &Arc<Self>, desk: &mut Desk) -> Writing {
        let writing = std::mem::take(&mut desk.writing);
        self.pause(desk);
        writing
    }

    pub(super) fn follow_field(self: &Arc<Self>, desk: &mut Desk, now: Field) {
        if desk.practice {
            return;
        }
        let before = std::mem::replace(&mut desk.writing.field, now);
        if now.has_keyboard != before.has_keyboard && desk.director.phase() == Phase::Done {
            self.hold_result(desk, now.has_keyboard);
        }
        match (before.is_written_in(), now.is_written_in()) {
            (false, true) => self.begin_letters(desk),
            (true, false) => self.end_letters(desk),
            _ => {}
        }
    }

    /// A result does not go while they turn to the field below it.
    fn hold_result(self: &Arc<Self>, desk: &mut Desk, on: bool) {
        if on {
            // The time that was set is out of date with this.
            desk.turn += 1;
            desk.writing.holds_result = true;
        } else if std::mem::take(&mut desk.writing.holds_result) {
            self.put_away_later(desk, UNCHECKED_SHOWN);
        }
    }

    /// The first letter. In this call the microphone loses its leave, and what was half heard is dropped.
    fn begin_letters(self: &Arc<Self>, desk: &mut Desk) {
        self.brain.wake();
        desk.writing.wants_microphone = false;
        let speaks_up = desk.talk.is_beginning();
        desk.writing.before = desk.talk.manner().or(desk.film.before());
        self.pause(desk);
        if !desk.talk.is_closed() {
            self.close_microphone(desk);
        }
        match desk.director.phase() {
            // Their question or their result stays as it is until something is sent.
            Phase::Done => self.hold_result(desk, true),
            Phase::Asking | Phase::Stuck => {}
            _ if desk.writing.is_open => {}
            phase => {
                let is_work = !matches!(phase, Phase::Resting | Phase::Listening);
                desk.writing.by_letters = is_work && !speaks_up;
                self.begin_writing(desk);
            }
        }
    }

    /// The letters are gone, or whoever wrote them has. Everything is as it was before the first one.
    fn end_letters(self: &Arc<Self>, desk: &mut Desk) {
        self.pause(desk);
        let by_letters = std::mem::take(&mut desk.writing.by_letters);
        let before = desk.writing.before.take();
        let goes_on = by_letters && !desk.writing.field.has_words;
        if goes_on {
            let field = desk.writing.field;
            self.end_writing(desk);
            desk.writing.field = field;
        }
        if let Some(manner) = before {
            desk.writing.is_open = false;
            // Work that goes on says so in a moment, and until then he still seems to wait for them.
            let unasked = goes_on || desk.director.phase() != Phase::Listening;
            self.listen_again(desk, manner, unasked);
        }
    }

    /// Nobody gets leave to open the microphone while somebody types.
    fn pause(self: &Arc<Self>, desk: &mut Desk) {
        self.hearing.pause(desk.writing.is_written_in());
        self.wait_or_not(desk);
    }

    // The microphone.

    /// Whether macOS lets us have the microphone, as far as is known.
    pub(super) fn has_microphone(&self) -> bool {
        self.access.load(Ordering::SeqCst)
    }

    /// The person or macOS has turned it on or off. Off takes effect in this call.
    pub(super) fn follow_microphone(self: &Arc<Self>, desk: &mut Desk) {
        let on = !lock(&self.settings).microphone_off && self.has_microphone();
        if self.hearing.is_on() == on {
            return;
        }
        self.hearing.set(on);
        if !on {
            self.write_instead(desk);
        }
        self.with_voice(VoiceSession::follow_hearing);
        self.use_voice_files();
        self.library.follow_hearing();
    }

    /// The microphone closes in the middle of listening, and what was half said leads to nothing. The field stays.
    fn write_instead(self: &Arc<Self>, desk: &mut Desk) {
        if desk.talk.is_closed() {
            return;
        }
        let speaks_up = desk.talk.is_beginning();
        self.close_microphone(desk);
        if desk.practice {
            return self.end_practice(desk);
        }
        if speaks_up || desk.director.phase() == Phase::Listening {
            self.begin_writing(desk);
        }
    }

    /// The microphone button. One press, and he listens. If macOS has never been asked, it asks now, and if it has said no,
    /// the switch for it opens.
    pub(super) fn speak(self: &Arc<Self>, desk: &mut Desk) {
        // The page has put aside what stood in the field.
        desk.writing.field.has_words = false;
        (desk.writing.by_letters, desk.writing.before) = (false, None);
        self.pause(desk);
        if !self.has_microphone() {
            // A result would be gone before they have answered macOS.
            if !desk.writing.is_open && !desk.practice && !desk.director.has_work() {
                self.begin_writing(desk);
            }
            desk.writing.wants_microphone = true;
            return self.ask_for_microphone();
        }
        self.leave_field(desk);
        if desk.practice {
            return self.listen(desk, Origin::Page);
        }
        if desk.director.phase() == Phase::Asking {
            return self.listen_beside(desk);
        }
        self.brain.wake();
        self.harness.command(UiCommand::StartListening);
        self.listen(desk, Origin::Page);
    }

    fn ask_for_microphone(self: &Arc<Self>) {
        let core = self.clone();
        self.runtime.spawn_blocking(move || {
            match core.mac.permissions().microphone {
                PermissionState::Unknown => {
                    if let Err(fault) = core.mac.request(PermissionKind::Microphone) {
                        tracing::warn!("macOS was not asked for the microphone: {fault}");
                    }
                }
                PermissionState::Denied => {
                    if !core.mac.open_settings(PermissionKind::Microphone) {
                        tracing::warn!("System Settings did not open");
                    }
                }
                // It has just come, and is noticed in a moment.
                PermissionState::SomeApps | PermissionState::Granted => {}
            }
            core.look_again.notify_one();
        });
    }

    /// What macOS says about the microphone now. Whoever has just pressed the button is heard as soon as it says yes.
    pub(super) fn follow_access(self: &Arc<Self>, has_microphone: bool) {
        if self.access.swap(has_microphone, Ordering::SeqCst) == has_microphone {
            return;
        }
        let mut desk = lock(&self.desk);
        let desk = &mut *desk;
        self.follow_microphone(desk);
        if has_microphone
            && self.hearing.may_open()
            && std::mem::take(&mut desk.writing.wants_microphone)
        {
            self.speak(desk);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_reason_why_he_stops_is_told_differently() {
        let told = || UiEvent::Say {
            text: "Say it again".into(),
        };
        let phase = UiEvent::Phase {
            phase: Phase::Yielded,
            epoch: 1,
        };
        let mut writing = Writing::default();
        assert_eq!(writing.retell(told()), told());
        writing.say_why();
        assert_ne!(writing.retell(told()), told());
        assert_eq!(writing.retell(told()), told(), "once");
        writing.say_why();
        assert_eq!(writing.retell(phase.clone()), phase);
        assert_eq!(writing.retell(told()), told(), "nothing was going on");
    }

    #[test]
    fn somebody_writes_while_they_are_there_and_have_written_something() {
        let writing = |has_keyboard, has_words| Writing {
            field: Field {
                has_keyboard,
                has_words,
            },
            ..Writing::default()
        };
        assert!(writing(true, true).is_written_in());
        for (has_keyboard, has_words) in [(true, false), (false, true), (false, false)] {
            assert!(!writing(has_keyboard, has_words).is_written_in());
        }
        assert!(writing(false, true).has_left_words());
        assert!(!writing(true, true).has_left_words());
    }
}
