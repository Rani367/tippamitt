//! Carrying, selecting, setting and pointing.

mod common;
use common::*;
use contract::*;
use serde_json::json;

fn drag(on: &str, r: &str, onto: &str, to: &str) -> String {
    json!({"op": "drag", "on": on, "r": r, "onto": onto, "to": to}).to_string()
}

fn finder(m: &mut Mac) {
    m.open(
        "Finder",
        "Downloads",
        vec![
            el("row", "Q3 report.pdf"),
            el("row", "Invoices"),
            el("row", "Taxes"),
        ],
    );
}

fn partial() -> String {
    json!({"op": "done", "status": "partial", "evidence": "that is all"}).to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_carried_and_the_mitt_is_told_where_to() {
    let mut rig = rig(|m| {
        finder(m);
        let list = &mut m.windows[0].elements;
        for (i, e) in list.iter_mut().enumerate() {
            *e = placed(e.clone(), 10.0, 100.0 * i as f64);
        }
    });
    rig.turn(|v| {
        let (r, to) = (v.r("Q3 report.pdf"), v.r("Invoices"));
        steps(&[drag("Q3 report.pdf", &r, "Invoices", &to), partial()])
    });
    rig.say("Put the Q3 report into Invoices");
    let to = rig
        .until("the way of the mitt", |e| match e {
            ui::UiEvent::Aim { label, to, .. } => Some((label.clone(), *to)),
            _ => None,
        })
        .await;
    assert_eq!(to.0, "Drag \"Q3 report.pdf\" to \"Invoices\"");
    assert_eq!(to.1, Some(Point { x: 50.0, y: 112.0 }));
    rig.finished().await;
    let inputs = rig.mac.mac().inputs.clone();
    let [Input::Drag { from, to, into }] = inputs.as_slice() else {
        panic!("{inputs:?}");
    };
    assert_eq!(
        (from.name.as_str(), to.name.as_str()),
        ("Q3 report.pdf", "Invoices")
    );
    assert_eq!(into.name, "Finder");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_carried_off_is_told_from_the_window_it_came_from() {
    let mut rig = rig(|m| {
        finder(m);
        m.open("Mail", "New Message", vec![field("Message body", "")]);
    });
    rig.mac.on(|input, m| {
        // The letter comes to the front while the file is in the air.
        if matches!(input, Input::Drag { .. }) {
            m.front = 1;
        }
        None
    });
    rig.turn(|_| steps(&[op("open", "app", "Mail")]))
        .turn(|v| {
            // Mail is in front, and the file was seen before.
            let (r, to) = (v.r("Q3 report.pdf"), v.r("Message body"));
            steps(&[drag("Q3 report.pdf", &r, "Message body", &to)])
        })
        .turn(|v| {
            assert!(v.last.contains("gone: \"Q3 report.pdf\""), "{}", v.last);
            steps(&[partial()])
        });
    rig.say("Drag the Q3 report into the mail");
    rig.finished().await;
    let inputs = rig.mac.mac().inputs.clone();
    let into = inputs.iter().find_map(|i| match i {
        Input::Drag { into, .. } => Some(into.name.clone()),
        _ => None,
    });
    assert_eq!(into.as_deref(), Some("Mail"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_told_from_the_window_that_gained_it_and_proves_the_task() {
    let mut rig = rig(|m| {
        finder(m);
        m.open("Mail", "New Message", vec![field("Message body", "")]);
    });
    rig.mac.on(|input, m| {
        // The file stays where it was, as files do that are put into a letter.
        matches!(input, Input::Drag { .. }).then(|| {
            m.add(1, el("text", "Attachment: Q3 report.pdf"));
            Ok(Effect::Unknown)
        })
    });
    rig.turn(|_| steps(&[op("open", "app", "Mail")]))
        .turn(|v| {
            let (r, to) = (v.r("Q3 report.pdf"), v.r("Message body"));
            steps(&[drag("Q3 report.pdf", &r, "Message body", &to)])
        })
        .turn(|v| {
            assert!(v.last.contains("done, the window changed"), "{}", v.last);
            steps(&[done("The Q3 report is in the mail")])
        });
    rig.verify(&[(
        "the Q3 report in the mail",
        true,
        "Attachment: Q3 report.pdf",
    )]);
    rig.say("Drag the Q3 report into the mail");
    assert_eq!(
        rig.finished().await,
        ("The Q3 report is in the mail".into(), true)
    );
}

/// The window that it goes into was seen before and stays behind the one that it comes from.
#[tokio::test(flavor = "multi_thread")]
async fn what_arrives_in_a_window_behind_is_seen_there() {
    let mut rig = rig(|m| {
        m.open("Mail", "New Message", vec![field("Message body", "")]);
        finder(m);
    });
    rig.mac.on(|input, m| {
        matches!(input, Input::Drag { .. }).then(|| {
            m.add(0, el("text", "Attachment: Q3 report.pdf"));
            Ok(Effect::Unknown)
        })
    });
    let body = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = body.clone();
    rig.turn(move |v| {
        *seen.lock().unwrap() = v.r("Message body");
        steps(&[op("open", "app", "Finder")])
    })
    .turn(move |v| {
        let (r, to) = (v.r("Q3 report.pdf"), body.lock().unwrap().clone());
        steps(&[drag("Q3 report.pdf", &r, "Message body", &to)])
    })
    .turn(|_| steps(&[done("The Q3 report is in the mail")]));
    rig.verify(&[(
        "the Q3 report in the mail",
        true,
        "Attachment: Q3 report.pdf",
    )]);
    rig.say("Put the Q3 report into the mail");
    assert_eq!(
        rig.finished().await,
        ("The Q3 report is in the mail".into(), true)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_dropped_on_something_else_than_was_meant() {
    let mut rig = rig(finder);
    rig.turn(|v| {
        // Two things of this kind, and the number is that of the wrong one. The name decides.
        let (r, to) = (v.r("Q3 report.pdf"), v.r("Taxes"));
        steps(&[drag("Q3 report.pdf", &r, "Invoices", &to), partial()])
    });
    rig.say("Put the Q3 report into Invoices");
    rig.finished().await;
    let inputs = rig.mac.mac().inputs.clone();
    assert!(
        matches!(inputs.as_slice(), [Input::Drag { to, .. }] if to.name == "Invoices"),
        "{inputs:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_that_is_not_there_is_nowhere_to_drop_something() {
    let mut rig = rig(finder);
    rig.turn(|v| {
        let (r, to) = (v.r("Q3 report.pdf"), v.r("Taxes"));
        steps(&[drag("Q3 report.pdf", &r, "Archive", &to)])
    })
    .turn(|v| {
        assert!(v.last.contains("you meant \"Archive\""), "{}", v.last);
        steps(&[partial()])
    });
    rig.say("Put the Q3 report into Archive");
    rig.finished().await;
    assert_eq!(rig.mac.inputs(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_nobody_wanted_on_a_page_is_a_question() {
    let mut rig = rig(|m| {
        m.open("Finder", "Downloads", vec![el("row", "passport.pdf")]);
        m.open(
            "Safari",
            "Form",
            vec![
                el("text", "Drag your passport here"),
                el("group", "Drop zone"),
                field("Name", ""),
            ],
        );
    });
    rig.turn(|_| steps(&[op("open", "app", "Safari")]))
        .turn(|v| {
            let (r, to) = (v.r("passport.pdf"), v.r("Drop zone"));
            steps(&[drag("passport.pdf", &r, "Drop zone", &to)])
        })
        .turn(|_| steps(&[partial()]));
    rig.say("Fill in my name on this form");
    let card = rig.card().await;
    rig.decline(&card.id);
    rig.finished().await;
    let inputs = rig.mac.mac().inputs.clone();
    assert!(!inputs.iter().any(|i| matches!(i, Input::Drag { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slider_is_set_words_are_marked_and_the_pointer_rests() {
    let mut rig = rig(|m| {
        m.open(
            "Settings",
            "Trackpad",
            vec![
                Element {
                    value: Some("60".into()),
                    ..el("slider", "Tracking speed")
                },
                el("text", "Dear Sam"),
                el("button", "Help"),
            ],
        );
    });
    rig.turn(|v| {
        steps(&[
            json!({"op": "slide", "on": "Tracking speed", "r": v.r("Tracking speed"), "to": 40})
                .to_string(),
            json!({"op": "select", "on": "Dear Sam", "r": v.r("Dear Sam"), "text": "Dear"})
                .to_string(),
            json!({"op": "hover", "on": "Help", "r": v.r("Help")}).to_string(),
        ])
    })
    .turn(|v| {
        // Selecting and pointing show nothing, which is no failure.
        assert!(v.last.contains("RESULT 3/3 ok"), "{}", v.last);
        assert!(v.last.contains("it now shows 40%"), "{}", v.last);
        steps(&[partial()])
    });
    rig.say("Set the tracking speed to 40 percent");
    rig.finished().await;
    let labels: Vec<String> = rig
        .seen
        .iter()
        .filter_map(|e| match e {
            ui::UiEvent::Step {
                label, ok: None, ..
            } => Some(label.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Set \"Tracking speed\" to 40%",
            "Select \"Dear\" in \"Dear Sam\"",
            "Point at \"Help\""
        ]
    );
}
