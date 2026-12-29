//! Remembers what the interface should be showing, so a page that opens late gets the whole picture first.

use contract::ui::{Phase, UiEvent};
use std::collections::BTreeMap;

/// True when going from `before` to `after` starts a new piece of work.
pub fn starts_turn(before: Phase, after: Phase) -> bool {
    let quiet = matches!(before, Phase::Resting | Phase::Done | Phase::Stuck);
    quiet && matches!(after, Phase::Listening | Phase::Thinking | Phase::Driving)
}

#[derive(Debug, Default)]
pub struct Progress {
    phase: Phase,
    epoch: u64,
    transcript: Option<UiEvent>,
    say: Option<UiEvent>,
    steps: BTreeMap<u32, UiEvent>,
    aim: Option<UiEvent>,
    landed: Option<UiEvent>,
    approval: Option<UiEvent>,
    heads_up: Option<UiEvent>,
    question: Option<UiEvent>,
    hand_off: Option<UiEvent>,
    /// What is in the way, and how it ended. Both can be there.
    obstacle: Option<UiEvent>,
    ending: Option<UiEvent>,
    /// A fact of its own, whatever Tip is doing.
    microphone: Option<UiEvent>,
}

impl Progress {
    pub fn keep(&mut self, event: &UiEvent) {
        let copy = Some(event.clone());
        match event {
            UiEvent::Phase { phase, epoch } => self.enter(*phase, *epoch),
            UiEvent::Transcript { .. } => self.transcript = copy,
            UiEvent::Say { .. } => self.say = copy,
            UiEvent::Aim { .. } => (self.aim, self.landed) = (copy, None),
            UiEvent::Landed { .. } => self.landed = copy,
            UiEvent::Step { index, .. } => {
                self.steps.insert(*index, event.clone());
            }
            UiEvent::ApprovalNeeded { .. } => self.approval = copy,
            UiEvent::ApprovalClosed { id } => {
                if matches!(&self.approval, Some(UiEvent::ApprovalNeeded { approval }) if approval.id == *id)
                {
                    self.approval = None;
                }
            }
            UiEvent::HeadsUp { .. } => self.heads_up = copy,
            UiEvent::HeadsUpOver { .. } => self.heads_up = None,
            UiEvent::Question { .. } => self.question = copy,
            UiEvent::HandOff { .. } => self.hand_off = copy,
            UiEvent::Problem { .. } | UiEvent::AppNotAllowed { .. } => self.obstacle = copy,
            UiEvent::Finished { .. } => self.ending = copy,
            UiEvent::Microphone { .. } => self.microphone = copy,
            // The words of a practice are gone when the page is.
            UiEvent::Practice { .. } => {}
        }
    }

    fn enter(&mut self, phase: Phase, epoch: u64) {
        if phase == Phase::Resting || starts_turn(self.phase, phase) {
            *self = Self {
                microphone: self.microphone.take(),
                ..Self::default()
            };
        }
        if phase != Phase::Yielded {
            self.hand_off = None;
        }
        if self.phase == Phase::Asking && phase != Phase::Asking {
            (self.approval, self.question) = (None, None);
        }
        if phase != Phase::Driving {
            (self.aim, self.landed, self.heads_up) = (None, None, None);
        }
        (self.phase, self.epoch) = (phase, epoch);
    }

    /// The phase, then everything that belongs to it, as ordinary events.
    pub fn replay(&self) -> Vec<UiEvent> {
        let mut events = vec![UiEvent::Phase {
            phase: self.phase,
            epoch: self.epoch,
        }];
        events.extend(self.microphone.clone());
        events.extend(self.transcript.clone());
        events.extend(self.steps.values().cloned());
        for event in [
            &self.say,
            &self.aim,
            &self.landed,
            &self.approval,
            &self.heads_up,
            &self.question,
            &self.hand_off,
            &self.obstacle,
            &self.ending,
        ] {
            events.extend(event.clone());
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{
        Point,
        ui::{Approval, Risk},
    };

    fn phase(phase: Phase) -> UiEvent {
        UiEvent::Phase { phase, epoch: 3 }
    }
    fn step(index: u32, ok: Option<bool>) -> UiEvent {
        UiEvent::Step {
            index,
            label: format!("step {index}"),
            ok,
        }
    }
    fn heard(text: &str) -> UiEvent {
        UiEvent::Transcript {
            committed: text.into(),
            tentative: String::new(),
            done: true,
        }
    }
    fn aim() -> UiEvent {
        UiEvent::Aim {
            label: "Send".into(),
            at: Point { x: 1.0, y: 2.0 },
            frame: None,
        }
    }
    fn approval(id: &str) -> UiEvent {
        UiEvent::ApprovalNeeded {
            approval: Approval {
                id: id.into(),
                risk: Risk::External,
                app: "Mail".into(),
                verb: "Send".into(),
                target: "Sam".into(),
                details: vec![],
                reason: String::new(),
                from_screen: None,
            },
        }
    }
    fn after(events: &[UiEvent]) -> Progress {
        let mut p = Progress::default();
        events.iter().for_each(|e| p.keep(e));
        p
    }

    #[test]
    fn a_late_page_sees_the_current_state_and_nothing_older() {
        let p = after(&[
            phase(Phase::Listening),
            heard("Reply"),
            heard("Reply to Sam"),
            phase(Phase::Driving),
            step(0, None),
            step(0, Some(true)),
            step(1, None),
            aim(),
        ]);
        assert_eq!(
            p.replay(),
            [
                phase(Phase::Driving),
                heard("Reply to Sam"),
                step(0, Some(true)),
                step(1, None),
                aim()
            ]
        );
    }

    #[test]
    fn an_open_approval_is_replayed_and_a_closed_one_is_not() {
        let mut p = after(&[
            phase(Phase::Driving),
            aim(),
            phase(Phase::Asking),
            approval("a"),
        ]);
        assert_eq!(p.replay(), [phase(Phase::Asking), approval("a")]);
        p.keep(&UiEvent::ApprovalClosed {
            id: "another".into(),
        });
        assert_eq!(p.replay().len(), 2);
        p.keep(&UiEvent::ApprovalClosed { id: "a".into() });
        assert_eq!(p.replay(), [phase(Phase::Asking)]);
        assert_eq!(
            after(&[phase(Phase::Asking), approval("a"), phase(Phase::Yielded)]).replay(),
            [phase(Phase::Yielded)],
            "never offer a stale approval"
        );
    }

    #[test]
    fn a_heads_up_is_replayed_only_while_it_is_on() {
        let told = UiEvent::HeadsUp {
            id: "u1".into(),
            verb: "Sending".into(),
            target: "to Sam".into(),
            app: "Mail".into(),
            seconds: 2.0,
        };
        let over = UiEvent::HeadsUpOver {
            id: "u1".into(),
            went_ahead: true,
        };
        let mut p = after(&[phase(Phase::Driving), told.clone()]);
        assert_eq!(p.replay(), [phase(Phase::Driving), told.clone()]);
        p.keep(&over);
        assert_eq!(p.replay(), [phase(Phase::Driving)]);
        p.keep(&told);
        p.keep(&phase(Phase::Yielded));
        assert_eq!(p.replay(), [phase(Phase::Yielded)]);
    }

    #[test]
    fn a_new_turn_and_rest_both_start_clean() {
        let done = [
            phase(Phase::Driving),
            step(0, Some(true)),
            phase(Phase::Done),
            UiEvent::Finished {
                summary: "Moved it".into(),
                verified: true,
                seconds: 9.0,
                steps: 1,
            },
        ];
        assert_eq!(after(&done).replay().len(), 3);
        for next in [Phase::Listening, Phase::Thinking, Phase::Resting] {
            let mut p = after(&done);
            p.keep(&phase(next));
            assert_eq!(p.replay(), [phase(next)]);
        }
    }

    #[test]
    fn a_hand_off_lasts_until_it_is_answered_and_an_obstacle_stays_beside_the_ending() {
        let hand_off = UiEvent::HandOff {
            id: "h1".into(),
            reason: "Type your password".into(),
        };
        let mut p = after(&[phase(Phase::Yielded), hand_off.clone()]);
        assert_eq!(p.replay(), [phase(Phase::Yielded), hand_off]);
        p.keep(&phase(Phase::Thinking));
        assert_eq!(p.replay(), [phase(Phase::Thinking)]);

        let blocked = UiEvent::AppNotAllowed {
            bundle_id: "a.b".into(),
            name: "B".into(),
        };
        let ending = UiEvent::Finished {
            summary: "I need permission for B.".into(),
            verified: false,
            seconds: 1.0,
            steps: 1,
        };
        p.keep(&phase(Phase::Stuck));
        p.keep(&blocked);
        p.keep(&ending);
        assert_eq!(p.replay(), [phase(Phase::Stuck), blocked, ending]);
    }

    #[test]
    fn the_microphone_is_known_across_turns_and_practice_leaves_nothing() {
        let open = UiEvent::Microphone { open: true };
        let mut p = after(&[open.clone(), phase(Phase::Listening), phase(Phase::Resting)]);
        p.keep(&UiEvent::Practice {
            listening: true,
            committed: "Hello".into(),
            tentative: String::new(),
            done: false,
        });
        assert_eq!(p.replay(), [phase(Phase::Resting), open]);
    }

    #[test]
    fn speaking_up_mid_task_keeps_the_steps() {
        let mut p = after(&[phase(Phase::Driving), step(0, Some(true))]);
        p.keep(&phase(Phase::Listening));
        assert_eq!(p.replay(), [phase(Phase::Listening), step(0, Some(true))]);
    }

    #[test]
    fn replaying_a_replay_changes_nothing() {
        let p = after(&[
            phase(Phase::Listening),
            heard("a"),
            phase(Phase::Driving),
            step(0, None),
            aim(),
            UiEvent::Landed { ok: true },
            UiEvent::Say { text: "ok".into() },
        ]);
        assert_eq!(after(&p.replay()).replay(), p.replay());
    }
}
