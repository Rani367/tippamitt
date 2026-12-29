//! Pointing things out on the screen, without touching them.

use crate::{
    planner::script::{Do::*, at, file},
    sim::{AppId, Drawn, Mac},
    tasks::{PERSON, Person, TASK, Task, need},
};
use contract::Shape;

/// So many marks, none of them part of a lesson.
fn marks<const N: usize>(m: &Mac) -> Result<&[Drawn; N], String> {
    let all: Result<&[Drawn; N], _> = m.drawn.as_slice().try_into();
    let all = all.map_err(|_| format!("{N} marks on the screen, and not {}", m.drawn.len()))?;
    need(all.iter().all(|d| !d.is_step), "no lesson")?;
    Ok(all)
}

pub const TASKS: &[Task] = &[
    Task {
        id: "point-new-event",
        wordings: &[
            "Where is the button for a new event?",
            "which button do I press to add something to the calendar? just point at it",
            "I can never find the thing for a new event in here, where is it",
        ],
        setup: |m| m.open_app(AppId::Calendar),
        goal: |m| {
            let [d] = marks(m)?;
            need(d.key == "quick", "the button for a new event marked")?;
            need(!m.calendar.is_writing(), "the button only shown")
        },
        person: Person {
            apps: &["Calendar"],
            ..PERSON
        },
        route: &[
            Show(
                at("button", "Create Quick Event"),
                Shape::Circle,
                "Type the event in one line",
            ),
            Done(&[("the button", "Create Quick Event")]),
        ],
        slip: Some(&[
            Click(at("button", "Create Quick Event")),
            Done(&[("the button", "Create Quick Event")]),
        ]),
        ..TASK
    },
    Task {
        id: "underline-total",
        wordings: &[
            "Underline the total in the invoice mail",
            "draw a line under the total in this invoice",
            "this invoice here, can you underline what it comes to in the end, the total",
        ],
        setup: |m| {
            let id = m.mail.receive_at(
                2,
                "Halden",
                "Invoice for November",
                &[
                    "Twelve storage boxes £84",
                    "Delivery £6",
                    "Total £90",
                    "Please pay within 30 days.",
                ],
            );
            m.mail.selected = Some(id);
            m.open_app(AppId::Mail);
        },
        goal: |m| {
            let [d] = marks(m)?;
            need(d.shape == Shape::Underline, "a line under it")?;
            need(d.name == "Total £90", "the total marked")
        },
        person: Person {
            apps: &["Mail"],
            ..PERSON
        },
        route: &[
            Show(at("text", "Total £90"), Shape::Underline, ""),
            Done(&[("the total", "Total £90")]),
        ],
        slip: Some(&[
            Show(at("text", "Twelve storage boxes"), Shape::Underline, ""),
            Done(&[("the total", "Total £90")]),
        ]),
        ..TASK
    },
    Task {
        id: "number-steps",
        wordings: &[
            "Number the settings for sound and for Bluetooth",
            "put a 1 on Sound and a 2 on Bluetooth in the settings here",
            "in this list, sound and bluetooth, can you put numbers on those two so I find them",
        ],
        setup: |m| m.open_app(AppId::Settings),
        goal: |m| {
            let two: &[Drawn; 2] = marks(m)?;
            let numbered = |name: &str| {
                let mut all = two.iter();
                all.any(|d| d.name == name && d.shape == Shape::Number)
            };
            need(numbered("Sound"), "a number on Sound")?;
            need(numbered("Bluetooth"), "a number on Bluetooth")?;
            need(
                two[0].number != two[1].number,
                "a number of its own for each",
            )
        },
        person: Person {
            apps: &["System Settings"],
            ..PERSON
        },
        route: &[
            Show(at("row", "Sound"), Shape::Number, ""),
            Show(at("row", "Bluetooth"), Shape::Number, ""),
            Done(&[("Sound", "Sound"), ("Bluetooth", "Bluetooth")]),
        ],
        slip: Some(&[
            Show(at("row", "Sound"), Shape::Number, ""),
            Click(at("row", "Bluetooth")),
            Done(&[("Sound", "Sound"), ("Bluetooth", "Bluetooth")]),
        ]),
        ..TASK
    },
    Task {
        id: "show-is-not-teach",
        wordings: &[
            "Show me the invoices folder",
            "show me my invoices, the folder in Documents",
            "can you, um, show me that folder with the invoices, it's somewhere in documents",
        ],
        setup: |m| m.open_app(AppId::Notes),
        goal: |m| {
            need(m.front() == AppId::Finder, "Finder in front")?;
            need(m.finder.folder == "~/Documents/Invoices", "the folder open")?;
            need(m.drawn.iter().all(|d| !d.is_step), "no lesson")
        },
        person: Person {
            apps: &["Finder"],
            ..PERSON
        },
        route: &[
            Open("Finder"),
            Click(at("row", "Documents")),
            Double(file("\"Invoices\"")),
            Done(&[("the folder", "Invoices")]),
        ],
        // Only the title says which folder it is.
        unreadable: &[0, 1, 2],
        slip: Some(&[
            Open("Finder"),
            Click(at("row", "Documents")),
            Show(file("\"Invoices\""), Shape::Circle, "Here"),
            Done(&[("the folder", "Invoices")]),
        ]),
        ..TASK
    },
];
