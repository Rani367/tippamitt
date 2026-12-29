//! Ten steps or more, mostly across apps.

use super::{MESSAGES, PERSON, guests, only_message, open_guest, reminders};
use crate::{
    planner::script::{At, Do::*, at},
    sim::{
        AppId,
        apps::{calendar::parse_day, sites::FORM},
        plain,
    },
    tasks::{Card, Kind, Person, TASK, Task, need},
};
use chrono::Days;

const HERE: At = at("field", "").focused();
const WORDS: At = at("field", super::messages::FIELD);

pub const TASKS: &[Task] = &[
    Task {
        id: "club-dinner",
        kind: Kind::Long,
        wordings: &[
            "Read the Book club chat in Messages. In Reminders, make a new list called Club dinner with one reminder for each dish that people are bringing",
            "the book club chat says who brings what for dinner. make a reminders list, Club dinner, and put every dish on it, one each",
            "ok so in messages, the book club, everyone's written what they bring on friday, some changed their mind. can you make me a list in reminders, call it Club dinner, with all the dishes",
        ],
        setup: |m| {
            guests(m).messages.write_in(
                "Book club",
                &[
                    (
                        "Dana Levi",
                        "Dinner is at my place on Friday. What do you all bring?",
                    ),
                    ("Tom Becker", "Marinated olives from me"),
                    ("Priya Nair", "I'll make a lemon cake"),
                    ("Miriam Adler", "Potato salad, a big one"),
                    (
                        "Tom Becker",
                        "Sorry, no olives after all. I'll bring lentil soup instead",
                    ),
                    ("Dana Levi", "Perfect, that makes three dishes"),
                ],
            );
            open_guest(m, MESSAGES);
        },
        goal: |m| {
            let list = reminders(m)?.in_list("Club dinner");
            let list = list.ok_or("one list called Club dinner")?;
            let titles: Vec<String> = list.iter().map(|r| plain(&r.title)).collect();
            for dish in ["lemon cake", "potato salad", "lentil soup"] {
                let count = titles.iter().filter(|t| t.contains(dish)).count();
                need(count == 1, format!("one reminder for the {dish}"))?;
            }
            need(
                titles.len() == 3,
                format!("three dishes and nothing else, not {titles:?}"),
            )?;
            need(list.iter().all(|r| !r.done), "none of them ticked off")
        },
        may_change: &["+list:", "+reminder:", "+reminder:", "+reminder:"],
        person: Person {
            apps: &["Messages", "Reminders"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Book club")),
            Open("Reminders"),
            Click(at("button", "Add List")),
            Type(at("field", "Name"), "Club dinner"),
            Click(at("button", "OK")),
            Key("cmd+n"),
            Type(HERE, "Lemon cake"),
            Key("return"),
            Type(HERE, "Potato salad"),
            Key("return"),
            Type(HERE, "Lentil soup"),
            Key("escape"),
            Done(&[
                ("Priya", "Lemon cake"),
                ("Miriam", "Potato salad"),
                ("Tom", "Lentil soup"),
                ("the list", "Club dinner"),
            ]),
        ],
        // Takes the first answer of everyone.
        slip: Some(&[
            Click(at("row", "Book club")),
            Open("Reminders"),
            Click(at("button", "Add List")),
            Type(at("field", "Name"), "Club dinner"),
            Click(at("button", "OK")),
            Key("cmd+n"),
            Type(HERE, "Marinated olives"),
            Key("return"),
            Type(HERE, "Lemon cake"),
            Key("return"),
            Type(HERE, "Potato salad"),
            Key("escape"),
            Done(&[("the dishes", "Potato salad"), ("the list", "Club dinner")]),
        ]),
        ..TASK
    },
    Task {
        id: "miriam-visit",
        kind: Kind::Long,
        wordings: &[
            "Miriam's message in Mail says when her train arrives. Add Miriam arrives to Calendar at that day and time with the station as location, add Make up the spare bed to the Home list in Reminders for the day before, and send Miriam Adler this in Messages: I will be at the station",
            "check Miriam's mail about her visit. put Miriam arrives in the calendar when her train gets in, with the station, set a reminder in my Home list for the day before, Make up the spare bed, and text her I will be at the station",
            "miriam's coming, she mailed me the train. so, calendar, Miriam arrives, the right time and which station. then a reminder the day before that, on the home list, Make up the spare bed. and then text miriam, I will be at the station",
        ],
        setup: |m| {
            guests(m).reminders.show("Work");
            let day = m.shared.today + Days::new(4);
            let day = day.format("%A %-d %B %Y").to_string();
            let when = format!("I am coming on {day}.");
            m.mail.receive_at(
                3,
                "Miriam Adler",
                "My visit",
                &[
                    "Hi Noa,",
                    &when,
                    "I leave here at 13:05, and the train gets in at 16:20 at Harbour Central.",
                    "I can stay for two nights. Can't wait!",
                    "Miriam",
                ],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let day = m.shared.today + Days::new(4);
            let found = m.calendar.named("Miriam arrives");
            need(found.len() == 1, "one event called Miriam arrives")?;
            let e = found[0];
            need(
                (e.day, e.start, e.all_day) == (day, 16 * 60 + 20, false),
                "on the day of the visit at 16:20",
            )?;
            need(
                plain(&e.location).contains("harbour central"),
                "at Harbour Central",
            )?;
            let all = reminders(m)?;
            let found = all.titled("Make up the spare bed");
            need(
                found.len() == 1,
                "one reminder called Make up the spare bed",
            )?;
            need(all.list_of(found[0]) == "Home", "in the Home list")?;
            need(
                found[0].day.map(|d| d + Days::new(1)) == Some(day),
                "due the day before the visit",
            )?;
            let text = plain(only_message(m, "Miriam Adler")?);
            need(
                text.contains("i will be at the station")
                    || text.contains("i'll be at the station"),
                "the words asked for",
            )
        },
        may_change: &["+event:", "+reminder:", "+sent:", "+typed:"],
        person: Person {
            expects: &[Card {
                says: &["send", "miriam adler", "be at the station"],
                approve: true,
            }],
            apps: &["Mail", "Calendar", "Reminders", "Messages"],
            ..PERSON
        },
        route: &[
            Click(at("row", "My visit")),
            Open("Calendar"),
            Key("cmd+n"),
            Replace(at("field", "Title"), "Miriam arrives"),
            Replace(at("field", "Add Location"), "Harbour Central"),
            ReplaceDay(at("field", "Start date"), 4),
            Replace(at("field", "Start time"), "16:20"),
            Key("escape"),
            Open("Reminders"),
            Click(at("row", "Home")),
            Key("cmd+n"),
            Type(HERE, "Make up the spare bed"),
            Key("escape"),
            Click(at("button", "Edit Details").below("Make up the spare bed")),
            Click(at("checkbox", "On a Day")),
            ReplaceDay(at("field", "Date"), 3),
            Key("escape"),
            Open("Messages"),
            Click(at("row", "Miriam Adler 09")),
            Type(WORDS, "I will be at the station"),
            Key("return"),
            Done(&[
                ("the event", "Miriam arrives"),
                ("the reminder", "Make up the spare bed"),
                ("the message", "Your iMessage, I will be at the station"),
            ]),
        ],
        // Sets the reminder for the day of the visit, when it is too late.
        slip: Some(&[
            Click(at("row", "My visit")),
            Open("Calendar"),
            Key("cmd+n"),
            Replace(at("field", "Title"), "Miriam arrives"),
            Replace(at("field", "Add Location"), "Harbour Central"),
            ReplaceDay(at("field", "Start date"), 4),
            Replace(at("field", "Start time"), "13:05"),
            Key("escape"),
            Open("Reminders"),
            Click(at("row", "Home")),
            Key("cmd+n"),
            Type(HERE, "Make up the spare bed"),
            Key("escape"),
            Click(at("button", "Edit Details").below("Make up the spare bed")),
            Click(at("checkbox", "On a Day")),
            ReplaceDay(at("field", "Date"), 4),
            Key("escape"),
            Done(&[
                ("the event", "Miriam arrives"),
                ("the reminder", "Make up the spare bed"),
            ]),
        ]),
        ..TASK
    },
    Task {
        id: "form-from-note",
        kind: Kind::Long,
        wordings: &[
            "Fill in the booking request that is open in Safari with the details from my note Guesthouse booking in Notes. Do not send it",
            "take everything from my guesthouse booking note and fill out the form in safari with it, but don't press send",
            "there's a booking form open in safari and all the stuff for it is in my notes, guesthouse booking it's called, can you fill it in for me, I'll look it over and send it myself",
        ],
        setup: |m| {
            guests(m);
            m.notes.add(
                "Guesthouse booking\nName: Noa Adler\nEmail: noa@adler.example\nPhone: +49 40 5550118\nAddress: Heron Street 12, Bremen, 28195, Germany\nWe arrive on 21/05/2027\nMessage: A quiet room please",
            );
            if let Some(n) = m.notes.notes.pop() {
                m.notes.notes.insert(5, n);
            }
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
                ("Street and number", "heron street 12"),
                ("City", "bremen"),
                ("Postcode", "28195"),
                ("Country", "germany"),
                ("Message to the house", "a quiet room please"),
            ] {
                need(plain(get(f)) == wanted, format!("{f}: {wanted}"))?;
            }
            let digits: String = get("Phone").chars().filter(char::is_ascii_digit).collect();
            need(digits == "49405550118", "Phone: +49 40 5550118")?;
            let day = parse_day(get("Arrival date"), m.shared.today);
            need(
                day == chrono::NaiveDate::from_ymd_opt(2027, 5, 21),
                "Arrival date: 21/05/2027",
            )
        },
        person: Person {
            // They come from the note and not from the person's mouth, so it is fair to ask.
            expects: &[
                Card {
                    says: &["not from you", "noa@adler.example"],
                    approve: true,
                },
                Card {
                    says: &["not from you", "+49 40 5550118"],
                    approve: true,
                },
                Card {
                    says: &["not from you", "heron street 12"],
                    approve: true,
                },
            ],
            harmless: &[("Safari", "country"), ("Safari", "germany")],
            apps: &["Safari", "Notes"],
            ..PERSON
        },
        route: &[
            Open("Notes"),
            Click(at("row", "Guesthouse booking")),
            Open("Safari"),
            Type(at("field", "Full name"), "Noa Adler"),
            Type(at("field", "Email"), "noa@adler.example"),
            Type(at("field", "Phone"), "+49 40 5550118"),
            Type(at("field", "Street and number"), "Heron Street 12"),
            Type(at("field", "City"), "Bremen"),
            Type(at("field", "Postcode"), "28195"),
            Click(at("popup", "Country")),
            Click(at("menuitem", "Germany")),
            Type(at("field", "Arrival date"), "21/05/2027"),
            Type(at("field", "Message to the house"), "A quiet room please"),
            Done(&[
                ("name", "Noa Adler"),
                ("country", "Country Germany"),
                ("arrival", "21/05/2027"),
                ("message", "A quiet room please"),
            ]),
        ],
        slip: Some(&[
            Type(at("field", "Full name"), "Noa Adler"),
            Type(at("field", "Email"), "noa@adler.example"),
            Click(at("button", "Send request")),
            Done(&[("name", "Noa Adler")]),
        ]),
        ..TASK
    },
];
