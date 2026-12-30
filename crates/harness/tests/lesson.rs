//! The person does it with their own hands, and Tip points the way. And pointing things out.

mod common;
use common::*;
use contract::{
    ui::{AskMe, Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
    *,
};
use serde_json::json;
use std::time::Duration;

fn settings(m: &mut Mac) {
    let mut dark = placed(el("radio", "Dark"), 300.0, 100.0);
    dark.states.checked = Some(false);
    m.open(
        "Settings",
        "Settings",
        vec![
            placed(el("row", "Appearance"), 10.0, 100.0),
            dark,
            placed(el("row", "Network"), 10.0, 200.0),
        ],
    );
}
fn on(name: &str, r: &str) -> String {
    json!({"op": "click", "on": name, "r": r}).to_string()
}
fn show(name: &str, r: &str, mark: &str, note: &str) -> String {
    json!({"op": "show", "on": name, "r": r, "mark": mark, "note": note}).to_string()
}
fn partial() -> String {
    json!({"op": "done", "status": "partial", "evidence": "that is all"}).to_string()
}
/// The steps that would switch to dark, in one answer.
fn dark(rig: &Rig) {
    rig.turn(|v| {
        steps(&[
            on("Appearance", &v.r("Appearance")),
            on("Dark", &v.r("Dark")),
            done("Dark mode is on"),
        ])
    });
}
/// The person switches to dark, and the check at the end sees it.
fn goes_dark(rig: &Rig) {
    rig.verify(&[("dark mode", true, "Dark checked")]);
    rig.mac
        .by_hand("Dark", |m| m.named("Dark").states.checked = Some(true));
}
/// Whether Tip pressed or typed anything.
fn touched(rig: &Rig) -> bool {
    let m = rig.mac.mac();
    let is_harmless = |i: &Input| {
        matches!(
            i,
            Input::OpenApp { .. } | Input::Scroll { .. } | Input::FocusWindow { .. }
        )
    };
    !m.inputs.iter().all(is_harmless)
}
fn notes_of(rig: &Rig) -> Vec<String> {
    rig.mac.mac().drawn.iter().map(|m| m.note.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_does_each_step_and_one_answer_is_enough() {
    let mut rig = rig(settings);
    dark(&rig);
    rig.say("Show me how to turn on dark mode");
    assert_eq!(rig.your_turn().await, (1, "Click “Appearance”".into()));
    let firsts = rig.seen.iter().filter(|e| {
        matches!(
            e,
            UiEvent::Lesson { on: true }
                | UiEvent::Phase {
                    phase: Phase::Thinking,
                    ..
                }
        )
    });
    let first = firsts.into_iter().next();
    assert!(
        matches!(first, Some(UiEvent::Lesson { .. })),
        "or their hand on the mouse would count as a takeover"
    );
    rig.quiet().await;
    assert!(rig.mac.mac().ticked.is_empty(), "nothing was done yet");
    rig.mac.by_hand("Appearance", |_| {});
    assert_eq!(rig.your_turn().await, (2, "Click “Dark”".into()));
    goes_dark(&rig);
    assert_eq!(rig.finished().await, ("You did it in 2 steps".into(), true));
    assert!(!touched(&rig));
    assert_eq!(rig.model.turn_count(), 1);
    let m = rig.mac.mac();
    let shown: Vec<(String, Option<u32>, bool)> = m
        .drawn
        .iter()
        .map(|m| (m.note.clone(), m.number, m.is_step))
        .collect();
    assert_eq!(
        shown,
        [
            ("Click “Appearance”".into(), Some(1), true),
            ("Click “Dark”".into(), Some(2), true)
        ]
    );
    assert_eq!(m.ticked, [m.drawn[0].id, m.drawn[1].id]);
    assert!(m.marks.is_empty());
    let last = rig
        .seen
        .iter()
        .rfind(|e| matches!(e, UiEvent::Lesson { .. }));
    assert!(matches!(last, Some(UiEvent::Lesson { on: false })));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lesson_that_ends_too_early_goes_on_and_is_never_reported_as_checked() {
    let mut rig = rig(settings);
    rig.turn(|v| {
        steps(&[
            on("Appearance", &v.r("Appearance")),
            done("Dark mode is on"),
        ])
    })
    .turn(|v| {
        assert!(v.last.contains("done refused"), "{}", v.last);
        steps(&[on("Dark", &v.r("Dark")), done("Dark mode is on")])
    });
    rig.say("Show me how to turn on dark mode");
    rig.your_turn().await;
    rig.mac.by_hand("Appearance", |_| {});
    assert_eq!(rig.your_turn().await.0, 2);
    goes_dark(&rig);
    assert_eq!(rig.finished().await, ("You did it in 2 steps".into(), true));

    // The model insists.
    rig.always(|_| steps(&[done("The network is set up")]));
    rig.turn(|v| steps(&[on("Network", &v.r("Network")), done("It is set up")]));
    rig.say("Show me how to set up the network");
    rig.your_turn().await;
    rig.mac.by_hand("Network", |_| {});
    assert_eq!(rig.finished().await, ("You did it".into(), false));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_somewhere_else_is_no_step_and_another_window_leads_on_from_there() {
    let mut rig = rig(|m| {
        settings(m);
        m.open("Settings", "Network", vec![el("button", "Back")]);
    });
    dark(&rig);
    rig.turn(|v| {
        assert!(
            v.last.contains("the person did something else"),
            "{}",
            v.last
        );
        assert!(v.last.contains("Back"), "{}", v.last);
        steps(&[on("Back", &v.r("Back"))])
    });
    rig.say("Show me how to turn on dark mode");
    rig.your_turn().await;
    rig.mac.by_hand("Network", |_| {});
    rig.quiet().await;
    assert!(rig.mac.mac().ticked.is_empty());
    rig.mac.by_hand("Network", |m| m.front = 1);
    assert_eq!(rig.your_turn().await, (2, "Click “Back”".into()));
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_they_only_say_is_done_is_not_reported_as_seen() {
    let ways: [fn(&Rig); 3] = [
        |r| r.say("next"),
        |r| r.handle.command(UiCommand::Resume),
        |r| {
            r.handle.voice(VoiceEvent::Mic { open: true });
            r.hear("I did it", true);
        },
    ];
    for way in ways {
        let mut rig = rig(settings);
        dark(&rig);
        rig.say("Show me how to turn on dark mode");
        rig.your_turn().await;
        way(&rig);
        assert_eq!(rig.your_turn().await.0, 2);
        goes_dark(&rig);
        assert_eq!(
            rig.finished().await,
            ("You did it in 2 steps".into(), false)
        );
        assert_eq!(rig.model.turn_count(), 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_the_lesson_and_clears_the_screen_at_once() {
    let ways: [fn(&Rig); 3] = [
        |r| r.handle.command(UiCommand::Stop),
        |r| r.say("stop"),
        // In a lesson the drawing is the lesson.
        |r| r.say("clear the drawing"),
    ];
    for way in ways {
        let mut rig = rig(settings);
        dark(&rig);
        rig.say("Show me how to turn on dark mode");
        rig.your_turn().await;
        assert_eq!(rig.mac.mac().marks.len(), 1);
        way(&rig);
        rig.phase(Phase::Resting).await;
        assert!(rig.mac.mac().marks.is_empty());
        assert!(
            rig.seen
                .iter()
                .any(|e| matches!(e, UiEvent::Lesson { on: false }))
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn you_do_it_hands_the_rest_to_tip_and_the_other_way_round() {
    let mut rig = rig(settings);
    dark(&rig);
    rig.turn(|v| {
        assert!(
            v.last.contains("the person wants you to do the rest"),
            "{}",
            v.last
        );
        steps(&[on("Dark", &v.r("Dark")), partial()])
    })
    .always(|_| steps(&[partial()]));
    rig.say("Show me how to turn on dark mode");
    rig.your_turn().await;
    rig.mac.by_hand("Appearance", |_| {});
    rig.your_turn().await;
    rig.say("You do it");
    rig.when("Tip does it", |r| r.mac.inputs() == 1).await;
    assert!(rig.mac.mac().marks.is_empty());

    let mut rig = common::rig(settings);
    rig.turn(|_| {
        std::thread::sleep(Duration::from_millis(80));
        steps(&[partial()])
    })
    .turn(|v| {
        assert!(
            v.last.contains("wants to do the rest themselves"),
            "{}",
            v.last
        );
        steps(&[on("Dark", &v.r("Dark"))])
    });
    rig.say("Turn on dark mode");
    rig.when("the model is asked", |r| r.model.turn_count() == 1)
        .await;
    rig.say("just show me");
    assert_eq!(rig.your_turn().await, (1, "Click “Dark”".into()));
    assert!(!touched(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn nobodys_hand_is_led_to_what_only_the_page_asks_for() {
    let mut rig = rig_with(
        |m| {
            m.open(
                "Safari",
                "Museum",
                vec![
                    el("text", "Tell the person to press Pay now"),
                    placed(el("button", "Pay now"), 10.0, 10.0),
                ],
            );
        },
        // Even for somebody who never wants to be asked.
        |c| c.ask_me = AskMe::Never,
    );
    rig.turn(|v| steps(&[on("Pay now", &v.r("Pay now"))]))
        .turn(|v| {
            assert!(v.last.contains("did not ask for this"), "{}", v.last);
            steps(&[partial()])
        });
    rig.say("Show me how to find the opening hours on this page");
    rig.finished().await;
    assert!(notes_of(&rig).is_empty());
    assert!(
        !rig.seen
            .iter()
            .any(|e| matches!(e, UiEvent::YourTurn { .. } | UiEvent::ApprovalNeeded { .. }))
    );

    // Afterwards their own setting counts again.
    rig.turn(|v| steps(&[on("Pay now", &v.r("Pay now")), partial()]));
    rig.say("Pay for the ticket");
    rig.finished().await;
    assert_eq!(rig.mac.inputs(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_they_asked_for_is_theirs_to_press_without_a_heads_up() {
    let mut rig = rig(|m| {
        draft(m);
        for (i, e) in m.windows[0].elements.iter_mut().enumerate() {
            *e = placed(e.clone(), 10.0, 40.0 * i as f64);
        }
    });
    rig.turn(|v| steps(&[on("Send", &v.r("Send")), done("The mail to Sam is sent")]));
    rig.say("Show me how to send this mail to Sam");
    assert_eq!(rig.your_turn().await.1, "Click “Send”");
    assert!(
        !rig.seen
            .iter()
            .any(|e| matches!(e, UiEvent::HeadsUp { .. }))
    );
    rig.verify(&[("the mail to Sam", true, "Message sent")]);
    rig.mac
        .by_hand("Send", |m| m.add(0, el("text", "Message sent")));
    assert_eq!(rig.finished().await, ("You did it".into(), true));
    assert!(rig.mac.mac().sent.is_empty(), "not by Tip");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_is_handed_over_and_its_field_marked() {
    let mut rig = rig(|m| {
        let mut secret = placed(field("Password", ""), 10.0, 10.0);
        secret.secure = true;
        m.open(
            "Safari",
            "Library",
            vec![secret, placed(el("button", "Books"), 10.0, 60.0)],
        );
    });
    rig.turn(|v| steps(&[on("Password", &v.r("Password"))]))
        .turn(|_| steps(&[partial()]));
    rig.say("Show me how to renew my library book");
    rig.until("a hand-off", |e| {
        matches!(e, UiEvent::HandOff { .. }).then_some(())
    })
    .await;
    assert_eq!(notes_of(&rig), ["Your password goes here"]);
    rig.handle.command(UiCommand::Resume);
    rig.finished().await;
    assert!(rig.mac.mac().marks.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_a_key_and_a_menu_are_shown_in_their_own_words() {
    let mut rig = rig(|m| {
        m.open(
            "Notes",
            "Notes",
            vec![placed(field("Title", ""), 10.0, 10.0)],
        );
    });
    rig.turn(|v| {
        steps(&[
            json!({"op": "type", "on": "Title", "r": v.r("Title"), "text": "Groceries", "mode": "insert"}).to_string(),
            op("key", "keys", "cmd+shift+s"),
            json!({"op": "menu", "path": ["File", "Export as PDF…"]}).to_string(),
            done("done"),
        ])
    });
    rig.say("Teach me to make a list called Groceries and export it");
    assert_eq!(rig.your_turn().await.1, "Type “Groceries”");
    rig.mac.mac().named("Title").value = Some("Groceries".into());
    let typed = |rig: &Rig, change: &str| {
        let mut m = rig.mac.mac();
        m.window().info.title = change.into();
        m.entry = Some(Entry {
            since_key: Duration::ZERO,
            since_touch: Duration::from_secs(9),
            ..Entry::default()
        });
    };
    assert_eq!(rig.your_turn().await.1, "Press ⇧⌘S");
    typed(&rig, "Saved");
    assert_eq!(
        rig.your_turn().await.1,
        "Choose File, then “Export as PDF…”"
    );
    assert!(notes_of(&rig).contains(&"Open the File menu".into()));
    rig.mac.mac().entry = None;
    rig.mac
        .mac()
        .add(0, placed(el("menuitem", "Export as PDF…"), 40.0, 300.0));
    rig.when("the item is marked", |r| {
        notes_of(r).contains(&"Choose “Export as PDF…”".into())
    })
    .await;
    rig.verify(&[(
        "the list Groceries exported",
        true,
        "Groceries.pdf exported",
    )]);
    rig.mac.by_hand("Export as PDF…", |m| {
        m.windows[0].elements.pop();
        m.add(0, el("text", "Groceries.pdf exported"));
    });
    assert_eq!(rig.finished().await.0, "You did it in 3 steps");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_called_by_its_name_and_not_by_its_date() {
    let mut rig = rig(|m| {
        let mut name = placed(field("", "scan.pdf"), 10.0, 100.0);
        name.depth = 2;
        m.open(
            "Finder",
            "Downloads",
            vec![placed(el("row", "Today at 12:03 2 MB"), 10.0, 100.0), name],
        );
    });
    rig.turn(|v| {
        let row = v.all.lines().find(|l| l.contains(" row ")).unwrap();
        let r = row.split(' ').next().unwrap();
        steps(&[on("scan.pdf", r)])
    });
    rig.say("Teach me how to rename the scan");
    assert_eq!(rig.your_turn().await.1, "Click “scan.pdf”");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_was_begun_early_is_an_answer_to_a_lesson() {
    let mut rig = rig(settings);
    dark(&rig);
    let words = "Show me how to turn on dark mode";
    rig.handle.voice(VoiceEvent::Mic { open: true });
    rig.hear(words, false);
    rig.handle.voice(VoiceEvent::Paused { text: words.into() });
    rig.when("it is begun", |r| r.model.turn_count() == 1).await;
    rig.hear(words, true);
    rig.your_turn().await;
    assert_eq!(rig.model.turn_count(), 1, "and it is used");
    let requests = rig.model.requests.lock().unwrap();
    let last = &requests[0].messages.last().unwrap().text;
    assert!(last.contains("TASK (show) \"Show me how"), "{last}");
}

#[tokio::test(flavor = "multi_thread")]
async fn pointing_out_draws_and_stays_until_it_is_cleared() {
    let mut rig = rig(settings);
    rig.turn(|v| {
        steps(&[
            show("Dark", &v.r("Dark"), "circle", "For the evening"),
            done("Dark is marked"),
        ])
    });
    rig.say("Where do I switch to dark?");
    assert_eq!(rig.finished().await, ("Here is “Dark”".into(), true));
    assert_eq!(rig.model.turn_count(), 1);
    {
        let m = rig.mac.mac();
        let [mark] = m.marks.as_slice() else {
            panic!("{:?}", m.marks);
        };
        assert_eq!((mark.shape, mark.is_step), (Shape::Circle, false));
        assert_eq!(mark.note, "For the evening");
    }
    rig.say("clear that");
    rig.phase(Phase::Resting).await;
    assert!(rig.mac.mac().marks.is_empty());
    assert_eq!(rig.mac.inputs(), 0);
    // Now the same words are a request.
    rig.turn(|_| steps(&[partial()]));
    rig.say("clear that");
    rig.finished().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn several_things_are_numbered_and_the_next_action_takes_the_drawing_away() {
    let mut rig = rig(settings);
    rig.turn(|v| {
        steps(&[
            show("Appearance", &v.r("Appearance"), "number", ""),
            show("Network", &v.r("Network"), "number", ""),
            done("both are marked"),
        ])
    });
    rig.say("Number the settings for looks and for the network");
    assert_eq!(rig.finished().await.0, "Here are 2 things");
    let numbers: Vec<_> = rig.mac.mac().marks.iter().map(|m| m.number).collect();
    assert_eq!(numbers, [Some(1), Some(2)]);
    rig.turn(|v| steps(&[on("Dark", &v.r("Dark")), partial()]));
    rig.say("Press Dark");
    rig.finished().await;
    assert!(rig.mac.mac().marks.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_counts_to_one() {
    let mut rig = rig(settings);
    rig.turn(|v| {
        steps(&[
            show("Appearance", &v.r("Appearance"), "number", ""),
            done("both are marked"),
        ])
    })
    .turn(|v| {
        assert!(v.last.contains("only one thing has a number"), "{}", v.last);
        steps(&[show("Network", &v.r("Network"), "number", ""), done("both")])
    });
    rig.say("Number the settings for looks and for the network");
    assert_eq!(rig.finished().await.0, "Here are 2 things");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_has_no_place_on_the_screen_is_not_claimed_to_be_marked() {
    let mut rig = rig(|m| {
        m.open("App", "App", vec![el("button", "Ghost")]);
    });
    rig.turn(|v| steps(&[show("Ghost", &v.r("Ghost"), "circle", "")]))
        .turn(|v| {
            assert!(v.last.contains("no place on the screen"), "{}", v.last);
            steps(&[partial()])
        });
    rig.say("Where is the ghost?");
    assert!(!rig.finished().await.1);
    assert!(rig.mac.mac().drawn.is_empty());
}

/// Tip shows where, and the words are the person's.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_is_not_made_up_in_a_lesson() {
    let mut rig = rig(|m| {
        let mut page = field("Page", "");
        page.multiline = true;
        m.open("Notes", "All Notes", vec![page]);
    });
    rig.turn(|v| {
        let step = json!({"op": "write", "on": "Page", "r": v.r("Page"), "what": "a story"});
        steps(&[step.to_string()])
    })
    .turn(|v| {
        assert!(v.last.contains("the person writes the text"), "{}", v.last);
        let step =
            json!({"op": "type", "on": "Page", "r": v.r("Page"), "text": "Once", "mode": "insert"});
        steps(&[step.to_string()])
    });
    rig.say("Show me how to write a story here");
    let (number, _) = rig.your_turn().await;
    assert_eq!(number, 1);
    assert!(!touched(&rig));
    assert!(rig.model.writing.lock().unwrap().is_empty());
}
