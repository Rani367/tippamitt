//! For somebody who types and never speaks. The shortcut brings a field instead of a microphone, and the rest goes on as
//! if they spoke: work rests from the first moment, what they send steers it, and a field that is left empty changes
//! nothing.

use super::{Core, Desk, lock};
use contract::{
    say,
    ui::{UiCommand, UiEvent},
    voice::{EndedReason, VoiceEvent},
};
use std::sync::Arc;
use voice::VoiceSession;

/// The field that the shortcut brought.
#[derive(Debug, Default)]
pub struct Writing {
    pub is_open: bool,
    /// There is work that rests for it.
    pub amid_work: bool,
    /// There are words in it that were not sent.
    has_draft: bool,
    /// Why Tip is about to stop, in words for somebody who writes.
    why: Option<String>,
}

impl Writing {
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
    pub(super) fn types_only(&self) -> bool {
        lock(&self.settings).typing_only
    }

    /// The person is about to type.
    pub(super) fn begin_writing(&self, desk: &mut Desk) {
        // Loading takes a few seconds, about as long as a sentence.
        self.brain.wake();
        self.harness.command(UiCommand::StartListening);
        // The harness knows this as "they have begun, and I wait for as long as it takes". No microphone is open.
        self.harness.voice(VoiceEvent::Mic { open: true });
        desk.writing.amid_work |= desk.director.in_task();
        desk.writing.is_open = true;
        self.watch_person(desk);
    }

    pub(super) fn has_draft(&self, desk: &mut Desk, on: bool) {
        desk.writing.has_draft = on && desk.writing.is_open;
    }

    /// They have left the field without sending anything. A task goes on, unless there were words in the field: one of
    /// them may have been "stop".
    pub(super) fn end_writing(&self, desk: &mut Desk) {
        let writing = std::mem::take(&mut desk.writing);
        if !writing.is_open {
            return;
        }
        desk.writing.why = writing.has_draft.then(|| {
            say!(
                "You wrote something and did not send it, so I stopped. Send it, or let me carry on."
            )
        });
        self.harness.voice(VoiceEvent::Mic { open: false });
        self.harness.voice(VoiceEvent::Ended {
            reason: if writing.has_draft {
                EndedReason::Failed
            } else {
                EndedReason::Finished
            },
        });
        self.watch_person(desk);
    }

    /// The person has chosen to type only, or to speak again. In this call the microphone loses its leave, so nothing can
    /// open it any more, and then everything that has to do with speech follows.
    pub(super) fn follow_choice(self: &Arc<Self>, types_only: bool) {
        self.hearing.set(!types_only);
        let mut desk = lock(&self.desk);
        let desk = &mut *desk;
        if types_only {
            self.drop_speech(desk);
        } else {
            self.end_writing(desk);
        }
        self.with_voice(VoiceSession::follow_hearing);
        self.use_voice_files();
        self.library.follow_hearing();
    }

    /// What was half said leads to nothing.
    fn drop_speech(self: &Arc<Self>, desk: &mut Desk) {
        if desk.talk.is_closed() {
            return;
        }
        self.close_microphone(desk);
        if desk.practice {
            return self.end_practice(desk);
        }
        desk.writing.why = Some(say!(
            "You were in the middle of a sentence, so I stopped. Write to me, or let me carry on."
        ));
        // The session says the same only if it had begun to listen.
        self.harness.command(UiCommand::StopListening);
        self.harness.voice(VoiceEvent::Ended {
            reason: EndedReason::Stopped,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::ui::Phase;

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
        writing.why = Some("You did not send it".into());
        assert_ne!(writing.retell(told()), told());
        assert_eq!(writing.retell(told()), told(), "once");
        writing.why = Some("You did not send it".into());
        assert_eq!(writing.retell(phase.clone()), phase);
        assert_eq!(writing.retell(told()), told(), "nothing was going on");
    }
}
