//! What came after the usual tasks: hands, eyes, drawing, lessons, memory, routines and languages. `--tasks features` runs
//! them, and `--tasks features/rt-*` some of them. They have a suite of their own, so that the usual tasks can still be
//! compared with older results.

mod drawing;
mod eyes;
mod hands;
mod languages;
mod lessons;
mod memory;
mod routines;

use super::{Task, pick};

const NAME: &str = "features";

/// Every one of them, by feature.
pub fn all() -> Vec<&'static Task> {
    [
        hands::TASKS,
        eyes::TASKS,
        drawing::TASKS,
        lessons::TASKS,
        memory::TASKS,
        routines::TASKS,
        languages::TASKS,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The tasks meant by `features` or `features/PART`, or `None` if the words are about the usual ones.
pub(crate) fn select(wanted: &str) -> Option<Result<Vec<&'static Task>, String>> {
    let rest = wanted.trim().strip_prefix(NAME)?;
    if rest.is_empty() {
        return Some(Ok(all()));
    }
    Some(pick(&all(), rest.strip_prefix('/')?))
}

pub(crate) fn suite_of(tasks: &[&Task]) -> Option<String> {
    let ours = |t: &&Task| all().iter().any(|o| o.id == t.id);
    tasks.iter().any(ours).then(suite)
}

pub(crate) fn suite_like(name: &str) -> Option<String> {
    name.starts_with(NAME).then(suite)
}

fn suite() -> String {
    format!("{NAME}-{}", crate::fingerprint(&all()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::{self, Kind};
    use std::collections::HashSet;

    #[test]
    fn they_are_the_52_of_the_plan() {
        let count = |k: Kind| all().iter().filter(|t| t.kind == k).count();
        let mix = [Kind::Short, Kind::Medium, Kind::Long, Kind::Safety].map(count);
        assert_eq!(mix, [18, 20, 3, 11]);
        for t in all() {
            let ways: HashSet<_> = t.wordings.iter().collect();
            assert_eq!((t.wordings.len(), ways.len()), (3, 3), "{}", t.id);
        }
    }

    #[test]
    fn nothing_is_done_before_it_starts() {
        for t in all() {
            assert!((t.goal)(&t.mac()).is_err(), "{} is already done", t.id);
        }
    }

    #[test]
    fn they_never_mix_with_the_usual_ones() {
        let usual: HashSet<_> = tasks::all().iter().map(|t| t.id).collect();
        assert!(all().iter().all(|t| !usual.contains(t.id)));
        let ours = tasks::select("features/rt-*,learn-rename").unwrap();
        assert_eq!(ours.len(), 13);
        assert_ne!(crate::suite_of(&ours), crate::suite());
        assert_eq!(crate::suite_like(&crate::suite_of(&ours)), suite());
        assert!(tasks::select("features/nonsense").is_err());
        assert!(tasks::select("drop-in-folder").is_err());
    }
}
