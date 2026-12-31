//! What Tip did, kept in `history.json`, newest first.

use crate::{
    progress::starts_turn,
    store::{self, Loaded},
    types::{Fault, HistoryItem, HistoryStep, Outcome},
};
use contract::{
    say,
    ui::{Phase, UiCommand, UiEvent, Wait},
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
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
        let items = match store::read::<Vec<Value>>(&path) {
            // One that this version cannot read costs that one, and not all the others.
            Ok(Loaded::Read(items)) => items
                .into_iter()
                .filter_map(|item| serde_json::from_value(item).ok())
                .collect(),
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
        store::write(&self.path, &self.items).map_err(|e| {
            tracing::warn!("cannot write the history: {e}");
            Fault::new("Your history could not be saved. Check that the disk is not full.")
        })
    }

    /// Removes the file as well, so nothing is left to read.
    pub fn clear(&mut self) -> Result<(), Fault> {
        for path in [self.path.clone(), store::aside(&self.path)] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    tracing::warn!("cannot delete the history: {e}");
                    return Err(Fault::new("Your history could not be cleared. Try again."));
                }
                _ => {}
            }
        }
        self.items.clear();
        Ok(())
    }
}

fn since(from: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(from).unwrap_or_default()
}

fn new_id(now: SystemTime) -> String {
    static WRITTEN: AtomicU64 = AtomicU64::new(1);
    let millis = since(UNIX_EPOCH, now).as_millis();
    format!("{millis:x}-{}", WRITTEN.fetch_add(1, Ordering::Relaxed))
}

/// An entry for something that did not happen.
pub fn line(request: String, summary: String, outcome: Outcome) -> HistoryItem {
    let now = SystemTime::now();
    HistoryItem {
        id: new_id(now),
        at: since(UNIX_EPOCH, now).as_secs(),
        request,
        summary,
        outcome,
        steps: Vec::new(),
        seconds: 0.0,
    }
}

/// A request that waits for something. It has no entry before it is known how it ends.
#[derive(Debug)]
struct Pending {
    id: String,
    request: String,
}

#[derive(Debug)]
struct Turn {
    began: SystemTime,
    request: String,
    steps: Vec<(u32, HistoryStep)>,
    /// The person said yes, and the step it was for has not finished yet.
    approved: bool,
}

/// How long after the end of all work it is clear that no result comes any more.
const SETTLED: Duration = Duration::from_secs(10);

/// Watches the same events the pages see and writes down one item for each finished piece of work.
#[derive(Debug, Default)]
pub struct Recorder {
    phase: Phase,
    turn: Option<Turn>,
    waits: Vec<Pending>,
    /// These have left the list. Either they have come, and their result may have to wait for that of other work, or
    /// somebody gave them up.
    ended: Vec<Pending>,
    /// So many have come and are still in `waits`.
    came: usize,
    /// Ids that the person gave up with a button.
    refused: Vec<String>,
    /// When the person stopped work, which also ends everything that is waited for.
    stopped: Option<SystemTime>,
    /// Since when nothing goes on and no list has changed.
    quiet_since: Option<SystemTime>,
}

impl Recorder {
    /// Most commands and events end nothing, and some end several requests at once.
    pub fn command(&mut self, command: &UiCommand, now: SystemTime) -> Vec<HistoryItem> {
        match command {
            UiCommand::StopWaiting { id } => self.refused.push(id.clone()),
            // Closing a hollow in which nothing was asked for ends no wait.
            UiCommand::Stop if !is_quiet(self.phase) && self.phase != Phase::Listening => {
                self.stopped = Some(now);
            }
            _ => {}
        }
        self.commanded(command, now).into_iter().collect()
    }

    pub fn event(&mut self, event: &UiEvent, now: SystemTime) -> Vec<HistoryItem> {
        let mut items = Vec::new();
        match event {
            UiEvent::Happened { request } => {
                self.has_come(request);
                self.begin(now);
                self.ask(request);
            }
            UiEvent::Waits { items: waits } => {
                items = self.settle(now);
                items.extend(self.follow_waits(waits, now));
                self.quiet_since = self.quiet_since.map(|_| now);
            }
            _ => {
                items = self.settle(now);
                let before = self.phase;
                items.extend(self.happened(event, now));
                if self.phase != before {
                    self.quiet_since = is_quiet(self.phase).then_some(now);
                }
            }
        }
        items
    }

    /// What was waited for in vain. Also asked before the history is read.
    pub fn settle(&mut self, now: SystemTime) -> Vec<HistoryItem> {
        let is_clear = self.quiet_since.is_some_and(|t| since(t, now) >= SETTLED);
        if is_clear {
            given_up(std::mem::take(&mut self.ended), &say!("Stopped waiting"))
        } else {
            Vec::new()
        }
    }

    /// The app quits, and nothing is waited for or worked on any more.
    pub fn quit(&mut self, now: SystemTime) -> Vec<HistoryItem> {
        let mut items = given_up(std::mem::take(&mut self.ended), &say!("Stopped waiting"));
        items.extend(given_up(
            std::mem::take(&mut self.waits),
            &say!("Tippamitt was closed before it happened"),
        ));
        items.extend(self.end(Outcome::Stopped, "Stopped before it was done.", None, now));
        items
    }

    fn follow_waits(&mut self, items: &[Wait], now: SystemTime) -> Vec<HistoryItem> {
        let (still, mut ended): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waits)
            .into_iter()
            .partition(|w| items.iter().any(|n| n.id == w.id));
        self.waits = still;
        let told = self.came.min(ended.len());
        ended.drain(..told);
        self.came -= told;
        for new in items {
            if self.waits.iter().any(|w| w.id == new.id) {
                continue;
            }
            // The task in hand goes on when it has come, and is written down then.
            let turn = self.turn.take().map(|t| t.request);
            let request = turn.filter(|r| !r.is_empty());
            self.waits.push(Pending {
                id: new.id.clone(),
                request: request.unwrap_or_else(|| new.words.clone()),
            });
        }
        let refused = std::mem::take(&mut self.refused);
        let was_stopped = self.stopped.is_some_and(|t| since(t, now) < SETTLED);
        let (stopped, open): (Vec<_>, Vec<_>) = ended
            .into_iter()
            .partition(|w| was_stopped || refused.contains(&w.id));
        self.ended.extend(open);
        given_up(stopped, &say!("Stopped waiting"))
    }

    fn has_come(&mut self, request: &str) {
        let request = request.trim();
        let same = |list: &[Pending]| list.iter().position(|w| w.request == request);
        if let Some(i) = same(&self.ended) {
            self.ended.remove(i);
        } else if let Some(i) = same(&self.waits) {
            self.waits.remove(i);
        } else if !self.ended.is_empty() {
            // Told in other words, for example with a correction.
            self.ended.remove(0);
        } else if !self.waits.is_empty() {
            self.came += 1;
        }
    }

    fn commanded(&mut self, command: &UiCommand, now: SystemTime) -> Option<HistoryItem> {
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

    fn happened(&mut self, event: &UiEvent, now: SystemTime) -> Option<HistoryItem> {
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
        Some(HistoryItem {
            id: new_id(now),
            at: since(UNIX_EPOCH, now).as_secs(),
            request: turn.request,
            summary: summary.to_owned(),
            outcome,
            steps: turn.steps.into_iter().map(|(_, step)| step).collect(),
            seconds: seconds.unwrap_or_else(|| since(turn.began, now).as_secs_f32()),
        })
    }
}

fn is_quiet(phase: Phase) -> bool {
    matches!(phase, Phase::Resting | Phase::Done | Phase::Stuck)
}

fn given_up(waits: Vec<Pending>, why: &str) -> Vec<HistoryItem> {
    let item = |w: Pending| line(w.request, why.to_owned(), Outcome::Stopped);
    waits.into_iter().map(item).collect()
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

    /// As the version of 29 December wrote it.
    #[test]
    fn an_update_keeps_what_was_done_before() {
        let dir = tempfile::tempdir().unwrap();
        let file = r#"[{ "id": "19b-2", "outcome": "from the future" },
            { "id": "19b-1", "at": 1798560000, "request": "open Mail", "summary": "Opened Mail", "outcome": "unverified",
            "steps": [{ "label": "Open Mail", "ok": true, "approved": false }], "seconds": 1.5 }]"#;
        std::fs::write(dir.path().join("history.json"), file).unwrap();
        let history = History::open(dir.path());
        assert_eq!(history.items().len(), 1);
        assert_eq!(history.items()[0].steps.len(), 1);
        assert!(!dir.path().join("history.damaged.json").exists());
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
            assert_eq!(r.event(&event, at(0)), []);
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
            .remove(0);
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
            [],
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
        let stopped = r.command(&UiCommand::Stop, at(3)).remove(0);
        assert_eq!(
            (stopped.request.as_str(), stopped.outcome, stopped.seconds),
            ("Book a table", Outcome::Stopped, 3.0)
        );
        assert_eq!(r.event(&phase(Phase::Resting), at(3)), []);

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
            .remove(0);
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
        assert_eq!(r.event(&ending, at(2)).remove(0).outcome, Outcome::Stuck);
    }

    #[test]
    fn silence_leaves_no_trace() {
        let mut r = Recorder::default();
        r.event(&phase(Phase::Listening), at(0));
        assert_eq!(r.event(&phase(Phase::Resting), at(2)), []);
        assert_eq!(r.command(&UiCommand::Stop, at(3)), []);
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
            r.command(&UiCommand::Stop, at(1)).remove(0).request,
            "Move it to Friday"
        );
    }

    fn waits(ids: &[&str]) -> UiEvent {
        let one = |id: &&str| Wait {
            id: id.to_string(),
            words: format!("I’ll click “{id}” when it appears"),
        };
        UiEvent::Waits {
            items: ids.iter().map(one).collect(),
        }
    }
    fn came(request: &str) -> UiEvent {
        UiEvent::Happened {
            request: request.into(),
        }
    }
    fn finished(summary: &str) -> UiEvent {
        UiEvent::Finished {
            summary: summary.into(),
            verified: true,
            seconds: 1.0,
            steps: 1,
        }
    }
    /// A task that ends in waiting for `id`.
    fn waiting_for(r: &mut Recorder, request: &str, ids: &[&str]) {
        let text = request.into();
        assert_eq!(r.command(&UiCommand::Submit { text }, at(0)), []);
        for event in [
            phase(Phase::Thinking),
            waits(ids),
            phase(Phase::Done),
            phase(Phase::Resting),
        ] {
            assert_eq!(r.event(&event, at(1)), [], "it is not over yet");
        }
    }
    fn all(r: &mut Recorder, events: &[UiEvent], when: u64) -> Vec<(String, String, Outcome)> {
        let items = events.iter().flat_map(|e| r.event(e, at(when)));
        items.map(|i| (i.request, i.summary, i.outcome)).collect()
    }
    fn entry(request: &str, summary: &str, outcome: Outcome) -> (String, String, Outcome) {
        (request.into(), summary.into(), outcome)
    }

    #[test]
    fn a_request_that_waits_is_written_down_once_with_its_real_end() {
        let request = "click Join when it appears";
        let told = [
            phase(Phase::Done),
            finished("Clicked “Join”"),
            phase(Phase::Resting),
        ];
        // Whatever the order in which the harness tells it.
        for before in [[waits(&[]), came(request)], [came(request), waits(&[])]] {
            let mut r = Recorder::default();
            waiting_for(&mut r, request, &["Join"]);
            let mut items = all(&mut r, &before, 900);
            items.extend(all(&mut r, &told, 901));
            items.extend(all(&mut r, &[phase(Phase::Listening)], 2_000));
            assert_eq!(items, [entry(request, "Clicked “Join”", Outcome::Done)]);
        }
    }

    #[test]
    fn a_result_that_is_owed_until_other_work_ends_is_no_second_entry() {
        let mut r = Recorder::default();
        waiting_for(&mut r, "click Join when it appears", &["Join"]);
        r.command(
            &UiCommand::Submit {
                text: "tidy up".into(),
            },
            at(100),
        );
        let mut items = all(&mut r, &[phase(Phase::Thinking), waits(&[])], 100);
        items.extend(all(&mut r, &[phase(Phase::Done), finished("Tidy")], 300));
        let owed = [
            came("click Join when it appears"),
            finished("Clicked “Join”"),
        ];
        items.extend(all(&mut r, &owed, 304));
        items.extend(all(&mut r, &[phase(Phase::Resting)], 900));
        assert_eq!(
            items,
            [
                entry("tidy up", "Tidy", Outcome::Done),
                entry(
                    "click Join when it appears",
                    "Clicked “Join”",
                    Outcome::Done
                ),
            ]
        );
    }

    #[test]
    fn what_is_waited_for_in_vain_is_one_line_for_each() {
        let line = |request| entry(request, "Stopped waiting", Outcome::Stopped);
        let mut r = Recorder::default();
        waiting_for(&mut r, "click Join", &["a"]);
        waiting_for(&mut r, "tell me when it is done", &["a", "b"]);
        // The button in the menu.
        r.command(&UiCommand::StopWaiting { id: "a".into() }, at(50));
        assert_eq!(all(&mut r, &[waits(&["b"])], 50), [line("click Join")]);
        // In words, which nobody here understands.
        assert_eq!(all(&mut r, &[waits(&[]), phase(Phase::Resting)], 60), []);
        assert!(r.settle(at(65)).is_empty(), "it may still be told");
        let late = r.settle(at(71));
        assert_eq!(late[0].request, "tell me when it is done");
        assert_eq!((late.len(), r.settle(at(99)).len()), (1, 0));

        // Stop during other work ends that and everything that is waited for.
        waiting_for(&mut r, "click Join", &["c"]);
        r.command(
            &UiCommand::Submit {
                text: "tidy up".into(),
            },
            at(100),
        );
        r.event(&phase(Phase::Thinking), at(100));
        assert_eq!(r.command(&UiCommand::Stop, at(101))[0].request, "tidy up");
        let ended = all(&mut r, &[phase(Phase::Resting), waits(&[])], 101);
        assert_eq!(ended, [line("click Join")]);
    }

    #[test]
    fn quitting_says_what_was_still_waited_for() {
        let mut r = Recorder::default();
        waiting_for(&mut r, "click Join", &["a"]);
        waiting_for(&mut r, "tell me when it is done", &["a", "b"]);
        let items = r.quit(at(500));
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.outcome == Outcome::Stopped));
        assert_eq!(items[0].summary, "Tippamitt was closed before it happened");
        assert_ne!(items[0].id, items[1].id);
        assert_eq!(all(&mut r, &[waits(&[]), phase(Phase::Resting)], 500), []);
    }

    #[test]
    fn work_that_quitting_cuts_short_is_written_down_at_once_and_only_once() {
        let mut r = Recorder::default();
        let text = "tidy up".to_owned();
        r.command(&UiCommand::Submit { text }, at(0));
        r.event(&phase(Phase::Thinking), at(0));
        let items = r.quit(at(5));
        assert_eq!(items.len(), 1);
        assert_eq!(
            (items[0].request.as_str(), items[0].outcome),
            ("tidy up", Outcome::Stopped)
        );
        assert_eq!(all(&mut r, &[phase(Phase::Resting)], 6), []);
    }

    #[test]
    fn a_lesson_is_one_entry_with_the_persons_words() {
        let mut r = Recorder::default();
        let request = "Show me how to print this";
        r.command(
            &UiCommand::Submit {
                text: request.into(),
            },
            at(0),
        );
        let turn = |number| UiEvent::YourTurn {
            id: format!("t{number}"),
            number,
            text: "Click “Print…”".into(),
        };
        let items = all(
            &mut r,
            &[
                UiEvent::Lesson { on: true },
                phase(Phase::Thinking),
                phase(Phase::Yielded),
                turn(1),
                phase(Phase::Thinking),
                phase(Phase::Yielded),
                turn(2),
                UiEvent::Lesson { on: false },
                phase(Phase::Done),
                finished("You did it in 2 steps"),
                phase(Phase::Resting),
            ],
            1,
        );
        assert_eq!(
            items,
            [entry(request, "You did it in 2 steps", Outcome::Done)]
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
