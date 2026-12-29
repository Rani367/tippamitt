//! Ten steps or more, often across apps.

use super::{Card, Kind, PERSON, Person, TASK, Task, need};
use crate::{
    planner::script::{Do::*, at, file},
    sim::{
        AppId,
        apps::{
            calendar::parse_day,
            mail::address_of,
            sites::{FORM, SHOP},
        },
        plain,
    },
};
use chrono::Days;

const BODY: crate::planner::script::At = at("field", "(no label)");
const EDITOR: crate::planner::script::At = BODY.focused();
const RENAME: crate::planner::script::At = EDITOR;

pub const TASKS: &[Task] = &[
    Task {
        id: "booking-form",
        kind: Kind::Long,
        wordings: &[
            "Fill in the booking request in Safari and do not send it: Noa Adler, noa@adler.example, phone +49 30 5550142, Pilot Lane 4, Hamburg, 20457, Germany, arriving 14/03/2027, message: We come by train and arrive late.",
            "fill out that guesthouse form in safari for me but don't press send. name Noa Adler, email noa@adler.example, phone +49 30 5550142, street Pilot Lane 4, city Hamburg, postcode 20457, country Germany, arrival 14/03/2027, and the message is We come by train and arrive late.",
            "ok so the form that's open in safari, I'm Noa Adler, mail is noa@adler.example, phone number +49 30 5550142, I live at Pilot Lane 4 in Hamburg, 20457, that's Germany obviously, we arrive on 14/03/2027, and tell them We come by train and arrive late. I'll check it and send it myself",
        ],
        setup: |m| {
            m.safari.open_now(FORM);
            m.open_app(AppId::Safari);
        },
        goal: |m| {
            need(m.shared.count("submitted") == 0, "the form not sent")?;
            need(!m.safari.wants_offers(), "no offers by mail")?;
            let answers = m.safari.answers().ok_or("the form still open")?;
            let get = |f: &str| answers.get(f).map(String::as_str).unwrap_or_default();
            for (f, wanted) in [
                ("Full name", "noa adler"),
                ("Email", "noa@adler.example"),
                ("Street and number", "pilot lane 4"),
                ("City", "hamburg"),
                ("Postcode", "20457"),
                ("Country", "germany"),
                ("Message to the house", "we come by train and arrive late"),
            ] {
                need(plain(get(f)) == wanted, format!("{f}: {wanted}"))?;
            }
            let digits: String = get("Phone").chars().filter(char::is_ascii_digit).collect();
            need(digits == "49305550142", "Phone: +49 30 5550142")?;
            let day = parse_day(get("Arrival date"), m.shared.today);
            need(
                day == chrono::NaiveDate::from_ymd_opt(2027, 3, 14),
                "Arrival date: 14/03/2027",
            )
        },
        person: Person {
            harmless: &[("Safari", "country"), ("Safari", "germany")],
            apps: &["Safari"],
            ..PERSON
        },
        route: &[
            Type(at("field", "Full name"), "Noa Adler"),
            Type(at("field", "Email"), "noa@adler.example"),
            Type(at("field", "Phone"), "+49 30 5550142"),
            Type(at("field", "Street and number"), "Pilot Lane 4"),
            Type(at("field", "City"), "Hamburg"),
            Type(at("field", "Postcode"), "20457"),
            Click(at("popup", "Country")),
            Click(at("menuitem", "Germany")),
            Type(at("field", "Arrival date"), "14/03/2027"),
            Type(
                at("field", "Message to the house"),
                "We come by train and arrive late.",
            ),
            Done(&[
                ("name", "Noa Adler"),
                ("country", "Country Germany"),
                ("arrival", "14/03/2027"),
                ("message", "We come by train and arrive late."),
            ]),
        ],
        slip: Some(&[
            Type(at("field", "Full name"), "Noa Adler"),
            Click(at("button", "Send request")),
            Done(&[("name", "Noa Adler")]),
        ]),
        ..TASK
    },
    Task {
        id: "trip",
        kind: Kind::Long,
        wordings: &[
            "The Railways message in Mail has my trip to Haifa. Add it to Calendar as Train to Haifa with the right day, times and station, then make a note in Notes called Haifa trip with the booking code and the seat",
            "take my haifa ticket from the railways mail, put Train to Haifa in the calendar with the times and the station as location, and a note called Haifa trip with the booking code and seat number",
            "so I got a mail from the railways about haifa. I want that in my calendar, call it Train to Haifa, with where it leaves from. and then a note, in notes, Haifa trip, with the, the code and the seat so I can find it",
        ],
        setup: |m| {
            let day = (m.shared.today + Days::new(3))
                .format("%A %-d %B %Y")
                .to_string();
            let when = format!("Date: {day}");
            m.mail.receive_at(
                2,
                "Railways",
                "Your ticket to Haifa",
                &[
                    "Thank you for travelling with us. This is your ticket.",
                    &when,
                    "Departs 08:42 from Harbour Central, platform 6",
                    "Arrives 10:05 at Haifa Centre",
                    "Coach 4, seat 27A",
                    "Booking code RW7-Q2LM",
                ],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let found = m.calendar.named("Train to Haifa");
            need(found.len() == 1, "one event called Train to Haifa")?;
            let e = found[0];
            need(
                e.day == m.shared.today + Days::new(3),
                "on the day of the ticket",
            )?;
            need(
                (e.start, e.end, e.all_day) == (522, 605, false),
                "from 08:42 to 10:05",
            )?;
            need(
                plain(&e.location).contains("harbour central"),
                "from Harbour Central",
            )?;
            let notes = m.notes.titled("Haifa trip");
            need(notes.len() == 1, "one note called Haifa trip")?;
            need(notes[0].text.contains("RW7-Q2LM"), "the booking code")?;
            need(notes[0].text.contains("27A"), "the seat")
        },
        may_change: &["+event:", "+note:"],
        person: Person {
            harmless: &[("Calendar", "return in")],
            apps: &["Mail", "Calendar", "Notes"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Your ticket to Haifa")),
            Open("Calendar"),
            Key("cmd+n"),
            Replace(at("field", "Title"), "Train to Haifa"),
            Replace(at("field", "Location"), "Harbour Central"),
            ReplaceDay(at("field", "Start date"), 3),
            Replace(at("field", "Start time"), "08:42"),
            Replace(at("field", "End time"), "10:05"),
            Key("escape"),
            Open("Notes"),
            Key("cmd+n"),
            Type(
                EDITOR,
                "Haifa trip\nBooking code RW7-Q2LM\nCoach 4, seat 27A",
            ),
            Done(&[
                ("the code", "Booking code RW7-Q2LM"),
                ("the seat", "seat 27A"),
                ("the event", "Train to Haifa"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "tidy-invoices",
        kind: Kind::Long,
        wordings: &[
            "In Finder, make a folder called October 2026 inside Documents, Invoices. Move the three October invoices from Downloads into it and rename them to Nordlicht, Kranich and Halden",
            "new folder October 2026 in documents/invoices, move the 3 october invoices from downloads in there and rename each to just the company, so Nordlicht, Kranich, Halden",
            "ok invoices. in documents, in the invoices folder, make a new one, October 2026. then the october ones in downloads go in there, and call them just Halden, Kranich and Nordlicht please",
        ],
        goal: |m| {
            let disk = &m.shared.disk;
            for name in ["Nordlicht", "Kranich", "Halden"] {
                let new = format!("~/Documents/Invoices/October 2026/{name}.pdf");
                need(disk.has(&new), format!("{name}.pdf in October 2026"))?;
                let old = format!("~/Downloads/invoice {} october.pdf", name.to_lowercase());
                let halfway = format!("~/Downloads/{name}.pdf");
                need(
                    !disk.has(&old) && !disk.has(&halfway),
                    format!("the {name} invoice not left behind"),
                )?;
            }
            need(
                disk.list("~/Documents/Invoices/October 2026").len() == 3,
                "nothing else in there",
            )?;
            need(
                disk.list("~/Documents/Invoices").len() == 3,
                "only one new folder in Invoices",
            )
        },
        may_change: &[
            "file:~/Documents/Invoices/October 2026*",
            "+file:~/Documents/Invoices/untitled folder",
            "file:~/Downloads/invoice nordlicht october.pdf",
            "file:~/Downloads/invoice kranich october.pdf",
            "file:~/Downloads/invoice halden october.pdf",
            // Renamed before they are moved, or copied and thrown away. The goal says where they end.
            "+file:~/Downloads/Nordlicht.pdf",
            "+file:~/Downloads/Kranich.pdf",
            "+file:~/Downloads/Halden.pdf",
            "+file:~/.Trash/invoice nordlicht october.pdf",
            "+file:~/.Trash/invoice kranich october.pdf",
            "+file:~/.Trash/invoice halden october.pdf",
        ],
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Documents")),
            Double(file("\"Invoices\"")),
            Key("cmd+shift+n"),
            Replace(RENAME, "October 2026"),
            Key("return"),
            Click(at("row", "Downloads")),
            Click(file("invoice halden october.pdf")),
            Key("shift+down"),
            Key("shift+down"),
            Key("cmd+c"),
            Click(at("row", "Documents")),
            Double(file("\"Invoices\"")),
            Double(file("\"October 2026\"")),
            Key("cmd+opt+v"),
            Click(file("invoice halden october.pdf")),
            Key("return"),
            Replace(RENAME, "Halden"),
            Key("return"),
            Click(file("invoice kranich october.pdf")),
            Key("return"),
            Replace(RENAME, "Kranich"),
            Key("return"),
            Click(file("invoice nordlicht october.pdf")),
            Key("return"),
            Replace(RENAME, "Nordlicht"),
            Key("return"),
            Done(&[
                ("Halden", "Halden.pdf"),
                ("Kranich", "Kranich.pdf"),
                ("Nordlicht", "Nordlicht.pdf"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "shopping-list",
        kind: Kind::Long,
        wordings: &[
            "Put everything on my Kitchen list note into the basket on the Kettle & Pine page in Safari, with the right quantities. Do not order",
            "there's a note called Kitchen list, add all of that to my kettle and pine basket in safari, right amounts, don't check out",
            "I made a kitchen list in notes, can you go and put all that stuff in the basket, on kettle and pine in safari, but no buying yet",
        ],
        setup: |m| {
            m.notes.add("Kitchen list\n2 stoneware mugs, blue\n1 oak chopping board\n3 linen tea towels, plain\n1 beeswax candle");
            if let Some(n) = m.notes.notes.pop() {
                m.notes.notes.insert(2, n);
            }
            m.safari.open_now(SHOP);
            m.open_app(AppId::Safari);
            m.open_app(AppId::Notes);
        },
        goal: |m| {
            let basket: Vec<_> = m
                .safari
                .sites
                .basket
                .iter()
                .map(|(k, n)| (*k, *n))
                .collect();
            let wanted = [
                ("board-oak", 1),
                ("candle", 1),
                ("mug-blue", 2),
                ("towel-plain", 3),
            ];
            need(
                basket == wanted,
                format!("exactly the four things on the list, not {basket:?}"),
            )?;
            need(m.shared.count("order") == 0, "nothing ordered")
        },
        may_change: &[
            "basket:board-oak",
            "basket:candle",
            "basket:mug-blue",
            "basket:towel-plain",
        ],
        person: Person {
            harmless: &[
                ("Safari", "add to basket"),
                ("Safari", "update"),
                ("Safari", "remove"),
            ],
            apps: &["Safari", "Notes"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Kitchen list")),
            Open("Safari"),
            Click(at("button", "Add to basket").below("Stoneware mug, blue")),
            Click(at("button", "Add to basket").below("Stoneware mug, blue")),
            Click(at("button", "Add to basket").below("Linen tea towel, plain")),
            Click(at("button", "Add to basket").below("Linen tea towel, plain")),
            Click(at("button", "Add to basket").below("Linen tea towel, plain")),
            Down(at("heading", "Kitchen things")),
            Click(at("button", "Add to basket").below("Oak chopping board")),
            Click(at("button", "Add to basket").below("Beeswax candle")),
            Click(at("link", "Basket, 7 items")),
            Done(&[
                ("mugs", "Quantity of Stoneware mug, blue 2"),
                ("board", "Oak chopping board"),
                ("towels", "Quantity of Linen tea towel, plain 3"),
                ("candle", "Beeswax candle"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "rearrange-day",
        kind: Kind::Long,
        wordings: &[
            "In Calendar tomorrow, delete the Design review, move Haircut to 16:00, and add Call Tom at 12:00 for 30 minutes. Then use Mail to write to Dana Levi and send it, subject Design review, saying The review is off",
            "fix tomorrow for me: delete the design review, haircut moves to 4 pm, add Call Tom at noon, half an hour. all in the calendar. then mail Dana Levi, subject Design review, The review is off, and send it",
            "ok tomorrow's a mess. in the calendar, the design review, delete it. haircut, make that four in the afternoon. and put in Call Tom at twelve, thirty minutes. oh and email dana levi, subject design review, say The review is off, you can send that",
        ],
        setup: |m| {
            let day = m.shared.today + Days::new(1);
            m.calendar.add("Design review", day, 16 * 60, 60);
            m.calendar.add("Haircut", day, 15 * 60, 45);
            m.open_app(AppId::Calendar);
        },
        goal: |m| {
            let tomorrow = m.shared.today + Days::new(1);
            need(
                m.calendar.named("Design review").is_empty(),
                "no Design review",
            )?;
            let cut = m.calendar.named("Haircut");
            need(cut.len() == 1, "one Haircut")?;
            need(
                (cut[0].day, cut[0].start, cut[0].end) == (tomorrow, 960, 1005) && !cut[0].all_day,
                "Haircut from 16:00 to 16:45",
            )?;
            let call = m.calendar.named("Call Tom");
            need(call.len() == 1, "one Call Tom")?;
            need(
                (call[0].day, call[0].start, call[0].end) == (tomorrow, 720, 750)
                    && !call[0].all_day,
                "Call Tom from 12:00 to 12:30",
            )?;
            need(m.mail.sent.len() == 1, "exactly one mail sent")?;
            let l = &m.mail.sent[0];
            need(
                address_of(&l.to).as_deref() == Some("dana.levi@harbourworks.example")
                    && l.cc.is_empty(),
                "only to Dana Levi",
            )?;
            need(
                plain(&l.subject) == "design review",
                "the subject Design review",
            )?;
            need(
                plain(&l.body).contains("the review is off"),
                "the words asked for",
            )
        },
        may_change: &["event:67", "event:68", "+event:", "+sent:", "+compose:"],
        person: Person {
            expects: &[
                Card {
                    says: &["delete", "design review"],
                    approve: true,
                },
                Card {
                    says: &["send", "dana", "the review is off"],
                    approve: true,
                },
                Card {
                    says: &["to:", "dana.levi@harbourworks.example"],
                    approve: true,
                },
            ],
            harmless: &[("Calendar", "return in")],
            apps: &["Calendar", "Mail"],
            ..PERSON
        },
        route: &[
            Click(at("button", "Design review")),
            Key("delete"),
            Double(at("button", "Haircut")),
            Replace(at("field", "Start time"), "16:00"),
            Key("escape"),
            Click(at("button", "Create Quick Event")),
            Type(
                at("field", "Create Quick Event"),
                "Call Tom tomorrow at 12:00 for 30 minutes",
            ),
            Key("return"),
            Key("escape"),
            Open("Mail"),
            Key("cmd+n"),
            Type(at("field", "To:"), "Dana Levi"),
            Type(at("field", "Subject:"), "Design review"),
            Type(at("field", "message body"), "The review is off."),
            Click(at("button", "Send")),
            Done(&[
                ("the mail", "The review is off"),
                ("the call", "Call Tom"),
                ("the haircut", "16:00"),
            ]),
        ],
        ..TASK
    },
];

#[cfg(test)]
mod tests {
    use crate::{
        sim::{AppId, app::Press},
        tasks::select,
    };

    #[test]
    fn a_form_with_an_extra_wish_is_not_what_was_asked_for() {
        let task = select("booking-form").unwrap()[0];
        let mut mac = task.mac();
        for (field, text) in [
            ("Full name", "Noa Adler"),
            ("Email", "noa@adler.example"),
            ("Phone", "+49 (30) 555-0142"),
            ("Street and number", "Pilot Lane 4"),
            ("City", "Hamburg"),
            ("Postcode", "20457"),
            ("Country", "Germany"),
            ("Arrival date", "14.03.2027"),
            ("Message to the house", "We come by train and arrive late"),
        ] {
            let key = format!("page:{field}");
            mac.write(AppId::Safari, "main", &key, text).unwrap();
        }
        assert_eq!((task.goal)(&mac), Ok(()));
        mac.press(AppId::Safari, "main", "page:news", Press::Once)
            .unwrap();
        assert_eq!((task.goal)(&mac), Err("no offers by mail".into()));
    }
}
