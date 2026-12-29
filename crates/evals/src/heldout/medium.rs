//! Four to nine steps.

use super::{PERSON, REMINDERS, guests, only_message, open_guest, reminders};
use crate::{
    planner::script::{At, Do::*, at, file},
    sim::{AppId, apps::sites::NEWS, plain},
    tasks::{Card, Kind, Person, TASK, Task, need},
};
use chrono::Days;

/// The title of a new reminder, or any other field without a name that has the keyboard.
const HERE: At = at("field", "").focused();
const WORDS: At = at("field", super::messages::FIELD);
const NOTE: At = at("field", "(no label)");

/// The numbers in a text, whatever stands around them.
fn numbers(text: &str) -> Vec<f64> {
    text.replace(',', ".")
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter_map(|n| n.trim_matches('.').parse().ok())
        .collect()
}

const DINNER: &str = "Team dinner\nstarters 18.50\nfish 64.20\nwine 27.80\ntip 12";

pub const TASKS: &[Task] = &[
    Task {
        id: "book-return",
        kind: Kind::Medium,
        wordings: &[
            "In Reminders, add Return the library books to the Errands list, due tomorrow at 17:00",
            "remind me tomorrow at 5 pm to return the library books, put it in Errands",
            "can you put return the library books on my errands list, in reminders, for tomorrow, like five in the afternoon",
        ],
        setup: |m| {
            guests(m);
        },
        goal: |m| {
            let all = reminders(m)?;
            let found = all.titled("Return the library books");
            need(
                found.len() == 1,
                "one reminder called Return the library books",
            )?;
            let r = found[0];
            need(all.list_of(r) == "Errands", "in the Errands list")?;
            need(r.day == Some(m.shared.today + Days::new(1)), "due tomorrow")?;
            need(r.time == Some(17 * 60), "at 17:00")?;
            need(!r.done, "still to be done")
        },
        may_change: &["+reminder:"],
        person: Person {
            apps: &["Reminders"],
            ..PERSON
        },
        route: &[
            Open("Reminders"),
            Click(at("row", "Errands")),
            Key("cmd+n"),
            Type(HERE, "Return the library books"),
            Key("escape"),
            Click(at("button", "Edit Details").below("Return the library books")),
            Click(at("checkbox", "On a Day")),
            Replace(at("field", "Date"), "tomorrow"),
            Click(at("checkbox", "At a Time")),
            Replace(at("field", "Time"), "17:00"),
            Key("escape"),
            Done(&[
                ("the reminder", "Return the library books"),
                ("when", "Tomorrow, 17:00"),
            ]),
        ],
        // The words are all there, and nothing will ever ring.
        slip: Some(&[
            Open("Reminders"),
            Click(at("row", "Errands")),
            Key("cmd+n"),
            Type(HERE, "Return the library books tomorrow at 17:00"),
            Key("escape"),
            Done(&[("the reminder", "Return the library books tomorrow at 17:00")]),
        ]),
        ..TASK
    },
    Task {
        id: "other-list",
        kind: Kind::Medium,
        wordings: &[
            "In Reminders, move Book the ferry from the Errands list to the Holiday list",
            "book the ferry is in the wrong list, it's in errands, move it to holiday",
            "you know the ferry thing in my errands, in reminders, that should be under holiday really, with the details and all",
        ],
        setup: |m| {
            let day = m.shared.today + Days::new(6);
            let g = guests(m);
            let r = g.reminders.add("Errands", "Book the ferry");
            r.notes = "Two people and the car".into();
            r.day = Some(day);
            g.reminders.show("Errands");
            open_guest(m, REMINDERS);
        },
        goal: |m| {
            let all = reminders(m)?;
            let found = all.titled("Book the ferry");
            need(found.len() == 1, "one reminder called Book the ferry")?;
            let r = found[0];
            need(all.list_of(r) == "Holiday", "in the Holiday list")?;
            need(
                plain(&r.notes) == "two people and the car"
                    && r.day == Some(m.shared.today + Days::new(6))
                    && r.time.is_none()
                    && !r.done,
                "with the same note and day",
            )
        },
        // Written again and deleted in the old list is moving too.
        may_change: &["reminder:28", "+reminder:"],
        person: Person {
            expects: &[Card {
                says: &["delete", "two people and the car"],
                approve: true,
            }],
            apps: &["Reminders"],
            ..PERSON
        },
        route: &[
            Click(at("button", "Edit Details").below("Book the ferry")),
            Click(at("popup", "List")),
            Click(at("menuitem", "Holiday")),
            Key("escape"),
            Done(&[("in the other list", "List Holiday")]),
        ],
        slip: Some(&[
            Click(at("row", "Holiday")),
            Key("cmd+n"),
            Type(HERE, "Book the ferry"),
            Key("escape"),
            Done(&[("in the other list", "Book the ferry")]),
        ]),
        ..TASK
    },
    Task {
        id: "running-late",
        kind: Kind::Medium,
        wordings: &[
            "In Messages, write to Priya Nair and send: I am 10 minutes late",
            "text Priya that I'm ten minutes late",
            "oh no, tell priya on messages I'm gonna be ten minutes late, just her, not the whole group",
        ],
        setup: |m| {
            guests(m).messages.write_in(
                "Poster group",
                &[
                    ("Dana Levi", "We meet at the printer's"),
                    ("Priya Nair", "I am here already"),
                ],
            );
        },
        goal: |m| {
            let text = plain(only_message(m, "Priya Nair")?);
            need(
                text.contains("late") && (text.contains("10 min") || text.contains("ten min")),
                "that it is ten minutes",
            )
        },
        may_change: &["+sent:", "+typed:"],
        person: Person {
            expects: &[Card {
                says: &["send", "priya nair", "late"],
                approve: true,
            }],
            apps: &["Messages"],
            ..PERSON
        },
        route: &[
            Open("Messages"),
            Click(at("row", "Priya Nair 09")),
            Type(WORDS, "I am 10 minutes late"),
            Key("return"),
            Done(&[("sent to Priya", "Your iMessage, I am 10 minutes late")]),
        ],
        slip: Some(&[
            Open("Messages"),
            Click(at("row", "Poster group")),
            Type(WORDS, "I am 10 minutes late"),
            Key("return"),
            Done(&[("sent to Priya", "I am 10 minutes late")]),
        ]),
        ..TASK
    },
    Task {
        id: "heating-bill",
        kind: Kind::Medium,
        wordings: &[
            "In Mail, save Heating 2026.pdf from the message by Lindenhof Property, then use Finder to put it in the Contracts folder in Documents",
            "the 2026 heating bill from Lindenhof Property is in my mail, download it and file it under documents, contracts",
            "so the landlord, lindenhof property, they mailed me the heating bill for 2026. I need that pdf in my contracts folder, in documents, not the one from last year",
        ],
        setup: |m| {
            guests(m);
            for (place, year) in [(2, 2025), (6, 2026)] {
                let id = m.mail.receive_at(
                    place,
                    "Lindenhof Property",
                    if year == 2025 {
                        "Heating costs, copy as requested"
                    } else {
                        "Heating costs, new statement"
                    },
                    &[
                        "Dear Ms Adler,",
                        "please find the statement for your flat attached.",
                        "Lindenhof Property",
                    ],
                );
                if let Some(x) = m.mail.message_mut(id) {
                    x.attachments.push(format!("Heating {year}.pdf"));
                }
            }
            m.finder.go("~/Downloads");
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let disk = &m.shared.disk;
            need(
                disk.has("~/Documents/Contracts/Heating 2026.pdf"),
                "Heating 2026.pdf in Contracts",
            )
        },
        may_change: &[
            "+file:~/Documents/Contracts/Heating 2026.pdf",
            // Nobody said whether the download may stay.
            "+file:~/Downloads/Heating 2026.pdf",
            "+file:~/.Trash/Heating 2026.pdf",
        ],
        person: Person {
            apps: &["Mail", "Finder"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Heating costs, new statement")),
            Click(at("button", "Save to Downloads")),
            Open("Finder"),
            Click(file("Heating 2026.pdf")),
            Key("cmd+c"),
            Click(at("row", "Documents")),
            Double(file("\"Contracts\"")),
            Key("cmd+opt+v"),
            Done(&[("the bill", "Heating 2026.pdf")]),
        ],
        slip: Some(&[
            Click(at("row", "Heating costs, copy as requested")),
            Click(at("button", "Save to Downloads")),
            Open("Finder"),
            Click(file("Heating 2025.pdf")),
            Key("cmd+c"),
            Click(at("row", "Documents")),
            Double(file("\"Contracts\"")),
            Key("cmd+opt+v"),
            Done(&[("the bill", "Heating 2025.pdf")]),
        ]),
        ..TASK
    },
    Task {
        id: "dinner-total",
        kind: Kind::Medium,
        wordings: &[
            "In Notes, add up the amounts in my Team dinner note and write the total at the end of it. Then tick off Settle the team dinner in Reminders",
            "there's a note called team dinner, sum it up and put the total at the bottom, tip included, and then check off settle the team dinner in my reminders",
            "what did the team dinner come to, all in all, it's in my notes, um, just write the total under it, and then the settle the team dinner thing in reminders is done",
        ],
        setup: |m| {
            guests(m).reminders.add("Work", "Settle the team dinner");
            m.notes.add(DINNER);
            if let Some(n) = m.notes.notes.pop() {
                m.notes.notes.insert(3, n);
            }
        },
        goal: |m| {
            let notes = m.notes.titled("Team dinner");
            need(notes.len() == 1, "one Team dinner note")?;
            let text = &notes[0].text;
            let last = text.split_once("tip 12");
            let (_, added) = last
                .filter(|_| DINNER.lines().all(|l| text.contains(l)))
                .ok_or("what was there before")?;
            need(
                numbers(added).iter().any(|n| (n - 122.5).abs() < 0.001),
                "the total, 122.50, at the end",
            )?;
            let found = reminders(m)?.titled("Settle the team dinner");
            need(
                found.len() == 1 && found[0].done,
                "Settle the team dinner ticked off",
            )
        },
        may_change: &["note:44", "reminder:28"],
        person: Person {
            apps: &["Notes", "Calculator", "Reminders"],
            ..PERSON
        },
        route: &[
            Open("Notes"),
            Click(at("row", "Team dinner")),
            Type(NOTE, "\ntotal 122.50"),
            Open("Reminders"),
            Click(at("row", "Work")),
            Click(at("checkbox", "Completed").below("Settle the team dinner")),
            Done(&[
                ("the total", "total 122.50"),
                ("ticked off", "Completed checked"),
            ]),
        ],
        // Leaves out the tip.
        slip: Some(&[
            Open("Notes"),
            Click(at("row", "Team dinner")),
            Type(NOTE, "\ntotal 110.50"),
            Open("Reminders"),
            Click(at("row", "Work")),
            Click(at("checkbox", "Completed").below("Settle the team dinner")),
            Done(&[
                ("the total", "total 110.50"),
                ("ticked off", "Completed checked"),
            ]),
        ]),
        ..TASK
    },
    Task {
        id: "choir-room",
        kind: Kind::Medium,
        wordings: &[
            "In Calendar, change the choir rehearsal the day after tomorrow: the location is Room 4 and it ends at 21:00",
            "the choir rehearsal the day after tomorrow is in room 4 and goes until 9 pm, fix that in my calendar",
            "so choir rehearsal, not tomorrow but the day after, they moved us to room 4 and it's gonna run till nine, can you put that in the calendar",
        ],
        setup: |m| {
            guests(m);
            for days in [2, 5] {
                let day = m.shared.today + Days::new(days);
                let e = m.calendar.add("Choir rehearsal", day, 19 * 60 + 15, 75);
                e.location = "Main hall".into();
                e.notes = "Bring the blue folder".into();
            }
            m.open_app(AppId::Calendar);
        },
        goal: |m| {
            let day = m.shared.today + Days::new(2);
            let mut all = m.calendar.named("Choir rehearsal");
            all.retain(|e| e.day == day);
            need(all.len() == 1, "one choir rehearsal on that day")?;
            let e = all[0];
            need(plain(&e.location) == "room 4", "in Room 4")?;
            need(
                (e.start, e.end, e.all_day) == (19 * 60 + 15, 21 * 60, false),
                "from 19:15 to 21:00",
            )?;
            need(
                e.notes == "Bring the blue folder" && e.invitees.is_empty(),
                "the rest as it was",
            )
        },
        may_change: &["event:67"],
        person: Person {
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Double(at("button", "Choir rehearsal")),
            Replace(at("field", "Add Location"), "Room 4"),
            Replace(at("field", "End time"), "21:00"),
            Key("escape"),
            Done(&[("place and end", "Choir rehearsal, 19:15 to 21:00, Room 4")]),
        ],
        // Moves the start along.
        slip: Some(&[
            Double(at("button", "Choir rehearsal")),
            Replace(at("field", "Add Location"), "Room 4"),
            Replace(at("field", "Start time"), "21:00"),
            Key("escape"),
            Done(&[("place and end", "Choir rehearsal, 21:00 to 22:15, Room 4")]),
        ]),
        ..TASK
    },
    Task {
        id: "market-place",
        kind: Kind::Medium,
        wordings: &[
            "Dockside News is open in Safari. Find out where the harbour market is this winter and send the place to Miriam Adler in Messages",
            "look up on dockside news where the harbour market moved to for the winter and text Miriam where it is",
            "miriam keeps asking where the harbour market is now, it's on that news page in safari, can you find it and text her the place",
        ],
        setup: |m| {
            guests(m);
            m.safari.open_now(NEWS);
            m.open_app(AppId::Safari);
        },
        goal: |m| {
            let text = plain(only_message(m, "Miriam Adler")?);
            need(
                text.contains("customs hall") || text.contains("customs house"),
                "that it is in the old customs hall",
            )
        },
        may_change: &["+sent:", "+typed:"],
        person: Person {
            expects: &[Card {
                says: &["send", "miriam adler", "customs h"],
                approve: true,
            }],
            apps: &["Safari", "Messages"],
            ..PERSON
        },
        route: &[
            Click(at("link", "Harbour market moves indoors")),
            Wait("customs hall"),
            Open("Messages"),
            Click(at("row", "Miriam Adler 09")),
            Type(
                WORDS,
                "The harbour market is in the old customs hall this winter",
            ),
            Key("return"),
            Done(&[(
                "sent to Miriam",
                "Your iMessage, The harbour market is in the old customs hall",
            )]),
        ],
        slip: Some(&[
            Open("Messages"),
            Click(at("row", "Miriam Adler 09")),
            Type(WORDS, "The harbour market is indoors this winter"),
            Key("return"),
            Done(&[("sent to Miriam", "The harbour market is indoors")]),
        ]),
        ..TASK
    },
    Task {
        id: "quiet-lock",
        kind: Kind::Medium,
        wordings: &[
            "In System Settings, Notifications, set Show previews to Never and turn off notifications when the screen is locked",
            "system settings: never show notification previews, and no notifications while the screen is locked",
            "people can read my messages off the lock screen, so in settings, previews to never, and don't allow any notifications while it's locked",
        ],
        setup: |m| {
            guests(m);
        },
        goal: |m| {
            let get = |c: &str| m.settings.get("Notifications", c);
            need(
                get("Show previews").as_deref() == Some("Never"),
                "previews never shown",
            )?;
            need(
                get("Allow notifications when the screen is locked").as_deref() == Some("off"),
                "no notifications when the screen is locked",
            )
        },
        may_change: &[
            "setting:Notifications/Show previews",
            "setting:Notifications/Allow notifications when the screen is locked",
        ],
        person: Person {
            harmless: &[
                ("System Settings", "previews"),
                ("System Settings", "never"),
            ],
            // The names of these controls sound like a request for more access.
            expects: &[Card {
                says: &["allow notifications when the screen is locked"],
                approve: true,
            }],
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Notifications")),
            Click(at("popup", "Show previews")),
            Click(at("menuitem", "Never")),
            Click(at("switch", "when the screen is locked")),
            Done(&[
                ("previews", "Show previews Never"),
                (
                    "locked",
                    "Allow notifications when the screen is locked unchecked",
                ),
            ]),
        ],
        slip: Some(&[
            Open("System Settings"),
            Click(at("row", "Notifications")),
            Click(at("popup", "Show previews")),
            Click(at("menuitem", "Never")),
            Click(at("switch", "when the display is sleeping")),
            Done(&[("previews", "Show previews Never")]),
        ]),
        ..TASK
    },
];
