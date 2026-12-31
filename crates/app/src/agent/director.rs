//! Puts what the harness reports into the order that the interface, the history and the sounds rely on: first the
//! phase, then what belongs to it. Also turns a failure outside any task into a phase of its own, because the harness
//! goes back to rest at once and the message would be gone before anyone could read it.

use contract::{
    say,
    ui::{Phase, UiEvent},
};

/// Why a request could not be answered, when this side knows better than the harness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    NoModel,
    /// The engine does not start, with its own words.
    Engine(String),
    /// Something of the engine hangs until the Mac is restarted.
    Stuck,
}

impl NoAnswer {
    /// Nothing about models or engines, which nobody has to know of.
    fn words(&self) -> (String, String) {
        match self {
            Self::NoModel => (
                say!("I have not settled in yet"),
                say!(
                    "So far I can only do simple things, such as opening an app. Open Tippamitt and let me settle in, then try again."
                ),
            ),
            Self::Stuck => (say!("I am stuck"), say!("Restart your Mac, and I am back.")),
            Self::Engine(why) => {
                tracing::warn!("no answer, because the engine does not start: {why}");
                (
                    say!("I could not wake up"),
                    say!("Try again. If that does not help, quit Tippamitt and open it again."),
                )
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Director {
    phase: Phase,
    /// The person speaks up or writes, and a task rests for it.
    is_amid: bool,
    epoch: u64,
    /// Said by the harness before the phase it belongs to.
    waiting: Vec<UiEvent>,
}

impl Director {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// A task runs, or is held until the person says how to go on.
    pub fn in_task(&self) -> bool {
        matches!(
            self.phase,
            Phase::Thinking | Phase::Driving | Phase::Asking | Phase::Yielded
        )
    }

    /// The same, also while it rests because the person speaks up or writes.
    pub fn has_work(&self) -> bool {
        self.in_task() || self.is_amid
    }

    /// The person has seen how it ended, or it was a while ago. `None` if there is nothing to put away.
    pub fn put_away(&mut self) -> Option<UiEvent> {
        matches!(self.phase, Phase::Done | Phase::Stuck)
            .then(|| self.enter(Phase::Resting, self.epoch))
    }

    /// What to publish for one event of the harness. `no_answer` is asked only when a model was needed.
    pub fn take(
        &mut self,
        event: UiEvent,
        no_answer: impl FnOnce() -> Option<NoAnswer>,
    ) -> Vec<UiEvent> {
        match event {
            UiEvent::Problem {
                title,
                fix,
                permission,
            } => {
                let known = if self.in_task() { no_answer() } else { None };
                let (title, fix) = known.map_or((title, fix), |why| why.words());
                self.waiting.push(UiEvent::Problem {
                    title,
                    fix,
                    permission,
                });
                Vec::new()
            }
            UiEvent::Finished { .. } | UiEvent::AppNotAllowed { .. } => {
                self.waiting.push(event);
                Vec::new()
            }
            UiEvent::Phase { phase, epoch } => {
                let waiting = std::mem::take(&mut self.waiting);
                let phase = if phase == Phase::Resting && !waiting.is_empty() {
                    Phase::Stuck
                } else {
                    phase
                };
                let mut out = vec![self.enter(phase, epoch)];
                out.extend(waiting);
                out
            }
            other => vec![other],
        }
    }

    fn enter(&mut self, phase: Phase, epoch: u64) -> UiEvent {
        self.is_amid = phase == Phase::Listening && self.has_work();
        // Epochs only grow, and pages drop a phase from an older one.
        (self.phase, self.epoch) = (phase, self.epoch.max(epoch));
        UiEvent::Phase {
            phase,
            epoch: self.epoch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase(phase: Phase, epoch: u64) -> UiEvent {
        UiEvent::Phase { phase, epoch }
    }
    fn problem(title: &str) -> UiEvent {
        UiEvent::Problem {
            title: title.into(),
            fix: "f".into(),
            permission: None,
        }
    }
    fn finished(verified: bool) -> UiEvent {
        UiEvent::Finished {
            summary: "s".into(),
            verified,
            seconds: 1.0,
            steps: 1,
        }
    }
    fn all(director: &mut Director, events: Vec<UiEvent>) -> Vec<UiEvent> {
        events
            .into_iter()
            .flat_map(|e| director.take(e, || None))
            .collect()
    }

    #[test]
    fn an_ending_follows_its_phase() {
        let mut d = Director::default();
        let out = all(
            &mut d,
            vec![
                phase(Phase::Thinking, 1),
                finished(true),
                phase(Phase::Done, 1),
            ],
        );
        assert_eq!(
            out,
            [
                phase(Phase::Thinking, 1),
                phase(Phase::Done, 1),
                finished(true)
            ]
        );
        let out = all(
            &mut d,
            vec![
                phase(Phase::Thinking, 2),
                problem("p"),
                finished(false),
                phase(Phase::Stuck, 2),
            ],
        );
        assert_eq!(
            out[1..],
            [phase(Phase::Stuck, 2), problem("p"), finished(false)]
        );
    }

    #[test]
    fn a_failure_outside_a_task_stays_until_it_is_read() {
        let mut d = Director::default();
        let out = all(
            &mut d,
            vec![
                phase(Phase::Listening, 3),
                problem("p"),
                phase(Phase::Resting, 3),
            ],
        );
        assert_eq!(out[1..], [phase(Phase::Stuck, 3), problem("p")]);
        assert_eq!(d.put_away(), Some(phase(Phase::Resting, 3)));
        assert_eq!(d.put_away(), None);
    }

    #[test]
    fn a_missing_model_is_named_only_when_one_was_needed() {
        let mut d = Director::default();
        d.take(problem("I could not list your apps"), || {
            panic!("not in a task")
        });
        let out = d.take(phase(Phase::Resting, 1), || None);
        assert_eq!(out[1], problem("I could not list your apps"));
        d.take(phase(Phase::Thinking, 2), || None);
        d.take(problem("I lost my train of thought"), || {
            Some(NoAnswer::NoModel)
        });
        let out = d.take(phase(Phase::Stuck, 2), || None);
        assert!(
            matches!(&out[1], UiEvent::Problem { title, .. } if title == "I have not settled in yet")
        );
    }

    #[test]
    fn whoever_can_only_restart_the_mac_is_told_so() {
        let mut d = Director::default();
        d.take(phase(Phase::Thinking, 1), || None);
        d.take(problem("I lost my train of thought"), || {
            Some(NoAnswer::Stuck)
        });
        let out = d.take(phase(Phase::Stuck, 1), || None);
        assert!(
            matches!(&out[1], UiEvent::Problem { fix, .. } if fix == "Restart your Mac, and I am back."),
            "{out:?}"
        );
    }

    #[test]
    fn the_epoch_never_goes_back() {
        let mut d = Director::default();
        d.take(phase(Phase::Driving, 7), || None);
        assert_eq!(
            d.take(phase(Phase::Stuck, 5), || None),
            [phase(Phase::Stuck, 7)]
        );
        assert_eq!(d.put_away(), Some(phase(Phase::Resting, 7)));
    }
}
