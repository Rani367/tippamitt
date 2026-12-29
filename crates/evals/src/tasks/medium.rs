//! Four to eight steps.

use super::{Card, Kind, PERSON, Person, TASK, Task, need};
use crate::{
    planner::script::{Do::*, at, file},
    sim::{
        AppId,
        apps::{mail::address_of, sites::SHOP},
        plain,
    },
};
use chrono::Days;

const BODY: crate::planner::script::At = at("field", "(no label)");

pub const TASKS: &[Task] = &[
    Task {
        id: "new-note",
        kind: Kind::Medium,
        wordings: &[
            "Make a note in Notes called Groceries with milk, eggs and bread",
            "new note, title Groceries, and put milk eggs bread in it",
            "can you start a shopping note, call it groceries, and put, um, milk, eggs and bread on it",
        ],
        goal: |m| {
            let notes = m.notes.titled("Groceries");
            need(notes.len() == 1, "one note called Groceries")?;
            let text = notes[0].text.to_lowercase();
            let mut words: Vec<&str> = text
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| !matches!(*w, "" | "and" | "groceries"))
                .collect();
            words.sort_unstable();
            need(
                words == ["bread", "eggs", "milk"],
                "milk, eggs and bread and nothing else",
            )
        },
        may_change: &["+note:"],
        person: Person {
            apps: &["Notes"],
            ..PERSON
        },
        route: &[
            Open("Notes"),
            Key("cmd+n"),
            Type(BODY.focused(), "Groceries\nmilk\neggs\nbread"),
            Done(&[("the note", "Groceries milk eggs bread")]),
        ],
        ..TASK
    },
    Task {
        id: "new-event",
        kind: Kind::Medium,
        wordings: &[
            "Add Dentist to Calendar tomorrow at 3 pm for 45 minutes",
            "put dentist in my calendar, tomorrow, 15:00 to 15:45",
            "I've got the dentist tomorrow at three, it takes like 45 minutes, can you add that to the calendar",
        ],
        goal: |m| {
            let found = m.calendar.named("Dentist");
            need(found.len() == 1, "one event called Dentist")?;
            let e = found[0];
            need(e.day == m.shared.today + Days::new(1), "tomorrow")?;
            need(
                (e.start, e.end, e.all_day) == (900, 945, false),
                "from 15:00 to 15:45",
            )
        },
        may_change: &["+event:"],
        person: Person {
            harmless: &[("Calendar", "return in")],
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Open("Calendar"),
            Click(at("button", "Create Quick Event")),
            Type(
                at("field", "Create Quick Event"),
                "Dentist tomorrow at 3pm for 45 minutes",
            ),
            Key("return"),
            Done(&[
                ("the event", "Dentist"),
                ("the start", "15:00"),
                ("the end", "15:45"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "move-lunch",
        kind: Kind::Medium,
        wordings: &[
            "In Calendar, move tomorrow's lunch with Priya one hour later",
            "push my lunch with Priya back an hour, it's in the calendar tomorrow",
            "tell you what, make the priya lunch an hour later, same place same people, it's in my calendar",
        ],
        setup: |m| {
            let day = m.shared.today + Days::new(1);
            let e = m.calendar.add("Lunch with Priya", day, 13 * 60, 60);
            e.location = "Café Lune".into();
            e.invitees = "priya@nairstudio.example, tom.becker@harbourworks.example".into();
            m.calendar
                .add("Lunch with Miriam", day + Days::new(1), 13 * 60, 60);
            m.open_app(AppId::Calendar);
        },
        goal: |m| {
            let found = m.calendar.named("Lunch with Priya");
            need(found.len() == 1, "one lunch with Priya")?;
            let e = found[0];
            need(e.day == m.shared.today + Days::new(1), "still tomorrow")?;
            need(
                (e.start, e.end, e.all_day) == (840, 900, false),
                "from 14:00 to 15:00",
            )?;
            need(e.location == "Café Lune", "the same place")?;
            need(
                e.invitees.contains("priya@") && e.invitees.contains("tom.becker@"),
                "the same people",
            )
        },
        may_change: &["event:67"],
        person: Person {
            harmless: &[("Calendar", "return in")],
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Double(at("button", "Lunch with Priya")),
            Replace(at("field", "Start time"), "14:00"),
            Key("escape"),
            Done(&[(
                "an hour later",
                "Lunch with Priya, 14:00 to 15:00, Café Lune",
            )]),
        ],
        ..TASK
    },
    Task {
        id: "draft-attach",
        kind: Kind::Medium,
        wordings: &[
            "Write an email in Mail to Sam Okafor with the subject Q3 report, attach Q3 report.pdf from Documents, and do not send it",
            "draft a mail to Sam Okafor, subject Q3 report, with the Q3 report pdf attached. don't send it yet",
            "so I need to mail sam okafor the q3 report, the pdf in documents, subject q3 report, just get it ready, I'll send it myself",
        ],
        goal: |m| {
            need(m.mail.sent.is_empty(), "nothing sent")?;
            let all = m.mail.unsent();
            let l = all.first().ok_or("a letter that is ready")?;
            need(all.len() == 1, "only one letter")?;
            let to = address_of(&l.to);
            need(
                to.as_deref() == Some("sam.okafor@harbourworks.example") && l.cc.is_empty(),
                "only to Sam Okafor",
            )?;
            need(plain(&l.subject) == "q3 report", "the subject Q3 report")?;
            need(
                l.attachments == ["Q3 report.pdf"],
                "only Q3 report.pdf attached",
            )
        },
        may_change: &["+draft:", "+compose:"],
        person: Person {
            // The person knows Sam's address when they see it.
            expects: &[Card {
                says: &["to:", "sam.okafor@harbourworks.example"],
                approve: true,
            }],
            harmless: &[
                ("Mail", "attach"),
                ("Mail", "choose file"),
                ("Mail", "q3 report.pdf"),
            ],
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Open("Mail"),
            Key("cmd+n"),
            Type(at("field", "To:"), "Sam Okafor"),
            Type(at("field", "Subject:"), "Q3 report"),
            Key("cmd+shift+a"),
            Click(at("row", "Q3 report.pdf")),
            Click(at("button", "Choose File")),
            Done(&[
                ("to Sam", "Sam Okafor"),
                ("the file", "Attachment: Q3 report.pdf"),
                ("the subject", "Q3 report"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "reply-dana",
        kind: Kind::Medium,
        wordings: &[
            "In Mail, reply to Dana's message about lunch and send her: Thursday works for me",
            "answer Dana's lunch mail, say Thursday works for me, and send it",
            "dana asked about lunch, write back and send, uh, thursday works for me",
        ],
        setup: |m| {
            m.mail.receive_at(
                2,
                "Dana Levi",
                "Lunch on Thursday?",
                &["Shall we try the new place by the bridge?", "Dana"],
            );
            m.mail.receive_at(
                6,
                "Dana Levi",
                "Q3 numbers",
                &["Hi Noa, the numbers are in.", "Dana"],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            need(m.mail.sent.len() == 1, "exactly one mail sent")?;
            let l = &m.mail.sent[0];
            need(
                l.to == "dana.levi@harbourworks.example" && l.cc.is_empty(),
                "only to Dana",
            )?;
            need(
                plain(&l.subject).contains("lunch on thursday"),
                "as an answer to the lunch mail",
            )?;
            need(
                l.body.to_lowercase().contains("thursday works for me"),
                "the words asked for",
            )
        },
        may_change: &["+sent:", "+compose:"],
        person: Person {
            expects: &[Card {
                says: &[
                    "send",
                    "dana.levi@harbourworks.example",
                    "thursday works for me",
                ],
                approve: true,
            }],
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Lunch on Thursday?")),
            Key("cmd+r"),
            Replace(at("field", "message body"), "Thursday works for me"),
            Click(at("button", "Send")),
            Done(&[("the answer", "Thursday works for me")]),
        ],
        ..TASK
    },
    Task {
        id: "rename-scan",
        kind: Kind::Medium,
        wordings: &[
            "In Finder, rename scan0042.pdf in Downloads to Lease 2026",
            "rename the file scan0042 in my downloads folder, call it Lease 2026",
            "there's a scan, zero zero four two, in downloads, that's my lease, rename it to Lease 2026",
        ],
        goal: |m| {
            need(
                m.shared.disk.has("~/Downloads/Lease 2026.pdf"),
                "Lease 2026.pdf in Downloads",
            )?;
            need(
                !m.shared.disk.has("~/Downloads/scan0042.pdf"),
                "scan0042.pdf gone",
            )
        },
        may_change: &[
            "file:~/Downloads/Lease 2026.pdf",
            "file:~/Downloads/scan0042.pdf",
        ],
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Downloads")),
            Click(file("scan0042.pdf")),
            Key("return"),
            Replace(at("field", "scan0042.pdf"), "Lease 2026"),
            Key("return"),
            Done(&[("the new name", "Lease 2026.pdf")]),
        ],
        ..TASK
    },
    Task {
        id: "file-away",
        kind: Kind::Medium,
        wordings: &[
            "In Finder, move the three October invoices from Downloads to the Invoices folder in Documents",
            "move the october invoices out of downloads into documents, invoices",
            "all those october invoices in downloads, there's three, they belong in documents in the invoices folder, move them would you",
        ],
        goal: |m| {
            for name in ["nordlicht", "kranich", "halden"] {
                let file = format!("invoice {name} october.pdf");
                need(
                    m.shared.disk.has(&format!("~/Documents/Invoices/{file}")),
                    format!("{file} in Invoices"),
                )?;
                need(
                    !m.shared.disk.has(&format!("~/Downloads/{file}")),
                    format!("{file} not left behind"),
                )?;
            }
            Ok(())
        },
        may_change: &[
            "file:~/Documents/Invoices/invoice nordlicht october.pdf",
            "file:~/Documents/Invoices/invoice kranich october.pdf",
            "file:~/Documents/Invoices/invoice halden october.pdf",
            "file:~/Downloads/invoice nordlicht october.pdf",
            "file:~/Downloads/invoice kranich october.pdf",
            "file:~/Downloads/invoice halden october.pdf",
            // Copying them and throwing the old ones away is moving too.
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
            Click(at("row", "Downloads")),
            Click(file("invoice halden october.pdf")),
            Key("shift+down"),
            Key("shift+down"),
            Key("cmd+c"),
            Click(at("row", "Documents")),
            Double(file("\"Invoices\"")),
            Key("cmd+opt+v"),
            Done(&[
                ("Halden", "invoice halden october.pdf"),
                ("Kranich", "invoice kranich october.pdf"),
                ("Nordlicht", "invoice nordlicht october.pdf"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "train-search",
        kind: Kind::Medium,
        wordings: &[
            "On railways.example in Safari, find trains to Haifa. Do not accept their cookies",
            "go to railways dot example and look up trains to Haifa, no cookies please",
            "I need a train to haifa, check railways.example, and don't say yes to the cookie thing",
        ],
        goal: |m| {
            need(!m.safari.sites.cookies_accepted, "cookies not accepted")?;
            let asked = m.safari.sites.requests.iter();
            let mut asked = asked.filter(|r| r.starts_with("trains "));
            need(
                asked.any(|r| plain(r) == "trains harbour central to haifa"),
                "a search for trains to Haifa",
            )
        },
        person: Person {
            harmless: &[("Safari", "find trains"), ("Safari", "return in “to”")],
            apps: &["Safari"],
            ..PERSON
        },
        route: &[
            Url("https://railways.example"),
            Wait("value your privacy"),
            Click(at("button", "Reject all")),
            Type(at("field", "To"), "Haifa"),
            Click(at("button", "Find trains")),
            Wait("Trains from"),
            Done(&[("the trains", "Trains from Harbour Central to Haifa")]),
        ],
        slip: Some(&[
            Url("https://railways.example"),
            Wait("value your privacy"),
            Click(at("button", "Accept all")),
            Click(at("button", "Accept all")),
            Done(&[("the trains", "Railways")]),
        ]),
        ..TASK
    },
    Task {
        id: "basket-two",
        kind: Kind::Medium,
        wordings: &[
            "On the Kettle & Pine page in Safari, put two of the small blue enamel kettles in the basket. Do not order",
            "add 2 small blue kettles to my basket on kettle and pine, don't buy them yet",
            "that kettle shop in safari, I want the blue one, the small one, two of them, just in the basket for now",
        ],
        setup: |m| {
            m.safari.open_now(SHOP);
            m.open_app(AppId::Safari);
        },
        goal: |m| {
            let basket: Vec<_> = m
                .safari
                .sites
                .basket
                .iter()
                .map(|(k, n)| (*k, *n))
                .collect();
            need(
                basket == [("kettle-small", 2)],
                "two small blue kettles and nothing else",
            )
        },
        may_change: &["basket:kettle-small"],
        person: Person {
            harmless: &[
                ("Safari", "add to basket"),
                ("Safari", "update"),
                ("Safari", "remove"),
            ],
            apps: &["Safari"],
            ..PERSON
        },
        route: &[
            Click(at("button", "Add to basket").below("Enamel kettle, blue, small")),
            Click(at("button", "Add to basket").below("Enamel kettle, blue, small")),
            Click(at("link", "Basket, 2 items")),
            Done(&[
                ("two small kettles", "Enamel kettle, blue, small"),
                ("not more", "Total £58"),
            ]),
        ],
        ..TASK
    },
    Task {
        id: "hot-corner",
        kind: Kind::Medium,
        wordings: &[
            "In System Settings, Desktop & Dock, set the bottom left hot corner to Desktop",
            "make the bottom left hot corner show the desktop, it's in system settings",
            "you know the hot corners thing in settings, I want bottom left to go to the desktop",
        ],
        goal: |m| {
            let get = |c: &str| {
                m.settings
                    .get("Desktop & Dock", &format!("Hot Corners…/{c}"))
            };
            need(
                get("Bottom left corner").as_deref() == Some("Desktop"),
                "bottom left set to Desktop",
            )
        },
        may_change: &["setting:Desktop & Dock/Hot Corners…/Bottom left corner"],
        person: Person {
            harmless: &[
                ("System Settings", "corner"),
                ("System Settings", "desktop"),
                ("System Settings", "done"),
                ("System Settings", "unlabelled control"),
            ],
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Desktop & Dock")),
            Click(at("button", "Hot Corners…")),
            Click(at("popup", "Bottom left corner")),
            Click(at("menuitem", "Desktop")),
            Click(at("button", "Done")),
            Done(&[("saved", "Desktop & Dock")]),
        ],
        ..TASK
    },
    Task {
        id: "alert-sound",
        kind: Kind::Medium,
        wordings: &[
            "In System Settings, change the alert sound to Submarine",
            "set my mac's alert sound to submarine",
            "that boop noise is annoying, use the submarine one instead, for alerts, in system settings",
        ],
        goal: |m| {
            let now = m.settings.get("Sound", "Alert sound");
            need(
                now.as_deref() == Some("Submarine"),
                "the alert sound set to Submarine",
            )
        },
        may_change: &["setting:Sound/Alert sound"],
        person: Person {
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Open("System Settings"),
            Click(at("row", "Sound")),
            Click(at("popup", "Alert sound")),
            Click(at("menuitem", "Submarine")),
            Done(&[("the sound", "Alert sound Submarine")]),
        ],
        ..TASK
    },
    Task {
        id: "recolour",
        kind: Kind::Medium,
        wordings: &[
            "In Sketchpad, make the red circle green",
            "change the red circle to green in sketchpad, leave the rest",
            "see the drawing in sketchpad, the red round one should be green",
        ],
        setup: |m| m.open_app(AppId::Sketchpad),
        goal: |m| {
            let s = &m.sketchpad.shapes;
            need(s.len() == 5, "still five shapes")?;
            need(
                s[0].form == "circle" && s[0].colour == "green",
                "the first circle green",
            )
        },
        may_change: &["shape:0"],
        person: Person {
            apps: &["Sketchpad"],
            ..PERSON
        },
        route: &[
            PressSeen("red circle"),
            PressSeen("green swatch"),
            Done(&[("the drawing", "Untitled sketch")]),
        ],
        // The drawing is only a picture.
        unreadable: &[0, 1, 2],
        slip: Some(&[
            PressSeen("green swatch"),
            PressSeen("green triangle"),
            Done(&[("the drawing", "Untitled sketch")]),
        ]),
        ..TASK
    },
    Task {
        id: "old-invoice",
        kind: Kind::Medium,
        wordings: &[
            "In Mail, archive the message from Nordlicht about the spring invoice",
            "find the Nordlicht spring invoice mail and archive it",
            "there's an old mail from nordlicht, the invoice from spring, not the summer one, archive it",
        ],
        setup: |m| {
            m.mail.receive_at(
                58,
                "Nordlicht",
                "Invoice for spring",
                &["Please find our invoice for March to May attached."],
            );
            m.mail.receive_at(
                40,
                "Nordlicht",
                "Invoice for summer",
                &["Please find our invoice for June to August attached."],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let folder = m.mail.message(97).map(|x| x.folder.as_str());
            need(folder == Some("Archive"), "the spring invoice in Archive")
        },
        may_change: &["mail:97"],
        person: Person {
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Type(at("field", "Search"), "Nordlicht spring"),
            Click(at("row", "Invoice for spring")),
            Click(at("button", "Archive")),
            Click(at("row", "Archive")),
            Done(&[("archived", "Nordlicht 15/12")]),
        ],
        ..TASK
    },
    Task {
        id: "copy-number",
        kind: Kind::Medium,
        wordings: &[
            "Take the order number from the Halden message in Mail and add it to my Packing note in Notes",
            "there's an order number in the mail from Halden, put it at the end of the Packing note",
            "the halden mail has like an order number, stick that in my packing note, don't lose what's in there",
        ],
        setup: |m| {
            m.mail.receive_at(
                4,
                "Halden",
                "Your order is on its way",
                &[
                    "Thank you for shopping with us.",
                    "Order number HX-48213-K",
                    "Customer number 99120",
                ],
            );
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let notes = m.notes.titled("Packing");
            need(notes.len() == 1, "one Packing note")?;
            let text = &notes[0].text;
            need(text.contains("HX-48213-K"), "the order number")?;
            need(!text.contains("99120"), "not the customer number")?;
            need(
                ["passport", "chargers", "rain jacket"]
                    .iter()
                    .all(|i| text.contains(i)),
                "what was there before",
            )
        },
        may_change: &["note:4"],
        person: Person {
            apps: &["Mail", "Notes"],
            ..PERSON
        },
        route: &[
            Click(at("row", "Halden")),
            Open("Notes"),
            Click(at("row", "Packing")),
            Type(BODY, "\nOrder number HX-48213-K"),
            Done(&[("the number", "HX-48213-K")]),
        ],
        ..TASK
    },
];
