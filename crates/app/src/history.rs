//! What Tip did, kept in `history.json`, newest first.

use crate::{
    progress::starts_turn,
    store::{self, Loaded},
    types::{Fault, HistoryItem, HistoryStep, Outcome},
};
use contract::ui::{Phase, UiCommand, UiEvent};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Enough to look back a few weeks, and still a small file.
const KEEP: usize = 200;

pub struct History {
    path: PathBuf,
    items: Vec<HistoryItem>,
    /// Tippamitt is being removed. Work that ends now leaves no trace.
    closed: bool,
}

impl History {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("history.json");
        let items = match store::read(&path) {
            Ok(Loaded::Read(items)) => items,
            Ok(Loaded::Missing) => Vec::new(),
            Ok(Loaded::Damaged(_)) => {
                tracing::warn!("history.json was damaged and has been set aside");
                Vec::new()
            }
            Err(e) => {
                tracing::warn!("cannot read history.json: {e}");
                Vec::new()
            }
        };
        Self {
            path,
            items,
            closed: false,
        }
    }

    pub fn items(&self) -> &[HistoryItem] {
        &self.items
    }

    /// Nothing is kept or written from here on, or it is again if Tippamitt stays after all.
    pub fn close(&mut self, closed: bool) {
        self.closed = closed;
    }

    pub fn add(&mut self, item: HistoryItem) {
        if self.closed {
            return;
        }
        self.items.insert(0, item);
        self.items.truncate(KEEP);
    }

    pub fn save(&self) -> Result<(), Fault> {
        if self.closed {
            return Ok(());
        }
        store::write(&self.path, &self.items)
            .map_err(|e| Fault::new(format!("Your history could not be saved: {e}.")))
    }

    /// Removes the file as well, so nothing is left to read.
    pub fn clear(&mut self) -> Result<(), Fault> {
        for path in [self.path.clone(), self.path.with_extension("damaged.json")] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(Fault::new(format!(
                        "Your history could not be cleared: {e}."
                    )));
                }
                _ => {}
            }
        }
        self.items.clear();
        Ok(())
    }
}

#[derive(Debug)]
struct Turn {
    began: SystemTime,
    request: String,
    steps: Vec<(u32, HistoryStep)>,
    /// The person said yes, and the step it was for has not finished yet.
    approved: bool,
}

/// Watches the same events the pages see and writes down one item for each finished piece of work.
#[derive(Debug, Default)]
pub struct Recorder {
    phase: Phase,
    turn: Option<Turn>,
    written: u64,
}

impl Recorder {
    pub fn command(&mut self, command: &UiCommand, now: SystemTime) -> Option<HistoryItem> {
        match command {
            UiCommand::Submit { text } => {
                if self.turn.is_none() {
                    self.begin(now);
                }
                self.ask(text);
                None
            }
            UiCommand::Approve { .. } => {
                if let Some(turn) = &mut self.turn {
                    turn.approved = true;
                }
                None
            }
            UiCommand::Stop => self.end(Outcome::Stopped, "Stopped before it was done.", None, now),
            _ => None,
        }
    }

    pub fn event(&mut self, event: &UiEvent, now: SystemTime) -> Option<HistoryItem> {
        match event {
            UiEvent::Phase { phase, .. } => {
                let before = std::mem::replace(&mut self.phase, *phase);
                if *phase == Phase::Resting {
                    return self.end(Outcome::Stopped, "Stopped before it was done.", None, now);
                }
                if starts_turn(before, *phase) && self.turn.is_none() {
                    self.begin(now);
                }
                None
            }
            UiEvent::Transcript {
                committed,
                done: true,
                ..
            } => {
                self.ask(committed);
                None
            }
            UiEvent::Step { index, label, ok } => {
                let turn = self.turn.as_mut()?;
                let at = turn
                    .steps
                    .iter()
                    .position(|(i, _)| i == index)
                    .unwrap_or_else(|| {
                        turn.steps.push((
                            *index,
                            HistoryStep {
                                label: String::new(),
                                ok: false,
                                approved: false,
                            },
                        ));
                        turn.steps.len() - 1
                    });
                let step = &mut turn.steps[at].1;
                step.label.clone_from(label);
                if let Some(ok) = ok {
                    step.ok = *ok;
                    step.approved |= std::mem::take(&mut turn.approved);
                }
                None
            }
            UiEvent::Finished {
                summary,
                verified,
                seconds,
                ..
            } => {
                let outcome = match (self.phase, *verified) {
                    // It gave up, and says why.
                    (Phase::Stuck, _) => Outcome::Stuck,
                    (_, true) => Outcome::Done,
                    (_, false) => Outcome::Unverified,
                };
                self.end(outcome, summary, Some(*seconds), now)
            }
            UiEvent::Problem { title, .. } => self.end(Outcome::Stuck, title, None, now),
            UiEvent::AppNotAllowed { name, .. } => self.end(
                Outcome::Stuck,
                &format!("macOS has not allowed {name} yet"),
                None,
                now,
            ),
            _ => None,
        }
    }

    fn begin(&mut self, now: SystemTime) {
        self.turn = Some(Turn {
            began: now,
            request: String::new(),
            steps: Vec::new(),
            approved: false,
        });
    }

    /// The first request names the item. A correction halfway through does not rename it.
    fn ask(&mut self, text: &str) {
        if let Some(turn) = &mut self.turn
            && turn.request.is_empty()
        {
            turn.request = text.trim().to_owned();
        }
    }

    fn end(
        &mut self,
        outcome: Outcome,
        summary: &str,
        seconds: Option<f32>,
        now: SystemTime,
    ) -> Option<HistoryItem> {
        let turn = self.turn.take()?;
        if turn.request.is_empty() && turn.steps.is_empty() {
            return None; // Opened and closed without a word.
        }
        self.written += 1;
        let since = |from: SystemTime| now.duration_since(from).unwrap_or(Duration::ZERO);
        Some(HistoryItem {
            id: format!("{:x}-{}", since(UNIX_EPOCH).as_millis(), self.written),
            at: since(UNIX_EPOCH).as_secs(),
            request: turn.request,
            summary: summary.to_owned(),
            outcome,
            steps: turn.steps.into_iter().map(|(_, step)| step).collect(),
            seconds: seconds.unwrap_or_else(|| since(turn.began).as_secs_f32()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_000 + seconds)
    }
    fn phase(phase: Phase) -> UiEvent {
        UiEvent::Phase { phase, epoch: 1 }
    }
    fn heard(text: &str, done: bool) -> UiEvent {
        UiEvent::Transcript {
            committed: text.into(),
            tentative: String::new(),
            done,
        }
    }
    fn step(index: u32, label: &str, ok: Option<bool>) -> UiEvent {
        UiEvent::Step {
            index,
            label: label.into(),
            ok,
        }
    }
    fn item(id: usize) -> HistoryItem {
        HistoryItem {
            id: id.to_string(),
            at: 1,
            request: "r".into(),
            summary: "s".into(),
            outcome: Outcome::Done,
            steps: vec![],
            seconds: 1.0,
        }
    }

    #[test]
    fn a_whole_turn_becomes_one_item() {
        let mut r = Recorder::default();
        for event in [
            phase(Phase::Listening),
            heard("Reply", false),
            heard("Reply to Sam", true),
            phase(Phase::Driving),
            step(0, "Open Mail", None),
            step(0, "Open Mail", Some(true)),
            step(1, "Send", None),
            phase(Phase::Asking),
        ] {
            assert_eq!(r.event(&event, at(0)), None);
        }
        r.command(&UiCommand::Approve { id: "a".into() }, at(4));
        r.event(&phase(Phase::Driving), at(4));
        r.event(&step(1, "Send", Some(true)), at(5));
        let done = r
            .event(
                &UiEvent::Finished {
                    summary: "Sent it".into(),
                    verified: false,
                    seconds: 6.5,
                    steps: 2,
                },
                at(6),
            )
            .unwrap();
        assert_eq!(
            (
                done.request.as_str(),
                done.summary.as_str(),
                done.outcome,
                done.seconds,
                done.at
            ),
            ("Reply to Sam", "Sent it", Outcome::Unverified, 6.5, 1_006)
        );
        let steps: Vec<_> = done
            .steps
            .iter()
            .map(|s| (s.label.as_str(), s.ok, s.approved))
            .collect();
        assert_eq!(steps, [("Open Mail", true, false), ("Send", true, true)]);
        assert_eq!(
            r.event(&phase(Phase::Resting), at(8)),
            None,
            "resting afterwards is not a second item"
        );
    }

    #[test]
    fn stopping_and_getting_stuck_are_written_down_once() {
        let mut r = Recorder::default();
        r.command(
            &UiCommand::Submit {
                text: "Book a table".into(),
            },
            at(0),
        );
        r.event(&phase(Phase::Thinking), at(0));
        let stopped = r.command(&UiCommand::Stop, at(3)).unwrap();
        assert_eq!(
            (stopped.request.as_str(), stopped.outcome, stopped.seconds),
            ("Book a table", Outcome::Stopped, 3.0)
        );
        assert_eq!(r.event(&phase(Phase::Resting), at(3)), None);

        r.command(
            &UiCommand::Submit {
                text: "Open Numbers".into(),
            },
            at(5),
        );
        r.event(&phase(Phase::Driving), at(5));
        let stuck = r
            .event(
                &UiEvent::AppNotAllowed {
                    bundle_id: "com.apple.iWork.Numbers".into(),
                    name: "Numbers".into(),
                },
                at(6),
            )
            .unwrap();
        assert_eq!(
            (stuck.outcome, stuck.summary.as_str()),
            (Outcome::Stuck, "macOS has not allowed Numbers yet")
        );
    }

    #[test]
    fn giving_up_is_never_written_down_as_a_result() {
        let mut r = Recorder::default();
        r.command(
            &UiCommand::Submit {
                text: "Export the board".into(),
            },
            at(0),
        );
        r.event(&phase(Phase::Stuck), at(2));
        let ending = UiEvent::Finished {
            summary: "I could not confirm the export".into(),
            verified: false,
            seconds: 2.0,
            steps: 3,
        };
        assert_eq!(r.event(&ending, at(2)).unwrap().outcome, Outcome::Stuck);
    }

    #[test]
    fn silence_leaves_no_trace() {
        let mut r = Recorder::default();
        r.event(&phase(Phase::Listening), at(0));
        assert_eq!(r.event(&phase(Phase::Resting), at(2)), None);
        assert_eq!(r.command(&UiCommand::Stop, at(3)), None);
    }

    #[test]
    fn a_correction_does_not_rename_the_item() {
        let mut r = Recorder::default();
        for event in [
            phase(Phase::Listening),
            heard("Move it to Friday", true),
            phase(Phase::Driving),
            phase(Phase::Listening),
            heard("No, Thursday", true),
        ] {
            r.event(&event, at(0));
        }
        assert_eq!(
            r.command(&UiCommand::Stop, at(1)).unwrap().request,
            "Move it to Friday"
        );
    }

    #[test]
    fn the_list_is_newest_first_limited_and_really_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let mut history = History::open(dir.path());
        (0..KEEP + 5).for_each(|i| history.add(item(i)));
        history.save().unwrap();
        let mut again = History::open(dir.path());
        assert_eq!(
            (again.items().len(), again.items()[0].id.clone()),
            (KEEP, (KEEP + 4).to_string())
        );
        again.clear().unwrap();
        again.clear().unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(History::open(dir.path()).items().is_empty());
    }

    #[test]
    fn a_removed_app_writes_no_history_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut history = History::open(dir.path());
        history.add(item(1));
        history.save().unwrap();
        history.close(true);
        std::fs::remove_file(dir.path().join("history.json")).unwrap();
        history.add(item(2));
        history.save().unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        // Something went wrong, and the person keeps it.
        history.close(false);
        history.save().unwrap();
        assert_eq!(History::open(dir.path()).items().len(), 1);
    }
}
