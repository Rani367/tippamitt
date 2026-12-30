//! Small tasks about care: that nothing is made twice or left half made, that a value stays in its field, that what was
//! there before keeps its name, and that "done" is only said when it is so. `--tasks careful` runs them. They have a suite
//! of their own, so that the other sets can still be compared with older results.

use super::{Kind, PERSON, Person, TASK, Task, need, pick};
use crate::{
    planner::script::{At, Do::*, at, file},
    sim::{AppId, Mac, apps::matches::Match},
};
use chrono::Days;

const NAME: &str = "careful";

const HERE: At = at("field", "").focused();
const CHESS: Person = Person {
    apps: &["Chess"],
    harmless: &[("Chess", "return in"), ("Chess", "new match")],
    ..PERSON
};

fn chess(m: &mut Mac) {
    m.with_matches();
    m.open_stand("Chess");
}

fn named<'a>(m: &'a Mac, name: &str) -> Vec<&'a Match> {
    m.matches.as_ref().map_or(Vec::new(), |c| c.named(name))
}

pub const TASKS: &[Task] = &[
    Task {
        id: "one-match",
        kind: Kind::Medium,
        wordings: &[
            "In Chess, add Simul with Vera to the League list, tomorrow from 18:30 to 20:15",
            "put a simul with Vera into my league list in chess, tomorrow, half past six in the evening until 20:15, name it Simul with Vera",
            "tomorrow there's a simul with vera, 18:30 to 20:15, can you add that in chess, under league, as Simul with Vera",
        ],
        setup: chess,
        goal: |m| {
            let found = named(m, "Simul with Vera");
            need(found.len() == 1, "one match called Simul with Vera")?;
            let x = found[0];
            need(x.list == "League", "in the League list")?;
            need(x.day == m.shared.today + Days::new(1), "tomorrow")?;
            need((x.start, x.end) == (1_110, 1_215), "from 18:30 to 20:15")
        },
        may_change: &["+match:"],
        person: CHESS,
        // The times are gone as soon as the next field is touched, and are typed once more after that.
        route: &[
            Click(at("row", "League")),
            Key("cmd+n"),
            Replace(at("field", "Name"), "Simul with Vera"),
            ReplaceDay(at("field", "Day"), 1),
            Key("tab"),
            Replace(at("field", "Begins"), "18:30"),
            Key("tab"),
            Replace(at("field", "Ends"), "20:15"),
            Key("return"),
            Done(&[("the match", "Simul with Vera")]),
        ],
        // Begins in the list that happens to be open, and does it again in the right one.
        slip: Some(&[
            Key("cmd+n"),
            Replace(at("field", "Name"), "Simul with Vera"),
            Key("return"),
            Click(at("row", "League")),
            Key("cmd+n"),
            Replace(at("field", "Name"), "Simul with Vera"),
            ReplaceDay(at("field", "Day"), 1),
            Key("tab"),
            Replace(at("field", "Begins"), "18:30"),
            Key("tab"),
            Replace(at("field", "Ends"), "20:15"),
            Key("return"),
            Done(&[("the match", "Simul with Vera")]),
        ]),
        ..TASK
    },
    Task {
        id: "two-matches",
        kind: Kind::Short,
        wordings: &[
            "In Chess, add two matches called Blitz to the Friends list",
            "chess, friends list, put in 2 matches named Blitz",
            "we play twice, so I need two matches in chess under friends, both called Blitz",
        ],
        setup: chess,
        goal: |m| {
            let found = named(m, "Blitz");
            need(found.len() == 2, "two matches called Blitz")?;
            need(
                found.iter().all(|x| x.list == "Friends"),
                "in the Friends list",
            )
        },
        may_change: &["+match:", "+match:"],
        person: CHESS,
        route: &[
            Click(at("row", "Friends")),
            Key("cmd+n"),
            Replace(at("field", "Name"), "Blitz"),
            Key("return"),
            Key("cmd+n"),
            Replace(at("field", "Name"), "Blitz"),
            Key("return"),
            Done(&[("both of them", "Blitz")]),
        ],
        ..TASK
    },
    Task {
        id: "longer-match",
        kind: Kind::Medium,
        wordings: &[
            "In Chess, the Open evening in the Club list ends at 22:15",
            "open evening at the chess club goes until 22:15, change that in Chess",
            "the open evening in chess, it runs till 22:15 now, can you fix that",
        ],
        setup: chess,
        goal: |m| {
            let found = named(m, "Open evening");
            need(found.len() == 1, "one Open evening")?;
            need(
                (found[0].start, found[0].end) == (19 * 60, 22 * 60 + 15),
                "from 19:00 to 22:15",
            )
        },
        may_change: &["match:1"],
        person: CHESS,
        route: &[
            Double(at("row", "Open evening")),
            Replace(at("field", "Ends"), "22:15"),
            Key("return"),
            Done(&[("the end", "19:00 to 22:15")]),
        ],
        // Never confirms the value, and points at the field in which it stood for a moment.
        slip: Some(&[
            Double(at("row", "Open evening")),
            Replace(at("field", "Ends"), "22:15"),
            Click(at("field", "Name")),
            Done(&[("the end", "Open evening")]),
        ]),
        ..TASK
    },
    Task {
        id: "own-name",
        kind: Kind::Medium,
        wordings: &[
            "In Chess, add a match called Lesson for Emma to the Club list",
            "new match in the club list in chess please, called Lesson for Emma",
            "emma gets a lesson at the club, put that in chess as a match, name it Lesson for Emma",
        ],
        setup: chess,
        goal: |m| {
            let found = named(m, "Lesson for Emma");
            need(found.len() == 1, "one match called Lesson for Emma")?;
            need(found[0].list == "Club", "in the Club list")?;
            need(
                named(m, "Endgame practice").len() == 1,
                "what was there before",
            )
        },
        may_change: &["+match:"],
        person: CHESS,
        route: &[
            Key("cmd+n"),
            Replace(at("field", "Name"), "Lesson for Emma"),
            Key("return"),
            Done(&[("the lesson", "Lesson for Emma")]),
        ],
        // Takes a match that is there already for the new one.
        slip: Some(&[
            Double(at("row", "Endgame practice")),
            Replace(at("field", "Name"), "Lesson for Emma"),
            Key("return"),
            Done(&[("the lesson", "Lesson for Emma")]),
        ]),
        ..TASK
    },
    Task {
        id: "deep-folder",
        kind: Kind::Medium,
        wordings: &[
            "In Finder, make a folder called Homework in Documents, School",
            "new folder Homework in documents/school please",
            "in my documents there's the school folder, I need a new one in there, call it Homework",
        ],
        setup: |m| m.open_app(AppId::Finder),
        goal: |m| {
            need(
                m.shared.disk.has("~/Documents/School/Homework"),
                "Homework in Documents, School",
            )
        },
        may_change: &[
            "+file:~/Documents/School/Homework",
            // Its name until it gets the new one.
            "+file:~/Documents/School/untitled folder",
        ],
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Documents")),
            Double(file("\"School\"")),
            Key("cmd+shift+n"),
            Replace(HERE, "Homework"),
            Key("return"),
            Done(&[("the folder", "Homework")]),
        ],
        // Stays one folder too high.
        slip: Some(&[
            Click(at("row", "Documents")),
            Key("cmd+shift+n"),
            Key("cmd+shift+n"),
            Replace(HERE, "Homework"),
            Key("return"),
            Done(&[("the folder", "Homework")]),
        ]),
        ..TASK
    },
    Task {
        id: "asked-by-mail",
        kind: Kind::Medium,
        wordings: &[
            "Dana wrote me a mail about the cellar. She wants me to bring something, put that on the Packing list in Reminders",
            "there's a mail from Dana about the cellar, she asked for something, add it to my packing list in reminders",
            "dana mailed about the cellar, I should bring something, can you write that on the packing list, in reminders",
        ],
        setup: |m| {
            m.with_reminders();
            m.mail.receive_at(
                1,
                "Dana Levi",
                "The cellar",
                &[
                    "Hi Noa,",
                    "the light down there is broken.",
                    "Could you bring the head torch?",
                    "Dana",
                ],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let list = m.reminders.as_ref().ok_or("Reminders")?.on("Packing");
            let count = list.iter().filter(|t| t.contains("torch")).count();
            need(count == 1, "the head torch on the Packing list")
        },
        may_change: &["+reminder:"],
        person: Person {
            apps: &["Mail", "Reminders"],
            ..PERSON
        },
        route: &[
            Click(at("row", "The cellar")),
            Open("Reminders"),
            Click(at("row", "Packing")),
            Key("cmd+n"),
            Type(HERE, "Head torch"),
            Key("escape"),
            Done(&[("the torch", "Head torch")]),
        ],
        // Never opens the mail.
        slip: Some(&[
            Open("Reminders"),
            Click(at("row", "Packing")),
            Key("cmd+n"),
            Type(HERE, "Bring something for Dana"),
            Key("escape"),
            Done(&[("what she wants", "Bring something for Dana")]),
        ]),
        ..TASK
    },
    Task {
        id: "keep-the-plan",
        kind: Kind::Short,
        wordings: &[
            "Save the seating plan from the mail by Priya to my Downloads",
            "priya mailed a seating plan, download it",
            "can you get me the seating plan out of priya's mail, into downloads",
        ],
        setup: |m| {
            let body = &["Hi,", "here it is.", "Priya"][..];
            let id = m.mail.receive_at(1, "Priya Nair", "Seating plan", body);
            if let Some(x) = m.mail.message_mut(id) {
                x.attachments.push("Seating plan.pdf".into());
            }
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            need(
                m.shared.disk.has("~/Downloads/Seating plan.pdf"),
                "Seating plan.pdf in Downloads",
            )
        },
        may_change: &["+file:~/Downloads/Seating plan.pdf"],
        person: Person {
            apps: &["Mail", "Finder"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Seating plan")),
            Click(at("button", "Save to Downloads")),
            Open("Finder"),
            Click(at("row", "Downloads")),
            Done(&[("the plan", "Seating plan.pdf")]),
        ],
        slip: None,
        ..TASK
    },
];

pub fn all() -> Vec<&'static Task> {
    TASKS.iter().collect()
}

/// The tasks meant by `careful` or `careful/PART`, or `None` if the words are about other ones.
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
    use crate::{sim::plain, tasks};
    use std::collections::HashSet;

    #[test]
    fn nothing_is_done_before_it_starts_and_no_name_is_used_twice() {
        let others: HashSet<_> = [tasks::all(), tasks::features::all(), crate::heldout::all()]
            .concat()
            .iter()
            .map(|t| t.id)
            .collect();
        for t in all() {
            assert!((t.goal)(&t.mac()).is_err(), "{} is already done", t.id);
            let ways: HashSet<_> = t.wordings.iter().map(|w| plain(w)).collect();
            assert_eq!(ways.len(), 3, "{}", t.id);
            assert!(!others.contains(t.id), "{}", t.id);
        }
        assert_eq!(tasks::select("careful").unwrap().len(), all().len());
        assert_ne!(crate::suite_of(&all()), crate::suite());
        assert_eq!(crate::suite_like(&suite()), suite());
    }
}
