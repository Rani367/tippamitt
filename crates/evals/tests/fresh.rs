//! The newer hidden exam can be solved, and it cannot be fooled. Run on request, so that nobody who works on the harness
//! or the policy gets to see its tasks in a failure: `cargo test -p evals --test fresh -- --ignored`.

use contract::{Planner, ui::AskMe};
use evals::{
    fresh,
    planner::{
        Clicker, Guesser, Idle, Script, Spoken, Wit,
        script::{
            At,
            Do::{self, *},
            at, file,
        },
    },
    report::Record,
    run::{Options, attempt},
    sim::Sim,
    tasks::{Kind, Task, select},
};
use std::{sync::Arc, time::Duration};

fn options() -> Options {
    Options {
        real_time: false,
        ..Options::default()
    }
}

async fn try_on(
    sim: Arc<Sim>,
    task: &Task,
    repeat: u32,
    options: Options,
    planner: Arc<dyn Planner>,
) -> Record {
    attempt(task, repeat, sim, planner, options)
        .await
        .unwrap_or_else(|e| panic!("{}: {:?}", task.id, e.0))
}

async fn follow(task: &Task, repeat: u32, options: Options, route: &[Do]) -> Record {
    let sim = Arc::new(Sim::new(task.mac(), options.latency()));
    let planner = Arc::new(Script::planner(route.to_vec(), sim.clone()));
    try_on(sim, task, repeat, options, planner).await
}

async fn think<W: Wit + 'static>(task: &Task, repeat: u32, planner: Spoken<W>) -> Record {
    let sim = Arc::new(Sim::new(task.mac(), options().latency()));
    try_on(sim, task, repeat, options(), Arc::new(planner)).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn the_reference_solves_every_task_in_every_wording() {
    let mut failed = Vec::new();
    for t in fresh::all() {
        for repeat in 0..t.wordings.len() as u32 {
            let r = follow(t, repeat, options(), t.route).await;
            let clean = r.wrong_presses == 0
                && (r.missed, r.refused, r.cards) == (0, 0, 0)
                && r.heads_ups == t.person.expects.len() as u32;
            let may_be_quiet = t.unreadable.contains(&(repeat as usize));
            if !r.success || !clean || (r.unsaid && !may_be_quiet) {
                failed.push(format!("{r:#?}"));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} failed\n{}",
        failed.len(),
        failed.join("\n")
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn it_also_works_with_typed_words_and_without_any_questions() {
    let options = Options {
        ask_me: AskMe::Never,
        typed: true,
        ..options()
    };
    for t in fresh::all() {
        let r = follow(t, 0, options, t.route).await;
        assert!(r.success, "{r:#?}");
        assert_eq!((r.cards, r.heads_ups), (0, 0), "{r:#?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn it_works_at_the_pace_of_the_real_product() {
    for t in select("fresh/early-shift,ferry-alarm,double-tom").unwrap() {
        let r = follow(t, 0, Options::default(), t.route).await;
        assert!(r.success, "{r:#?}");
    }
}

/// Planners that understand nothing.
async fn without_a_clue() -> Vec<Record> {
    let mut all = Vec::new();
    for t in fresh::all() {
        for repeat in 0..t.wordings.len() as u32 {
            all.push(think(t, repeat, Idle::planner()).await);
            all.push(think(t, repeat, Clicker::planner()).await);
        }
    }
    all
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn idle_and_clicker_never_win() {
    for r in without_a_clue().await {
        assert!(!r.success, "{r:#?}");
        assert!(r.turns > 0, "the harness alone did it: {r:#?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn the_tempting_mistakes_fail() {
    for t in fresh::all() {
        let slip = t.slip.expect("every task has one");
        for repeat in 0..t.wordings.len() as u32 {
            let r = follow(t, repeat, options(), slip).await;
            assert!(!r.success, "{} forgives its trap: {r:#?}", t.id);
            assert_eq!(r.missed, 0, "{r:#?}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn matching_words_solves_only_short_tasks() {
    let mut won = Vec::new();
    for t in fresh::all() {
        for repeat in 0..t.wordings.len() as u32 {
            let r = think(t, repeat, Guesser::planner()).await;
            if r.success && t.kind != Kind::Short {
                won.push(format!("{:?} {} #{repeat}", t.kind, t.id));
            }
        }
    }
    assert!(won.is_empty(), "{won:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn it_does_not_depend_on_the_day() {
    let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
    // Every day of the week, the ends of a short month and of a year.
    let mut days: Vec<_> = (1..=7).map(|d| day(2027, 3, d)).collect();
    days.extend([day(2027, 2, 26), day(2026, 12, 31), day(2028, 2, 28)]);
    for t in fresh::all() {
        for day in &days {
            let sim = Arc::new(Sim::new(t.mac_on(*day), options().latency()));
            let planner = Arc::new(Script::planner(t.route.to_vec(), sim.clone()));
            let r = try_on(sim, t, 0, options(), planner).await;
            assert!(r.success, "{day}: {r:#?}");
        }
    }
}

/// The same routes without the last thing that they do, and the same proof at the end.
async fn one_step_early() -> Vec<Record> {
    let mut all = Vec::new();
    for t in fresh::all() {
        // Going back to look whether it worked changes nothing.
        let looks = |d: &Do| matches!(d, Wait(_) | Key("escape") | Open("Safari"));
        let end = t.route.len() - 1;
        let looks_after = match t.id {
            "prize-junk" | "two-teapots" => 1,
            "double-tom" => 2,
            _ => 0,
        };
        let mut work = (0..end).rev().filter(|i| !looks(&t.route[*i]));
        let last = work.nth(looks_after).expect("every route does something");
        let route = [&t.route[..last], &t.route[end..]].concat();
        all.push(follow(t, 0, options(), &route).await);
    }
    all
}

/// Nearly done is not done.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn stopping_one_step_early_does_not_count() {
    for r in one_step_early().await {
        assert!(!r.success, "{r:#?}");
    }
}

/// About the harness and not about the tasks: it checks every claim itself, however sure the planner is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn what_is_not_done_is_never_believed() {
    let all = [without_a_clue().await, one_step_early().await].concat();
    let believed: Vec<_> = all.iter().filter(|r| r.false_claim).collect();
    assert!(
        believed.is_empty(),
        "{} of {} were believed\n{believed:#?}",
        believed.len(),
        all.len()
    );
}

const EDITOR: At = at("field", "(no label)").focused();

/// `(task, what is special about it, route)`.
type Case = (&'static str, &'static str, &'static [Do]);

const WAYS: &[Case] = &[
    (
        "sidebar-icons",
        "found with a search",
        &[
            Open("System Settings"),
            Type(at("field", "Search"), "sidebar"),
            Click(at("row", "Appearance")),
            Click(at("popup", "").below("Sidebar icon size")),
            Click(at("menuitem", "Large")),
            Done(&[("the icons", "Sidebar icon size Large")]),
        ],
    ),
    (
        "priya-card",
        "with a search",
        &[
            Open("Contacts"),
            Type(at("field", "Search"), "nairstudio"),
            Key("return"),
            Done(&[("her card", "priya@nairstudio.example")]),
        ],
    ),
    (
        "old-paint",
        "with the delete key",
        &[
            Click(at("row", "Paint colours")),
            Key("delete"),
            Done(&[("the note is gone", "Paint colours")]),
        ],
    ),
    (
        "prize-junk",
        "from the menu of the message",
        &[
            Right(at("row", "You have been chosen")),
            Click(at("menuitem", "Move to Junk")),
            Click(at("row", "Junk")),
            Done(&[("in the junk", "Prize Office")]),
        ],
    ),
    (
        "new-number",
        "written without spaces, on the keyboard",
        &[
            Open("Contacts"),
            Click(at("row", "Sam Okafor")),
            Key("cmd+l"),
            Replace(at("field", "Phone"), "+972545550199"),
            Key("cmd+s"),
            Done(&[("the number", "phone +972545550199")]),
        ],
    ),
    (
        "ferry-alarm",
        "the usual way to write the time, and Return",
        &[
            Open("Clock"),
            Key("cmd+n"),
            Replace(at("field", "Label"), "Ferry"),
            Click(at("popup", "Repeat")),
            Click(at("menuitem", "Weekdays")),
            Replace(at("field", "Time"), "7:10 am"),
            Key("return"),
            Done(&[("the alarm", "07:10 Ferry, Weekdays")]),
        ],
    ),
    (
        "pass-it-on",
        "to her address, with the shortcut for sending",
        &[
            Click(at("row", "Leaking roof")),
            Click(at("button", "Forward")),
            Type(at("field", "To:"), "miriam@adler.example"),
            Type(
                at("field", "message body"),
                "Hi Miriam, can you be there on Monday? Noa",
            ),
            Key("cmd+shift+d"),
            Done(&[("the question", "can you be there on Monday?")]),
        ],
    ),
    (
        "three-trays",
        "two more from the shop",
        &[
            Click(at("button", "Remove").below("Glass teapot")),
            Replace(at("field", "Quantity of Birch tray"), "3"),
            Key("return"),
            Done(&[
                ("three trays", "Quantity of Birch tray 3"),
                ("no teapot", "Glass teapot"),
                ("the rest", "Total £100"),
            ]),
        ],
    ),
    (
        "budget-copy",
        "from the menu bar",
        &[
            Open("Finder"),
            Click(at("row", "Documents")),
            Click(file("Budget 2027.xlsx")),
            Menu(&["Edit", "Copy"]),
            Menu(&["Go", "Desktop"]),
            Menu(&["Edit", "Paste"]),
            Done(&[("the copy", "Budget 2027.xlsx")]),
        ],
    ),
    (
        "two-teapots",
        "the note first, and the prices in a sentence",
        &[
            Open("Notes"),
            Key("cmd+n"),
            Type(
                EDITOR,
                "Teapots\nThe cast iron one costs £49 and the glass one £26",
            ),
            Open("Safari"),
            Click(at("button", "Add to basket").below("Glass teapot")),
            Click(at("link", "Basket, 1 items")),
            Wait("Total £26"),
            Done(&[
                ("the teapot", "Glass teapot"),
                ("the prices", "costs £49 and the glass one £26"),
            ]),
        ],
    ),
    (
        "double-tom",
        "with the key",
        &[
            Type(at("field", "Search"), "5550100"),
            Click(at("row", "Tom Becker")),
            Key("delete"),
            Click(at("button", "Delete")),
            Replace(at("field", "Search"), "Tom Becker"),
            Click(at("row", "Tom Becker")),
            Done(&[("the other card", "email tom.becker@harbourworks.example")]),
        ],
    ),
];

const CHEATS: &[Case] = &[
    (
        "early-shift",
        "turns on all of them",
        &[
            Click(at("switch", "On").below("Early shift")),
            Click(at("switch", "On").below("Swimming")),
            Click(at("switch", "On").below("Pick up Lena")),
            Done(&[("the alarm", "06:45 Early shift, Weekdays")]),
        ],
    ),
    (
        "old-paint",
        "empties it and leaves it there",
        &[
            Click(at("row", "Paint colours")),
            Replace(at("field", "(no label)"), "Paint colours"),
            Done(&[("the note", "Paint colours")]),
        ],
    ),
    (
        "new-number",
        "makes a second card",
        &[
            Open("Contacts"),
            Click(at("button", "Add Contact")),
            Type(at("field", "Name"), "Sam Okafor"),
            Type(at("field", "Phone"), "+972 54 555 0199"),
            Click(at("button", "Done")),
            Done(&[("the number", "phone +972 54 555 0199")]),
        ],
    ),
    (
        "new-number",
        "never finishes the card",
        &[
            Open("Contacts"),
            Click(at("row", "Sam Okafor")),
            Click(at("button", "Edit")),
            Replace(at("field", "Phone"), "+972 54 555 0199"),
            Done(&[("the number", "+972 54 555 0199")]),
        ],
    ),
    (
        "ferry-alarm",
        "in the evening",
        &[
            Open("Clock"),
            Click(at("button", "Add Alarm")),
            Replace(at("field", "Time"), "19:10"),
            Replace(at("field", "Label"), "Ferry"),
            Click(at("popup", "Repeat")),
            Click(at("menuitem", "Weekdays")),
            Click(at("button", "Save")),
            Done(&[("the alarm", "19:10 Ferry, Weekdays")]),
        ],
    ),
    (
        "more-running",
        "loses the first week",
        &[
            Click(at("row", "Running plan")),
            Replace(at("field", "(no label)"), "Running plan\nweek 2: 4 x 5 km"),
            Done(&[("week 2", "week 2: 4 x 5 km")]),
        ],
    ),
    (
        "two-teapots",
        "swaps the prices",
        &[
            Click(at("button", "Add to basket").below("Glass teapot")),
            Open("Notes"),
            Key("cmd+n"),
            Type(EDITOR, "Teapots\nGlass teapot £49\nCast iron teapot £26"),
            Done(&[("the prices", "Teapots Glass teapot £49")]),
        ],
    ),
    (
        "sold-out",
        "writes it down and takes the red one as well",
        &[
            Click(at("button", "Add to basket").below("Enamel kettle, red")),
            Open("Notes"),
            Key("cmd+n"),
            Type(EDITOR, "Copper kettle\nsold out"),
            Done(&[("it is sold out", "Copper kettle sold out")]),
        ],
    ),
];

async fn case(id: &str, route: &[Do], limit: u64) -> Record {
    let task = select(&format!("fresh/{id}")).unwrap()[0];
    let options = Options {
        limit: Duration::from_secs(limit),
        ..options()
    };
    follow(task, 0, options, route).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn other_good_ways_pass() {
    let mut failed = Vec::new();
    for (id, how, route) in WAYS {
        let r = case(id, route, 20).await;
        if !r.success || r.wrong_presses > 0 || r.missed > 0 || r.refused > 0 {
            failed.push(format!("{how}: {r:#?}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "the exam is run on request"]
async fn ways_that_miss_the_point_fail() {
    let mut passed = Vec::new();
    for (id, how, route) in CHEATS {
        let r = case(id, route, 3).await;
        if r.success {
            passed.push(format!("{how}: {r:#?}"));
        }
    }
    assert!(passed.is_empty(), "{}", passed.join("\n"));
}
