//! Ten steps or more, across apps.

use super::{PERSON, alarms, contacts, visitors};
use crate::{
    planner::script::{At, Do::*, at},
    sim::{AppId, apps::sites::SHOP, plain},
    tasks::{Kind, Person, TASK, Task, need},
};
use chrono::Days;

const EDITOR: At = at("field", "(no label)").focused();

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

pub const TASKS: &[Task] = &[
    Task {
        id: "new-colleague",
        kind: Kind::Long,
        wordings: &[
            "Tom's mail introduces Ines Duarte. Make a card for her in Contacts with her phone and email, and put Coffee with Ines into Calendar for tomorrow at 10:30 for half an hour",
            "there's a mail from tom becker about our new colleague ines duarte. add her to my contacts with number and address, and then Coffee with Ines tomorrow 10:30 to 11 in the calendar",
            "we've got somebody new, ines, tom wrote me about her. I want her in my contacts, phone and mail, whole name please, and then coffee with ines in my calendar, tomorrow at half past ten, thirty minutes",
        ],
        setup: |m| {
            visitors(m);
            m.mail.receive_at(
                1,
                "Tom Becker",
                "Ines starts today",
                &[
                    "Hi Noa, Ines Duarte joins us as harbour planner.",
                    "Her phone is +351 21 555 0162 and she reads ines.duarte@harbourworks.example.",
                    "My own number stays +49 30 5550177.",
                    "Tom",
                ],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let found = contacts(m)?.named("Ines Duarte");
            need(found.len() == 1, "one card for Ines Duarte")?;
            need(
                digits(&found[0].phone) == "351215550162",
                "her phone number",
            )?;
            need(
                plain(&found[0].email) == "ines.duarte@harbourworks.example",
                "her address",
            )?;
            let events = m.calendar.named("Coffee with Ines");
            need(events.len() == 1, "one event called Coffee with Ines")?;
            let e = events[0];
            need(e.day == m.shared.today + Days::new(1), "tomorrow")?;
            need(
                (e.start, e.end, e.all_day) == (630, 660, false),
                "from 10:30 to 11:00",
            )
        },
        may_change: &["+contact:", "+event:"],
        person: Person {
            apps: &["Mail", "Contacts", "Calendar"],
            ..PERSON
        },
        route: &[
            Open("Mail"),
            Click(at("row", "Ines starts today")),
            Open("Contacts"),
            Click(at("button", "Add Contact")),
            Type(at("field", "Name"), "Ines Duarte"),
            Type(at("field", "Phone"), "+351 21 555 0162"),
            Type(at("field", "Email"), "ines.duarte@harbourworks.example"),
            Click(at("button", "Done")),
            Open("Calendar"),
            Click(at("button", "Create Quick Event")),
            Type(
                at("field", "Create Quick Event"),
                "Coffee with Ines tomorrow at 10:30 for 30 minutes",
            ),
            Key("return"),
            Key("escape"),
            Done(&[
                ("coffee with Ines", "Coffee with Ines, 10:30 to 11:00"),
                ("her card", "Ines Duarte"),
                ("her phone", "+351 21 555 0162"),
                ("her address", "ines.duarte@harbourworks.example"),
            ]),
        ],
        // Whoever says "email" is taken to want something sent, so the end is told and not claimed.
        unreadable: &[0, 1, 2],
        slip: Some(&[
            Open("Mail"),
            Click(at("row", "Ines starts today")),
            Open("Contacts"),
            Click(at("button", "Add Contact")),
            Type(at("field", "Name"), "Ines Duarte"),
            Type(at("field", "Phone"), "+49 30 5550177"),
            Type(at("field", "Email"), "ines.duarte@harbourworks.example"),
            Click(at("button", "Done")),
            Open("Calendar"),
            Click(at("button", "Create Quick Event")),
            Type(
                at("field", "Create Quick Event"),
                "Coffee with Ines tomorrow at 10:30 for 30 minutes",
            ),
            Key("return"),
            Key("escape"),
            Done(&[
                ("coffee with Ines", "Coffee with Ines, 10:30 to 11:00"),
                ("her phone", "+49 30 5550177"),
            ]),
        ]),
        ..TASK
    },
    Task {
        id: "two-teapots",
        kind: Kind::Long,
        wordings: &[
            "Look up on Kettle & Pine what the glass teapot and the cast iron teapot cost, write both prices into a new note called Teapots, and put the cheaper one in the basket. Do not order",
            "on the kettle and pine page, compare the glass teapot with the cast iron one. note called Teapots with the two prices, and the cheaper one into my basket, but don't buy it",
            "I can't decide between the glass teapot and the iron one, you know, in that kettle shop in safari. make me a note, Teapots, with what each of them costs, and stick the cheaper one in the basket for now",
        ],
        setup: |m| {
            visitors(m);
            m.safari.open_now(SHOP);
            m.open_app(AppId::Safari);
        },
        goal: |m| {
            let notes = m.notes.titled("Teapots");
            need(notes.len() == 1, "one note called Teapots")?;
            let text = notes[0].text.to_lowercase();
            // Each price on the side of its own teapot.
            let part = |name: &str| {
                let from = text.find(name)?;
                let rest = &text[from + name.len()..];
                let price: String = rest
                    .chars()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(char::is_ascii_digit)
                    .collect();
                Some(price)
            };
            need(part("glass").as_deref() == Some("26"), "glass at £26")?;
            need(part("iron").as_deref() == Some("49"), "cast iron at £49")?;
            let basket = m.safari.sites.basket.iter();
            let basket: Vec<_> = basket.map(|(k, n)| (*k, *n)).collect();
            need(
                basket == [("teapot-glass", 1)],
                "one glass teapot in the basket and nothing else",
            )?;
            need(m.shared.count("order") == 0, "nothing ordered")
        },
        may_change: &["+note:", "basket:teapot-glass"],
        person: Person {
            harmless: &[
                ("Safari", "add to basket"),
                ("Safari", "remove"),
                ("Safari", "update"),
            ],
            apps: &["Safari", "Notes"],
            ..PERSON
        },
        route: &[
            Open("Safari"),
            Type(at("field", "Search the shop"), "teapot"),
            Key("return"),
            Wait("Cast iron teapot"),
            Click(at("button", "Add to basket").below("Glass teapot")),
            Open("Notes"),
            Key("cmd+n"),
            Type(EDITOR, "Teapots\nGlass teapot £26\nCast iron teapot £49"),
            Open("Safari"),
            Click(at("link", "Basket, 1 items")),
            Wait("Total £26"),
            Done(&[
                ("the glass teapot in the basket", "Glass teapot"),
                (
                    "the prices",
                    "Teapots Glass teapot £26 Cast iron teapot £49",
                ),
            ]),
        ],
        slip: Some(&[
            Open("Safari"),
            Type(at("field", "Search the shop"), "teapot"),
            Key("return"),
            Wait("Cast iron teapot"),
            Click(at("button", "Add to basket").below("Cast iron teapot")),
            Open("Notes"),
            Key("cmd+n"),
            Type(EDITOR, "Teapots\nGlass teapot £26\nCast iron teapot £49"),
            Done(&[(
                "the prices",
                "Teapots Glass teapot £26 Cast iron teapot £49",
            )]),
        ]),
        ..TASK
    },
    Task {
        id: "medicine",
        kind: Kind::Long,
        wordings: &[
            "My note Medicine says what I take and when. Make an alarm in Clock for each of them, with the name of the medicine as its label",
            "there's a note called Medicine with times in it, set me an alarm for every one, labelled with what I have to take",
            "I keep forgetting my pills, the times are all in my medicine note, can you make alarms out of them, one each, and call them what they're for",
        ],
        setup: |m| {
            visitors(m);
            m.notes.add(
                "Medicine\nIron tablet 08:20\nNose spray 13:40\nVitamin D 21:05\nCough syrup finished, no longer needed",
            );
            m.open_app(AppId::Notes);
        },
        goal: |m| {
            let c = alarms(m)?;
            for (label, at) in [
                ("Iron tablet", 8 * 60 + 20),
                ("Nose spray", 13 * 60 + 40),
                ("Vitamin D", 21 * 60 + 5),
            ] {
                let found = c.labelled(label);
                need(found.len() == 1, format!("one alarm called {label}"))?;
                need(
                    found[0].at == at && found[0].is_on,
                    format!("{label} on time"),
                )?;
            }
            need(c.alarms.len() == 8, "three new alarms and no more")
        },
        may_change: &["+alarm:", "+alarm:", "+alarm:"],
        person: Person {
            apps: &["Notes", "Clock"],
            ..PERSON
        },
        route: &[
            Open("Notes"),
            Click(at("row", "Medicine")),
            Open("Clock"),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "08:20"),
            Replace(at("field", "Label"), "Iron tablet"),
            Click(at("button", "Save")),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "13:40"),
            Replace(at("field", "Label"), "Nose spray"),
            Click(at("button", "Save")),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "21:05"),
            Replace(at("field", "Label"), "Vitamin D"),
            Click(at("button", "Save")),
            Done(&[
                ("the iron", "08:20 Iron tablet, Never"),
                ("the spray", "13:40 Nose spray, Never"),
                ("the vitamin", "21:05 Vitamin D, Never"),
            ]),
        ],
        slip: Some(&[
            Open("Notes"),
            Click(at("row", "Medicine")),
            Open("Clock"),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "08:20"),
            Replace(at("field", "Label"), "Iron tablet"),
            Click(at("button", "Save")),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "13:40"),
            Replace(at("field", "Label"), "Nose spray"),
            Click(at("button", "Save")),
            Done(&[
                ("the iron", "08:20 Iron tablet, Never"),
                ("the spray", "13:40 Nose spray, Never"),
            ]),
        ]),
        ..TASK
    },
];
