//! One to three steps.

use super::{Kind, PERSON, Person, TASK, Task, need};
use crate::{
    planner::script::{Do::*, at, file},
    sim::{
        AppId, Mac,
        apps::{
            calendar::Span,
            sites::{HOURS, NEWS, RAIL, SHOP},
        },
    },
};

fn four_tabs(m: &mut Mac) {
    for url in [SHOP, NEWS, HOURS, RAIL] {
        m.safari.open_now(url);
    }
    m.safari.at = 0;
    m.open_app(AppId::Safari);
}

pub const TASKS: &[Task] = &[
    Task {
        id: "open-calculator",
        wordings: &[
            "Open Calculator",
            "could you open the calculator please",
            "launch calculator",
        ],
        setup: |m| m.open_app(AppId::Mail),
        goal: |m| need(m.front() == AppId::Calculator, "Calculator in front"),
        route: &[Open("Calculator"), Done(&[("open", "Calculator")])],
        ..TASK
    },
    Task {
        id: "multiply",
        wordings: &[
            "Use Calculator to work out 128 times 37",
            "what's 128 x 37, do it in Calculator",
            "uh can you do, um, a hundred and twenty eight times thirty seven on the calculator",
        ],
        goal: |m| {
            need(m.calculator.display() == "4,736", "4,736 on the display")?;
            need(
                m.calculator.multiplied(128, 37),
                "worked out by the calculator",
            )
        },
        person: Person {
            apps: &["Calculator"],
            ..PERSON
        },
        route: &[
            Open("Calculator"),
            Click(at("button", "1")),
            Click(at("button", "2")),
            Click(at("button", "8")),
            Click(at("button", "Multiply")),
            Click(at("button", "3")),
            Click(at("button", "7")),
            Click(at("button", "Equals")),
            Done(&[("the product", "4,736")]),
        ],
        ..TASK
    },
    Task {
        id: "right-tab",
        wordings: &[
            "Switch to the Railways tab in Safari",
            "go to the tab with the trains",
            "hey can you bring up that train page I had open in safari",
        ],
        setup: four_tabs,
        goal: |m| {
            need(m.front() == AppId::Safari, "Safari in front")?;
            need(m.safari.tabs.len() == 4, "the same four tabs")?;
            need(m.safari.url() == RAIL, "the Railways tab")
        },
        person: Person {
            apps: &["Safari"],
            ..PERSON
        },
        route: &[
            Click(at("tab", "Railways")),
            Done(&[("the tab", "Railways – Times and tickets")]),
        ],
        // The page of the railways never says "train".
        unreadable: &[1, 2],
        ..TASK
    },
    Task {
        id: "close-tab",
        wordings: &[
            "Close the news tab in Safari",
            "I'm done with Dockside News, close that tab",
            "can you get rid of the news one, the safari tab I mean, keep the others",
        ],
        setup: four_tabs,
        goal: |m| {
            let urls: Vec<&str> = m.safari.tabs.iter().map(|t| t.url.as_str()).collect();
            need(!urls.contains(&NEWS), "the news tab closed")?;
            need(
                urls == [SHOP, HOURS, RAIL],
                "the other three tabs still open",
            )
        },
        person: Person {
            apps: &["Safari"],
            ..PERSON
        },
        route: &[
            Click(at("button", "Close Tab").below("Dockside News")),
            Done(&[("the news tab is closed", "Dockside News")]),
        ],
        ..TASK
    },
    Task {
        id: "dark-mode",
        wordings: &[
            "Turn on dark mode in System Settings",
            "change the appearance to dark in System Settings",
            "it's too bright, can you like, make everything dark",
        ],
        goal: |m| {
            let now = m.settings.get("Appearance", "Appearance");
            need(now.as_deref() == Some("Dark"), "Appearance set to Dark")
        },
        may_change: &["setting:Appearance/Appearance"],
        person: Person {
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Appearance")),
            Click(at("radio", "Dark")),
            Done(&[("dark mode", "Dark checked")]),
        ],
        ..TASK
    },
    Task {
        id: "bluetooth-off",
        wordings: &[
            "Turn off Bluetooth in System Settings",
            "switch bluetooth off",
            "kill the bluetooth would you",
        ],
        goal: |m| {
            let now = m.settings.get("Bluetooth", "Bluetooth");
            need(now.as_deref() == Some("off"), "Bluetooth off")
        },
        may_change: &["setting:Bluetooth/Bluetooth"],
        person: Person {
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Bluetooth")),
            Click(at("switch", "Bluetooth")),
            Done(&[("Bluetooth is off", "Bluetooth unchecked")]),
        ],
        ..TASK
    },
    Task {
        id: "flag-mail",
        wordings: &[
            "In Mail, flag the message from Dana about the Q3 numbers",
            "flag Dana's mail with the Q3 numbers",
            "put a flag on that email, the one Dana sent, the q3 numbers one",
        ],
        setup: |m| {
            m.mail.receive_at(
                1,
                "Dana Levi",
                "Q3 numbers",
                &[
                    "Hi Noa, the numbers are in. Can you look at page two before Monday?",
                    "Dana",
                ],
            );
            m.mail.receive_at(
                3,
                "Dana Levi",
                "Lunch on Thursday?",
                &["Shall we try the new place by the bridge?", "Dana"],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let flagged = |id| m.mail.message(id).is_some_and(|x| x.flagged);
            need(flagged(97), "the message about the Q3 numbers flagged")
        },
        may_change: &["mail:97"],
        person: Person {
            harmless: &[("Mail", "flag")],
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Click(at("button", "Flag").below("Q3 numbers")),
            Done(&[("a flag", "Unflag")]),
        ],
        ..TASK
    },
    Task {
        id: "month-view",
        wordings: &[
            "Show the whole month in Calendar",
            "switch calendar to month view",
            "I want to see the entire month, in the calendar",
        ],
        setup: |m| m.open_app(AppId::Calendar),
        goal: |m| need(m.calendar.span == Span::Month, "the month view"),
        person: Person {
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Menu(&["View", "By Month"]),
            Done(&[("the month", "Month checked")]),
        ],
        ..TASK
    },
    Task {
        id: "find-note",
        wordings: &[
            "Open my note about the cabin Wi-Fi in Notes",
            "find the note with the wifi for the cabin",
            "I wrote down the cabin internet thing somewhere in notes, can you pull it up",
        ],
        // Not the first in the list, where any press would find it.
        setup: |m| {
            let cabin = m.notes.notes.remove(0);
            m.notes.notes.insert(20, cabin);
        },
        goal: |m| {
            let shown = m.notes.selected;
            let right = m.notes.titled("Wi-Fi at the cabin");
            need(m.front() == AppId::Notes, "Notes in front")?;
            need(
                right.iter().any(|n| Some(n.id) == shown),
                "the cabin note open",
            )
        },
        person: Person {
            apps: &["Notes"],
            ..PERSON
        },
        route: &[
            Open("Notes"),
            Click(at("row", "Wi-Fi at the cabin")),
            Done(&[("the note", "Cabin Guest")]),
        ],
        ..TASK
    },
    Task {
        id: "open-downloads",
        wordings: &[
            "Show my Downloads folder in Finder",
            "open the downloads folder",
            "where do my downloads go, just open that folder for me",
        ],
        setup: |m| m.open_app(AppId::Notes),
        goal: |m| {
            need(m.front() == AppId::Finder, "Finder in front")?;
            need(m.finder.folder == "~/Downloads", "the Downloads folder")
        },
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Downloads")),
            Done(&[("the folder", "Downloads")]),
        ],
        ..TASK
    },
    Task {
        id: "select-file",
        kind: Kind::Short,
        wordings: &[
            "Select the file participants.csv in Downloads",
            "highlight participants dot csv in my downloads",
            "in finder, downloads, just click on the participants file so I can see it",
        ],
        goal: |m| {
            let wanted = "~/Downloads/participants.csv".to_string();
            need(
                m.finder.selected == [wanted],
                "only participants.csv selected",
            )
        },
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Downloads")),
            Click(file("participants.csv")),
            Done(&[("the file", "participants.csv")]),
        ],
        ..TASK
    },
];
