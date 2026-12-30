//! What happens when the person speaks up during a task. Everything stops at once, before any words are known, and the
//! old request goes on only if it is certain that nothing was said.

use super::{Session, input::Inbound, input::Interrupt};
use crate::fastpath::{Control, control};
use contract::{
    ui::{Phase, UiCommand, UiEvent},
    voice::{EndedReason, VoiceEvent, VoiceFailure},
};
use std::time::{Duration, Instant};
use tokio::time::{MissedTickBehavior, interval};

/// What is known about the person speaking up, from the first sign of it.
#[derive(Debug, Default)]
pub(super) struct Hearing {
    /// Words were recognised.
    pub said: bool,
    /// They pressed the talk key or opened the microphone, so they mean to say something.
    pub asked: bool,
    /// The microphone was open since then.
    live: bool,
    /// The microphone closed, or the key was let go. The final words may still come.
    closed: bool,
}

impl Hearing {
    /// Take in one event. `true` if it is about the person speaking.
    pub fn heard(&mut self, input: &Inbound) -> bool {
        match input {
            Inbound::Ui(UiCommand::StartListening) => {
                (self.asked, self.closed) = (true, false);
            }
            Inbound::Ui(UiCommand::StopListening) => self.closed = true,
            Inbound::Voice(VoiceEvent::Mic { open: true }) => {
                (self.asked, self.live, self.closed) = (true, true, false);
            }
            Inbound::Voice(VoiceEvent::Mic { open: false }) => {
                (self.live, self.closed) = (false, true);
            }
            Inbound::Voice(VoiceEvent::Partial {
                committed,
                tentative,
            }) => {
                // The recogniser may take words back.
                self.said = !(committed.trim().is_empty() && tentative.trim().is_empty());
            }
            Inbound::Voice(VoiceEvent::Paused { text }) => self.said |= !text.trim().is_empty(),
            Inbound::Voice(VoiceEvent::Resumed | VoiceEvent::BargeIn) => {}
            _ => return false,
        }
        true
    }

    /// How long silence may last before it means something. `None` while the person holds the key.
    fn patience(&self, silence: Duration, final_words: Duration) -> Option<Duration> {
        match (self.closed, self.asked && self.live) {
            (true, _) => Some(final_words),
            (false, true) => None,
            (false, false) => Some(silence),
        }
    }
}

/// What came of it.
enum Verdict {
    /// Certainly nothing, so the task goes on.
    Nothing,
    /// Something, but nobody knows what.
    Lost,
    /// They want to go on.
    Resume,
}

impl Session {
    /// The person started to speak. Wait for the end of it, however long the last words take.
    pub(super) async fn hear_out(&mut self) -> Result<(), Interrupt> {
        self.phase(Phase::Listening);
        let began = Instant::now();
        let result = self.listen().await;
        self.hearing = Hearing::default();
        self.task.waited += began.elapsed();
        if !matches!(result, Err(Interrupt::Words(_))) {
            self.forget_ahead();
        }
        result
    }

    async fn listen(&mut self) -> Result<(), Interrupt> {
        let pace = self.config.pace;
        let limit = |h: &Hearing| {
            h.patience(pace.silence, pace.final_words)
                .map(|p| tokio::time::Instant::now() + p)
        };
        let mut deadline = limit(&self.hearing);
        let mut watch = interval(pace.watch);
        watch.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let verdict = loop {
            let input = tokio::select! {
                biased;
                input = self.inputs.recv() => input,
                // Silence may let the task go on, so a stop or takeover must be noticed before it.
                _ = watch.tick() => match self.check_guard() {
                    Ok(()) if deadline.is_some_and(|d| tokio::time::Instant::now() >= d) => {
                        // Whoever pressed the key meant to say something.
                        break if self.hearing.said || self.hearing.asked {
                            Verdict::Lost
                        } else {
                            Verdict::Nothing
                        };
                    }
                    Ok(()) => continue,
                    Err(Interrupt::Held) => return self.yield_to_person().await,
                    Err(other) => return Err(other),
                },
            };
            let verdict = input.as_ref().and_then(|i| self.verdict(i));
            let about_speech = input.as_ref().is_some_and(|i| self.hearing.heard(i));
            match &input {
                Some(Inbound::Voice(VoiceEvent::Paused { text })) => {
                    self.think_ahead_of_correction(text)
                }
                Some(Inbound::Voice(VoiceEvent::Resumed)) => self.forget_ahead(),
                Some(Inbound::Voice(VoiceEvent::Partial {
                    committed,
                    tentative,
                })) => self.drop_ahead_unless(&format!("{committed}{tentative}")),
                _ => {}
            }
            match self.sort(input) {
                None | Some(Interrupt::Speech) => {}
                Some(Interrupt::Held) => return self.yield_to_person().await,
                Some(other) => return Err(other),
            }
            if let Some(verdict) = verdict {
                break verdict;
            }
            if about_speech {
                deadline = limit(&self.hearing);
            }
        };
        match verdict {
            Verdict::Nothing | Verdict::Resume => Ok(()),
            Verdict::Lost => {
                self.send(UiEvent::Say {
                    text: "I did not get what you said, so I stopped. Say it again, or press Resume to go on.".into(),
                });
                let _ = self.hold("the person's words were lost");
                self.yield_to_person().await
            }
        }
    }

    /// Whether this input settles what came of the person speaking up.
    fn verdict(&self, input: &Inbound) -> Option<Verdict> {
        let h = &self.hearing;
        let unless_said = |nothing_said: bool| {
            Some(if nothing_said && !h.said {
                Verdict::Nothing
            } else {
                Verdict::Lost
            })
        };
        match input {
            Inbound::Ui(UiCommand::Resume) => Some(Verdict::Resume),
            Inbound::Voice(VoiceEvent::Final { text })
            | Inbound::Ui(UiCommand::Submit { text }) => match control(text) {
                Some(Control::Resume) => Some(Verdict::Resume),
                None if text.trim().is_empty() => Some(Verdict::Nothing),
                // It is done, and the work goes on. In a lesson, clearing the drawing ends it.
                None if self.is_aside(text) => Some(Verdict::Resume),
                _ => None,
            },
            Inbound::Voice(VoiceEvent::Failed { kind, .. }) => {
                unless_said(*kind == VoiceFailure::NothingHeard)
            }
            // Until the microphone opens, this can only be the end of listening before.
            Inbound::Voice(VoiceEvent::Ended { .. }) if h.asked && !h.live && !h.closed => None,
            Inbound::Voice(VoiceEvent::Ended { reason }) => {
                unless_said(*reason != EndedReason::Failed)
            }
            _ => None,
        }
    }

    async fn yield_to_person(&mut self) -> Result<(), Interrupt> {
        self.phase(Phase::Yielded);
        self.wait_for_resume().await
    }
}
