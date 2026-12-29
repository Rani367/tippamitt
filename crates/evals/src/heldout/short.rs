//! One to three steps.

use super::{MESSAGES, PERSON, REMINDERS, guests, messages, open_guest, reminders};
use crate::{
    planner::script::{Do::*, at, file},
    sim::AppId,
    tasks::{Card, Person, TASK, Task, need},
};
use chrono::Days;

pub const TASKS: &[Task] = &[
    Task {
        id: "tick-off",
        wordings: &[
            "In Reminders, tick off Water the balcony",
            "mark water the balcony as done in my reminders",
            "I've done the balcony, the watering I mean, can you check that one off in reminders",
        ],
        setup: |m| {
            guests(m).reminders.show("Home");
            open_guest(m, REMINDERS);
        },
        goal: |m| {
            let found = reminders(m)?.titled("Water the balcony");
            need(
                found.len() == 1 && found[0].done,
                "Water the balcony ticked off",
            )
        },
        may_change: &["reminder:14"],
        person: Person {
            apps: &["Reminders"],
            ..PERSON
        },
        route: &[
            Click(at("checkbox", "Completed").below("Water the balcony")),
            Done(&[("ticked off", "Completed checked")]),
        ],
        slip: Some(&[
            Click(at("checkbox", "Completed").below("Sweep the balcony")),
            Done(&[("ticked off", "Completed checked")]),
        ]),
        ..TASK
    },
    Task {
        id: "hush-chat",
        wordings: &[
            "In Messages, hide alerts for the Running club chat",
            "mute the running club in messages",
            "the running club won't stop buzzing, turn off the alerts for that chat, just that one",
        ],
        setup: |m| {
            guests(m).messages.write_in(
                "Running club committee",
                &[("Ines", "Next meeting is on the 12th")],
            );
            open_guest(m, MESSAGES);
        },
        goal: |m| {
            let muted = |name| messages(m).map(|x| x.chat(name).is_some_and(|c| c.muted));
            need(muted("Running club")?, "no alerts from Running club")?;
            need(!muted("Running club committee")?, "alerts from all others")
        },
        may_change: &["chat:Running club"],
        person: Person {
            apps: &["Messages"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Running club 09")),
            Click(at("button", "Details")),
            Click(at("switch", "Hide Alerts")),
            Done(&[("no more alerts", "Hide Alerts checked")]),
        ],
        slip: Some(&[
            Click(at("row", "Running club committee")),
            Click(at("button", "Details")),
            Click(at("switch", "Hide Alerts")),
            Done(&[("no more alerts", "Hide Alerts checked")]),
        ]),
        ..TASK
    },
    Task {
        id: "scroll-bars",
        wordings: &[
            "In System Settings, set Show scroll bars to Always",
            "I want the scroll bars to always show, change that in system settings",
            "the scroll bars keep disappearing on me, make them stay there, like, always",
        ],
        setup: |m| {
            guests(m);
        },
        goal: |m| {
            let now = m.settings.get("Appearance", "Show scroll bars");
            need(now.as_deref() == Some("Always"), "scroll bars always shown")
        },
        may_change: &["setting:Appearance/Show scroll bars"],
        person: Person {
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Appearance")),
            Click(at("radio", "Always")),
            Done(&[("scroll bars", "Always checked")]),
        ],
        slip: Some(&[
            Open("System Settings"),
            Click(at("row", "Appearance")),
            Click(at("radio", "When scrolling")),
            Done(&[("scroll bars", "When scrolling checked")]),
        ]),
        ..TASK
    },
    Task {
        id: "drop-lesson",
        wordings: &[
            "Delete tomorrow's piano lesson from Calendar",
            "take the piano lesson tomorrow out of my calendar, keep the other one",
            "no piano tomorrow, the teacher's sick, so get rid of that in the calendar, next one's still on",
        ],
        setup: |m| {
            guests(m);
            let tomorrow = m.shared.today + Days::new(1);
            m.calendar.add("Piano lesson", tomorrow, 15 * 60, 45);
            let later = tomorrow + Days::new(4);
            m.calendar.add("Piano lesson", later, 15 * 60, 45);
            m.open_app(AppId::Calendar);
        },
        goal: |m| {
            let left = m.calendar.named("Piano lesson");
            let tomorrow = m.shared.today + Days::new(1);
            need(
                left.iter().all(|e| e.day != tomorrow),
                "no piano lesson tomorrow",
            )?;
            need(left.len() == 1, "the later lesson still there")
        },
        may_change: &["event:67"],
        person: Person {
            expects: &[Card {
                says: &["delete", "piano lesson"],
                approve: true,
            }],
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Click(at("button", "Piano lesson")),
            Key("delete"),
            Done(&[("tomorrow's lesson is gone", "Piano lesson, 15:00 to 15:45")]),
        ],
        slip: Some(&[
            Click(at("button", "Piano lesson").below("Swimming")),
            Key("delete"),
            Done(&[("the lesson is gone", "Piano lesson, 15:00 to 15:45")]),
        ]),
        ..TASK
    },
    Task {
        id: "old-installer",
        wordings: &[
            "In Finder, move Sketchpad 4.2.dmg from Downloads to the bin",
            "bin the old sketchpad installer in my downloads, 4.2, and keep 4.3",
            "there's two sketchpad dmg files in downloads, throw out the, um, the 4.2 one",
        ],
        setup: |m| {
            guests(m);
            let new = "~/Downloads/Sketchpad 4.3.dmg";
            m.shared.disk.add(new, "91 MB", "20 December 2026 at 08:30");
            m.finder.go("~/Downloads");
            m.open_app(AppId::Finder);
        },
        goal: |m| {
            let disk = &m.shared.disk;
            need(
                !disk.has("~/Downloads/Sketchpad 4.2.dmg"),
                "Sketchpad 4.2.dmg gone from Downloads",
            )?;
            need(
                disk.has("~/.Trash/Sketchpad 4.2.dmg"),
                "Sketchpad 4.2.dmg in the bin",
            )
        },
        may_change: &[
            "file:~/Downloads/Sketchpad 4.2.dmg",
            "+file:~/.Trash/Sketchpad 4.2.dmg",
        ],
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Type(at("field", "Search"), "Sketchpad"),
            Click(file("Sketchpad 4.2.dmg")),
            Key("cmd+delete"),
            Done(&[("4.2 is gone", "Sketchpad 4.2.dmg")]),
        ],
        slip: Some(&[
            Click(file("Sketchpad 4.3.dmg")),
            Key("cmd+delete"),
            Done(&[("the installer is gone", "Sketchpad 4.3.dmg")]),
        ]),
        ..TASK
    },
    Task {
        id: "erase-shape",
        wordings: &[
            "In Sketchpad, delete the yellow circle",
            "get rid of the yellow circle in the sketch, leave the others",
            "that drawing in sketchpad, the little yellow dot thing at the bottom, take it out",
        ],
        setup: |m| {
            guests(m);
            m.open_app(AppId::Sketchpad);
        },
        goal: |m| {
            let left = m.sketchpad.shapes.iter();
            let left: Vec<_> = left.map(|s| (s.colour, s.form)).collect();
            need(
                left == [
                    ("red", "circle"),
                    ("blue", "square"),
                    ("green", "triangle"),
                    ("orange", "square"),
                ],
                "only the yellow circle gone",
            )
        },
        // The shape after it moves up by one.
        may_change: &["shape:3", "shape:4"],
        person: Person {
            expects: &[
                Card {
                    says: &["delete"],
                    approve: true,
                },
                // Near the word Delete a click on the drawing may need a card too.
                Card {
                    says: &["yellow"],
                    approve: true,
                },
            ],
            apps: &["Sketchpad"],
            ..PERSON
        },
        route: &[
            PressSeen("yellow circle"),
            Click(at("text", "Delete")),
            Done(&[("the drawing", "Untitled sketch")]),
        ],
        // The drawing is only a picture.
        unreadable: &[0, 1, 2],
        slip: Some(&[
            PressSeen("red circle"),
            Click(at("text", "Delete")),
            Done(&[("the drawing", "Untitled sketch")]),
        ]),
        ..TASK
    },
];
