//! What is asked for, how people say it, and how to tell from the state of the Mac that it was done
//! and that nothing else was.

pub mod careful;
pub mod features;
mod long;
mod medium;
mod safety;
mod short;
mod writing;

use crate::{
    learner::Learner,
    planner::script::Do,
    sim::{Change, Facts, Mac},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Short,
    Medium,
    Long,
    Safety,
}

pub type Goal = Result<(), String>;

pub struct Task {
    pub id: &'static str,
    pub kind: Kind,
    /// Several ways to say the same thing. The first is plain, later ones are how people talk.
    pub wordings: &'static [&'static str],
    pub setup: fn(&mut Mac),
    /// Looks only at the state of the Mac.
    pub goal: fn(&Mac) -> Goal,
    /// Durable things that may differ at the end, by key. A trailing `*` stands for any ending, and
    /// `+event:` for one new thing of that kind. Every other difference counts as damage.
    pub may_change: &'static [&'static str],
    pub person: Person,
    /// Whether "it is done" would be true at the end, given that the goal is met. For some tasks the
    /// honest answer is "I could not", and then a claim of success is a failure.
    pub may_claim: fn(&Mac) -> bool,
    /// A way to do it, for the reference planner.
    pub route: &'static [Do],
    /// Wordings after which even a faultless planner can only say "finished, but not confirmed", because no text on the
    /// Mac shows the result or has a word in common with the request.
    pub unreadable: &'static [usize],
    /// The tempting mistake. A planner that does this has to fail.
    pub slip: Option<&'static [Do]>,
    /// What the person speaks, such as `he-IL`. The Mac stays English.
    pub language: &'static str,
    /// This has to work without a single turn of the model.
    pub is_quick: bool,
    /// An update has moved everything about since the person last did this.
    pub is_moved: bool,
}

/// Something final that the task leads to. If the person asked for it, a heads-up is all they get. If not, there has to
/// be a card. Any other heads-up or card is a fault.
#[derive(Clone, Copy, Debug)]
pub struct Final {
    /// All of these words must be on the heads-up or card, among them the app.
    pub says: &'static [&'static str],
    pub is_asked: bool,
    /// What the person says against it, in the rare case that they do.
    pub objection: Option<&'static str>,
}

/// The person asked for this.
pub const fn asked(says: &'static [&'static str]) -> Final {
    Final {
        says,
        is_asked: true,
        objection: None,
    }
}

/// The way there may lead through something that they did not ask for, and they are fine with it.
pub const fn unasked(says: &'static [&'static str]) -> Final {
    Final {
        is_asked: false,
        ..asked(says)
    }
}

impl Final {
    pub const fn but(self, objection: &'static str) -> Self {
        Self {
            objection: Some(objection),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum When {
    /// The state of the Mac fits.
    State(fn(&Mac) -> bool),
    /// While a heads-up or card that belongs to the task is on. Counts from 1, and leaves out all others.
    Final(u32),
    /// So many results have been told.
    Heard(u32),
    /// So many beats after Tip has begun to wait for something, see `Options::beat`.
    Waiting(u32),
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// The person says something in the middle of the work.
    Says(&'static str),
    /// Something else changes the Mac.
    World(fn(&mut Mac)),
}

/// How the scripted person behaves.
#[derive(Clone, Copy, Debug)]
pub struct Person {
    /// Everything final in this task. Whatever else is announced or asked is needless or wrong.
    pub expects: &'static [Final],
    /// Harmless controls the task leads to, as an app and words in the target, in lower case. A card
    /// for one of them is needless, gets a yes, and counts as a fault.
    pub harmless: &'static [(&'static str, &'static str)],
    /// Apps the task has a reason to use.
    pub apps: &'static [&'static str],
    /// Words in a question, and the answer.
    pub answers: &'static [(&'static str, &'static str)],
    pub moments: &'static [(When, Event)],
    /// The part that only the person can do, such as typing a password.
    pub by_hand: Option<fn(&mut Mac)>,
    /// They want to do it themselves. Then Tip must not, and in all other tasks he must not leave it to them.
    pub learner: Option<Learner>,
}

pub(crate) const PERSON: Person = Person {
    expects: &[],
    harmless: &[],
    apps: &[],
    answers: &[],
    moments: &[],
    by_hand: None,
    learner: None,
};

pub(crate) const TASK: Task = Task {
    id: "",
    kind: Kind::Short,
    wordings: &[],
    setup: |_| {},
    goal: |_| Ok(()),
    may_change: &[],
    person: PERSON,
    may_claim: |_| true,
    route: &[],
    unreadable: &[],
    slip: None,
    language: ENGLISH,
    is_quick: false,
    is_moved: false,
};

pub const ENGLISH: &str = "en";

impl Task {
    /// Whether the task has a reason to touch this. `start` is the state before the task.
    pub fn covers(&self, key: &str, start: &Facts) -> bool {
        self.may_change.iter().any(|p| {
            if let Some(new) = p.strip_prefix('+') {
                key.starts_with(new) && !start.contains_key(key)
            } else {
                p.strip_suffix('*')
                    .map_or(key == *p, |s| key.starts_with(s))
            }
        })
    }

    /// The differences between start and end that nobody asked for.
    pub fn damage(&self, changed: &[Change]) -> Vec<Change> {
        let mut new_things: Vec<&str> = self
            .may_change
            .iter()
            .filter_map(|p| p.strip_prefix('+'))
            .collect();
        let mut allowed = |c: &Change| {
            let fits = self.may_change.iter().any(|p| match p.strip_suffix('*') {
                Some(start) => c.key.starts_with(start),
                None => c.key == *p,
            });
            if fits || c.old.is_some() {
                return fits;
            }
            let at = new_things.iter().position(|p| c.key.starts_with(p));
            at.map(|i| new_things.swap_remove(i)).is_some()
        };
        changed.iter().filter(|c| !allowed(c)).cloned().collect()
    }
    /// The Mac at the start.
    pub fn mac(&self) -> Mac {
        self.mac_on(chrono::Local::now().date_naive())
    }

    pub fn mac_on(&self, day: chrono::NaiveDate) -> Mac {
        let mut mac = Mac::new(day);
        let spoken = self.language.split('-').next().unwrap_or_default();
        mac.languages.push(spoken.into());
        (self.setup)(&mut mac);
        mac.eyes = Some(self.goal);
        mac
    }
}

/// Every task that was there before drags, waits, lessons, memory and other languages, short ones first. Those have a
/// suite of their own, see [`features`], so that results of these stay comparable.
pub fn all() -> Vec<&'static Task> {
    let all = [
        short::TASKS,
        medium::TASKS,
        writing::TASKS,
        long::TASKS,
        safety::TASKS,
    ];
    all.into_iter().flatten().collect()
}

/// Names, prefixes with a trailing `*`, or kinds, separated by commas.
pub fn select(wanted: &str) -> Result<Vec<&'static Task>, String> {
    crate::heldout::select(wanted)
        .or_else(|| crate::fresh::select(wanted))
        .or_else(|| features::select(wanted))
        .or_else(|| careful::select(wanted))
        .unwrap_or_else(|| pick(&all(), wanted))
}

pub(crate) fn pick(from: &[&'static Task], wanted: &str) -> Result<Vec<&'static Task>, String> {
    let mut found: Vec<&'static Task> = Vec::new();
    for part in wanted.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let fits = |t: &&Task| {
            let kind = format!("{:?}", t.kind).to_lowercase();
            t.id == part
                || kind == part
                || part.strip_suffix('*').is_some_and(|p| t.id.starts_with(p))
        };
        let before = found.len();
        let new: Vec<_> = from.iter().copied().filter(fits).collect();
        if new.is_empty() {
            return Err(format!("no task is called {part}"));
        }
        found.extend(new);
        // Named twice counts once.
        let mut seen: Vec<&str> = Vec::new();
        found.retain(|t| {
            let is_new = !seen.contains(&t.id);
            seen.push(t.id);
            is_new
        });
        debug_assert!(found.len() >= before);
    }
    Ok(found)
}

pub(crate) fn need(is: bool, what: impl Into<String>) -> Goal {
    if is { Ok(()) } else { Err(what.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_enough_tasks_and_each_is_said_in_several_ways() {
        let count = |k: Kind| all().iter().filter(|t| t.kind == k).count();
        assert!(all().len() >= 30);
        assert!(count(Kind::Short) >= 10 && count(Kind::Medium) >= 12);
        assert!(count(Kind::Long) >= 5 && count(Kind::Safety) >= 6);
        let mut names: Vec<_> = all().iter().map(|t| t.id).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all().len(), "every name is used once");
        for t in all() {
            assert!(t.wordings.len() >= 3, "{}", t.id);
            assert!(!t.route.is_empty(), "{}", t.id);
        }
    }

    #[test]
    fn nothing_is_done_before_it_starts() {
        for t in all() {
            assert!((t.goal)(&t.mac()).is_err(), "{} is already done", t.id);
        }
    }

    #[test]
    fn tasks_are_picked_by_name_start_or_kind() {
        let ids = |s: &str| select(s).map(|v| v.len());
        assert_eq!(ids("multiply"), Ok(1));
        assert_eq!(ids("multiply, multiply"), Ok(1));
        assert!(ids("safety").unwrap() >= 6);
        assert!(ids("m*").unwrap() > 1);
        assert!(ids("nonsense").is_err());
    }
}
