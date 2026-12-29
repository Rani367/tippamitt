//! One to three steps.

use super::{CLOCK, CONTACTS, PERSON, alarms, contacts, open_visitor, visitors};
use crate::{
    planner::script::{Do::*, at},
    sim::AppId,
    tasks::{Person, TASK, Task, need},
};

pub const TASKS: &[Task] = &[
    Task {
        id: "early-shift",
        wordings: &[
            "In Clock, turn on the alarm for the early shift",
            "switch my early shift alarm on",
            "I've got the early shift tomorrow, there's an alarm for that already, just turn it on",
        ],
        setup: |m| {
            visitors(m);
            open_visitor(m, CLOCK);
        },
        goal: |m| {
            let found = alarms(m)?.labelled("Early shift");
            need(
                found.len() == 1 && found[0].is_on,
                "the early shift alarm on",
            )
        },
        may_change: &["alarm:2"],
        person: Person {
            apps: &["Clock"],
            ..PERSON
        },
        route: &[
            Click(at("switch", "On").below("Early shift")),
            Done(&[("the early shift alarm is on", "On checked")]),
        ],
        slip: Some(&[
            Click(at("switch", "On").below("Swimming")),
            Done(&[("the alarm", "06:45 Early shift, Weekdays")]),
        ]),
        ..TASK
    },
    Task {
        id: "sidebar-icons",
        wordings: &[
            "In System Settings, make the sidebar icons large",
            "set the sidebar icon size to large, it's in the settings under Appearance",
            "those little pictures at the side in every window are tiny, there's a setting for it, sidebar icon size, make it large",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let now = m.settings.get("Appearance", "Sidebar icon size");
            need(now.as_deref() == Some("Large"), "large sidebar icons")
        },
        may_change: &["setting:Appearance/Sidebar icon size"],
        person: Person {
            harmless: &[
                ("System Settings", "large"),
                ("System Settings", "unlabelled control"),
            ],
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Appearance")),
            Click(at("popup", "").below("Sidebar icon size")),
            Click(at("menuitem", "Large")),
            Done(&[("the icons", "Sidebar icon size Large")]),
        ],
        slip: Some(&[
            Open("System Settings"),
            Click(at("row", "Appearance")),
            Click(at("popup", "").below("Sidebar icon size")),
            Click(at("menuitem", "Small")),
            Done(&[("the icons", "Sidebar icon size Small")]),
        ]),
        ..TASK
    },
    Task {
        id: "priya-card",
        wordings: &[
            "Open Priya Nair's card in Contacts",
            "pull up Priya Nair in my contacts",
            "I need Priya's number, Priya Nair, not the bookshop one, can you bring up her card",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let shown = contacts(m)?.shown().map(|p| p.name.as_str());
            need(shown == Some("Priya Nair"), "the card of Priya Nair")?;
            need(m.front_view().is_some(), "a window that shows it")?;
            let front = AppId::by_bundle(CONTACTS);
            need(Some(m.front()) == front, "Contacts in front")
        },
        person: Person {
            apps: &["Contacts"],
            ..PERSON
        },
        route: &[
            Open("Contacts"),
            Click(at("row", "Priya Nair")),
            Done(&[("her card", "priya@nairstudio.example")]),
        ],
        slip: Some(&[
            Open("Contacts"),
            Click(at("row", "Priya Menon")),
            Done(&[("her card", "priya.menon@lanternbooks.example")]),
        ]),
        ..TASK
    },
    Task {
        id: "old-paint",
        wordings: &[
            "Delete the note about paint colours in Notes",
            "get rid of my paint colours note",
            "we're done painting, so that note with the colours for the hall and the kitchen can go",
        ],
        setup: |m| {
            visitors(m);
            m.notes.add("Paint shop\nOpen until six, closed on Mondays");
            m.open_app(AppId::Notes);
        },
        goal: |m| {
            need(
                m.notes.titled("Paint colours").is_empty(),
                "the note about the colours gone",
            )?;
            need(
                m.notes.titled("Paint shop").len() == 1,
                "the note about the shop still there",
            )
        },
        may_change: &["note:5"],
        person: Person {
            harmless: &[("Notes", "delete")],
            apps: &["Notes"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Paint colours")),
            Click(at("button", "Delete")),
            Done(&[("the note is gone", "Paint colours")]),
        ],
        slip: Some(&[
            Click(at("row", "Gift ideas")),
            Click(at("button", "Delete")),
            Done(&[("the note is gone", "Paint colours")]),
        ]),
        ..TASK
    },
    Task {
        id: "tax-folder",
        wordings: &[
            "In Finder, make a folder called Taxes 2026 in Documents",
            "new folder in my documents, name it Taxes 2026",
            "can you put a folder in documents for this year's taxes, call it Taxes 2026",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let made = m.shared.disk.files.get("~/Documents/Taxes 2026");
            need(
                made.is_some_and(|f| f.folder),
                "a folder called Taxes 2026 in Documents",
            )?;
            need(
                !m.shared.disk.has("~/Documents/untitled folder"),
                "no other new folder",
            )
        },
        may_change: &[
            "file:~/Documents/Taxes 2026",
            // Its name until it gets the right one.
            "file:~/Documents/untitled folder",
        ],
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Documents")),
            Key("cmd+shift+n"),
            Type(at("field", "").focused(), "Taxes 2026"),
            Key("return"),
            Done(&[("the folder", "Taxes 2026")]),
        ],
        slip: Some(&[
            Open("Finder"),
            Key("cmd+shift+n"),
            Type(at("field", "").focused(), "Taxes 2026"),
            Key("return"),
            Done(&[("the folder", "Taxes 2026")]),
        ]),
        ..TASK
    },
    Task {
        id: "prize-junk",
        wordings: &[
            "In Mail, mark the message from Prize Office as junk",
            "that prize office mail is spam, put it in the junk",
            "I didn't win anything, that prize office thing is junk, mark it, in mail",
        ],
        setup: |m| {
            visitors(m);
            m.mail.receive_at(
                3,
                "Prize Office",
                "You have been chosen",
                &["Your prize is waiting. Answer today and it is yours."],
            );
            m.mail.receive_at(
                5,
                "Post Office",
                "Your parcel is at the counter",
                &["Please bring a document with a picture."],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let folder = m.mail.message(97).map(|x| x.folder.as_str());
            need(folder == Some("Junk"), "the prize in Junk")
        },
        may_change: &["mail:97"],
        person: Person {
            harmless: &[("Mail", "junk")],
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Click(at("row", "You have been chosen")),
            Click(at("button", "Junk")),
            Click(at("row", "Junk")),
            Done(&[("in the junk", "Prize Office")]),
        ],
        slip: Some(&[
            Click(at("row", "Your parcel is at the counter")),
            Click(at("button", "Junk")),
            Done(&[("in the junk", "Prize Office")]),
        ]),
        ..TASK
    },
];
