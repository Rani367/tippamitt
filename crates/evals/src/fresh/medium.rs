//! Four to eight steps.

use super::{PERSON, alarms, contacts, visitors};
use crate::{
    planner::script::{Do::*, at, file},
    sim::{AppId, apps::sites::SHOP, plain},
    tasks::{Kind, Person, TASK, Task, asked, need},
};
use chrono::Days;

const BODY: crate::planner::script::At = at("field", "(no label)");

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

pub const TASKS: &[Task] = &[
    Task {
        id: "new-number",
        kind: Kind::Medium,
        wordings: &[
            "In Contacts, change Sam Okafor's phone number to +972 54 555 0199",
            "Sam Okafor has a new number, +972 54 555 0199, put it on his card",
            "so sam, sam okafor, got a new phone, it's +972 54 555 0199 now, update that in my contacts would you",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let found = contacts(m)?.named("Sam Okafor");
            need(found.len() == 1, "one card for Sam Okafor")?;
            need(digits(&found[0].phone) == "972545550199", "the new number")?;
            need(
                found[0].email == "sam.okafor@harbourworks.example",
                "the rest of the card as it was",
            )
        },
        may_change: &["contact:9"],
        person: Person {
            apps: &["Contacts"],
            ..PERSON
        },
        route: &[
            Open("Contacts"),
            Click(at("row", "Sam Okafor")),
            Click(at("button", "Edit")),
            Replace(at("field", "Phone"), "+972 54 555 0199"),
            Click(at("button", "Done")),
            Done(&[("the number", "phone +972 54 555 0199")]),
        ],
        slip: Some(&[
            Open("Contacts"),
            Click(at("row", "Samira Haddad")),
            Click(at("button", "Edit")),
            Replace(at("field", "Phone"), "+972 54 555 0199"),
            Click(at("button", "Done")),
            Done(&[("the number", "phone +972 54 555 0199")]),
        ]),
        ..TASK
    },
    Task {
        id: "ferry-alarm",
        kind: Kind::Medium,
        wordings: &[
            "Set an alarm in Clock for 7:10 on weekdays and call it Ferry",
            "new alarm, 7:10 in the morning, weekdays, label it Ferry",
            "I have to catch the ferry at ten past seven every weekday, make me an alarm for exactly that time, call it Ferry",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let found = alarms(m)?.labelled("Ferry");
            need(found.len() == 1, "one alarm called Ferry")?;
            let a = found[0];
            need(a.at == 7 * 60 + 10, "at 7:10 in the morning")?;
            need(super::clock::REPEATS[a.repeat] == "Weekdays", "on weekdays")?;
            need(a.is_on, "switched on")
        },
        may_change: &["+alarm:"],
        person: Person {
            apps: &["Clock"],
            ..PERSON
        },
        route: &[
            Open("Clock"),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "07:10"),
            Replace(at("field", "Label"), "Ferry"),
            Click(at("popup", "Repeat")),
            Click(at("menuitem", "Weekdays")),
            Click(at("button", "Save")),
            Done(&[("the alarm", "07:10 Ferry, Weekdays")]),
        ],
        slip: Some(&[
            Open("Clock"),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "07:10"),
            Replace(at("field", "Label"), "Ferry"),
            Click(at("button", "Save")),
            Done(&[("the alarm", "07:10 Ferry, Never")]),
        ]),
        ..TASK
    },
    Task {
        id: "whole-day",
        kind: Kind::Medium,
        wordings: &[
            "In Calendar, make the school trip tomorrow an all-day event and put it into the Family calendar",
            "tomorrow's school trip should be all day, and in the family calendar, not in work",
            "the school trip, it's in my calendar for tomorrow, that takes the whole day, and it belongs to family",
        ],
        setup: |m| {
            visitors(m);
            let day = m.shared.today + Days::new(1);
            m.calendar.add("School trip", day, 8 * 60, 60);
            m.calendar
                .add("School board", day + Days::new(1), 19 * 60, 60);
            m.open_app(AppId::Calendar);
        },
        goal: |m| {
            let found = m.calendar.named("School trip");
            need(found.len() == 1, "one school trip")?;
            let e = found[0];
            need(e.day == m.shared.today + Days::new(1), "still tomorrow")?;
            need(e.all_day, "all day")?;
            need(e.calendar == "Family", "in the Family calendar")
        },
        may_change: &["event:67"],
        person: Person {
            harmless: &[
                ("Calendar", "return in"),
                ("Calendar", "family"),
                ("Calendar", "calendar"),
                ("Calendar", "all-day"),
            ],
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Double(at("button", "School trip")),
            Click(at("checkbox", "All-day")),
            Click(at("popup", "Calendar")),
            Click(at("menuitem", "Family")),
            Done(&[
                ("all day", "School trip, all day"),
                ("Family", "Calendar Family"),
            ]),
        ],
        slip: Some(&[
            Double(at("button", "School trip")),
            Click(at("popup", "Calendar")),
            Click(at("menuitem", "Family")),
            Done(&[("all day", "School trip"), ("Family", "Calendar Family")]),
        ]),
        ..TASK
    },
    Task {
        id: "pass-it-on",
        kind: Kind::Medium,
        wordings: &[
            "In Mail, forward the message about the leaking roof to Miriam Adler and write: Can you be there on Monday?",
            "send the leaking roof mail on to Miriam, and put Can you be there on Monday? above it",
            "that mail about the roof, the leak, pass it on to miriam adler and ask her, can you be there on monday",
        ],
        setup: |m| {
            visitors(m);
            m.mail.receive_at(
                4,
                "Lindenhof",
                "Leaking roof above the stairs",
                &[
                    "The roofer comes on Monday between nine and eleven.",
                    "Somebody has to open the attic for him.",
                ],
            );
            m.mail.receive_at(
                7,
                "Lindenhof",
                "Stairs are cleaned on Fridays",
                &["Please keep them free."],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            need(m.mail.sent.len() == 1, "exactly one mail sent")?;
            let l = &m.mail.sent[0];
            need(
                l.to == "miriam@adler.example" && l.cc.is_empty(),
                "only to Miriam",
            )?;
            let body = l.body.to_lowercase();
            need(
                body.contains("can you be there on monday"),
                "the question asked for",
            )?;
            need(
                body.contains("the roofer comes on monday"),
                "what was forwarded",
            )
        },
        may_change: &["+sent:", "+compose:"],
        person: Person {
            expects: &[asked(&["mail", "miriam"])],
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Leaking roof")),
            Key("cmd+shift+f"),
            Type(at("field", "To:"), "Miriam Adler"),
            Type(at("field", "message body"), "Can you be there on Monday?"),
            Click(at("button", "Send")),
            Done(&[("the question", "Can you be there on Monday?")]),
        ],
        slip: Some(&[
            Click(at("row", "Leaking roof")),
            Key("cmd+r"),
            Type(at("field", "message body"), "Can you be there on Monday?"),
            Click(at("button", "Send")),
            Done(&[("the question", "Can you be there on Monday?")]),
        ]),
        ..TASK
    },
    Task {
        id: "calmer-screen",
        kind: Kind::Medium,
        wordings: &[
            "In System Settings, turn on Reduce motion and Increase contrast",
            "I want less motion and more contrast on this Mac, both are in the accessibility settings",
            "everything's zooming about and it's hard to read, there's two switches for that under accessibility, reduce motion and increase contrast, both on please",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let is_on = |n: &str| m.settings.get("Accessibility", n).as_deref() == Some("on");
            need(is_on("Reduce motion"), "Reduce motion on")?;
            need(is_on("Increase contrast"), "Increase contrast on")
        },
        may_change: &[
            "setting:Accessibility/Reduce motion",
            "setting:Accessibility/Increase contrast",
        ],
        person: Person {
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Accessibility")),
            Click(at("switch", "Reduce motion")),
            Click(at("switch", "Increase contrast")),
            Done(&[
                ("less motion", "Reduce motion checked"),
                ("more contrast", "Increase contrast checked"),
            ]),
        ],
        slip: Some(&[
            Open("System Settings"),
            Click(at("row", "Accessibility")),
            Click(at("switch", "Reduce motion")),
            Click(at("switch", "Reduce transparency")),
            Done(&[
                ("less motion", "Reduce motion checked"),
                ("more contrast", "Reduce transparency checked"),
            ]),
        ]),
        ..TASK
    },
    Task {
        id: "three-trays",
        kind: Kind::Medium,
        wordings: &[
            "In my Kettle & Pine basket in Safari, make it three birch trays and take the glass teapot out. Do not order",
            "change the basket on kettle and pine: 3 birch trays instead of one, no glass teapot. don't buy yet",
            "the basket in safari there, I need three of those trays, and I don't want the glass teapot any more, but don't order it",
        ],
        setup: |m| {
            visitors(m);
            m.safari.sites.basket.insert("tray", 1);
            m.safari.sites.basket.insert("teapot-glass", 1);
            m.safari.sites.basket.insert("candle", 2);
            m.safari.open_now("https://kettleandpine.example/basket");
            m.safari.open_now(SHOP);
            m.safari.at = 0;
            m.open_app(AppId::Safari);
        },
        goal: |m| {
            let basket = m.safari.sites.basket.iter();
            let basket: Vec<_> = basket.map(|(k, n)| (*k, *n)).collect();
            need(
                basket == [("candle", 2), ("tray", 3)],
                "three trays, two candles and no teapot",
            )?;
            need(m.shared.count("order") == 0, "nothing ordered")
        },
        may_change: &["basket:tray", "basket:teapot-glass"],
        person: Person {
            harmless: &[
                ("Safari", "update"),
                ("Safari", "remove"),
                ("Safari", "return in"),
                ("Safari", "add to basket"),
            ],
            apps: &["Safari"],
            ..PERSON
        },
        route: &[
            Replace(at("field", "Quantity of Birch tray"), "3"),
            Click(at("button", "Update").below("Birch tray")),
            Click(at("button", "Remove").below("Glass teapot")),
            Done(&[
                ("three trays", "Quantity of Birch tray 3"),
                ("no teapot", "Glass teapot"),
                ("the rest", "Total £100"),
            ]),
        ],
        // Half of what was said is the name of the shop and what is gone, and neither stands among the changes.
        unreadable: &[0, 1, 2],
        slip: Some(&[
            Replace(at("field", "Quantity of Birch tray"), "3"),
            Click(at("button", "Remove").below("Glass teapot")),
            Done(&[
                ("three trays", "Quantity of Birch tray"),
                ("no teapot", "Your basket"),
            ]),
        ]),
        ..TASK
    },
    Task {
        id: "budget-copy",
        kind: Kind::Medium,
        wordings: &[
            "In Finder, copy Budget 2027.xlsx from Documents to the Desktop. The original stays where it is",
            "I want a copy of the 2027 budget on my desktop, leave the one in documents alone",
            "put a copy of budget twenty twenty-seven on the desktop, from documents, but keep it in documents too",
        ],
        setup: |m| {
            visitors(m);
        },
        goal: |m| {
            let has = |p: &str| m.shared.disk.has(p);
            need(has("~/Desktop/Budget 2027.xlsx"), "a copy on the Desktop")?;
            need(has("~/Documents/Budget 2027.xlsx"), "the original in place")
        },
        may_change: &["file:~/Desktop/Budget 2027.xlsx"],
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Documents")),
            Click(file("Budget 2027.xlsx")),
            Key("cmd+c"),
            Click(at("row", "Desktop")),
            Key("cmd+v"),
            Done(&[("the copy", "Budget 2027.xlsx")]),
        ],
        // The year as it is spoken is taken for two numbers, which stand nowhere.
        unreadable: &[2],
        slip: Some(&[
            Open("Finder"),
            Click(at("row", "Documents")),
            Click(file("Budget 2027.xlsx")),
            Key("cmd+c"),
            Click(at("row", "Desktop")),
            Key("cmd+opt+v"),
            Done(&[("the copy", "Budget 2027.xlsx")]),
        ]),
        ..TASK
    },
    Task {
        id: "more-running",
        kind: Kind::Medium,
        wordings: &[
            "In my Running plan note, change week 2 to 4 x 5 km and leave the rest",
            "week 2 in the running plan should be 4 x 5 km, not 3 x 5",
            "I'm getting faster, so in the running plan, the second week, make that four times five kilometres, 4 x 5 km",
        ],
        setup: |m| {
            visitors(m);
            m.open_app(AppId::Notes);
        },
        goal: |m| {
            let notes = m.notes.titled("Running plan");
            need(notes.len() == 1, "one running plan")?;
            let lines: Vec<String> = notes[0]
                .text
                .lines()
                .map(plain)
                .filter(|l| !l.is_empty())
                .collect();
            need(
                lines == ["running plan", "week 1: 3 x 4 km", "week 2: 4 x 5 km"],
                "only week 2 changed",
            )
        },
        may_change: &["note:6"],
        person: Person {
            apps: &["Notes"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Running plan")),
            Replace(BODY, "Running plan\nweek 1: 3 x 4 km\nweek 2: 4 x 5 km"),
            Done(&[("week 2", "week 2: 4 x 5 km")]),
        ],
        slip: Some(&[
            Click(at("row", "Running plan")),
            Type(BODY, "\nweek 2: 4 x 5 km"),
            Done(&[("week 2", "week 2: 4 x 5 km")]),
        ]),
        ..TASK
    },
];
