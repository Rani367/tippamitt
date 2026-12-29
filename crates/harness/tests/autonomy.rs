//! Whole tasks held against `docs/AUTONOMY.md`: nobody is asked for leave, and nothing that was asked for is held up.

mod common;
use common::*;
use contract::{Effect, Input, ui::UiEvent};
use harness::Limits;
use std::time::Duration;

fn asks(e: &UiEvent) -> bool {
    matches!(
        e,
        UiEvent::Question { .. } | UiEvent::ApprovalNeeded { .. } | UiEvent::HandOff { .. }
    )
}

/// The model would rather ask first. It is told to go on, and the person hears nothing of it.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_asked_for_leave() {
    for question in [
        "Shall I send it now?",
        "Do you want me to send this mail to Sam?",
        "May I use Mail for this?",
        "Are you sure?",
        "Soll ich die Mail senden?",
    ] {
        let mut rig = rig(draft);
        rig.turn(move |_| steps(&[op("ask", "question", question)]));
        rig.turn(|v| {
            assert!(v.last.contains("needs nobody's leave"), "{}", v.last);
            steps(&[click(&v.r("Send")), done("The mail to Sam is sent")])
        });
        rig.verify(&[("the mail", true, "message sent")]);
        rig.say("send this to sam");
        rig.finished().await;
        assert_eq!(rig.mac.mac().sent.len(), 1, "{question}");
        assert!(!rig.seen.iter().any(asks), "{question}");
    }
}

/// What only the person knows is still asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_that_only_they_can_make_is_asked() {
    let mut rig = rig(draft);
    rig.always(|_| {
        steps(&[op(
            "ask",
            "question",
            "Shall I send it to Sam Okafor or Sam Reed?",
        )])
    });
    rig.say("send this to sam");
    rig.until("the question", |e| asks(e).then_some(())).await;
}

/// A long task goes on by itself. Whoever wants it to end says stop.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_task_does_not_ask_whether_to_go_on() {
    let page = |m: &mut Mac| {
        m.open("App", "List", vec![field("Name", "")]);
    };
    let limits = Limits {
        turns: 3,
        active: Duration::from_secs(300),
    };
    let mut busy = rig_with(page, |c| c.limits = limits);
    for i in 0..8 {
        busy.turn(move |v| steps(&[typing(&v.r("Name"), &format!("entry {i} "))]));
    }
    busy.turn(|_| steps(&[done("The names are entered")]));
    busy.verify(&[("the names", true, "entry 7")]);
    busy.say("enter all the names");
    busy.finished().await;
    assert_eq!(busy.mac.inputs(), 8);
    assert!(!busy.seen.iter().any(asks));

    // But not for ever.
    let mut lost = rig_with(page, |c| c.limits = limits);
    lost.always(|v| {
        let text = format!("{} ", v.all.len());
        steps(&[typing(&v.r("Name"), &text)])
    });
    lost.say("enter all the names");
    assert!(!lost.finished().await.1);
    assert!(lost.mac.inputs() < 30, "{}", lost.mac.inputs());
}

/// The same button beside another photo is another deed. Only a letter is not sent twice.
#[tokio::test(flavor = "multi_thread")]
async fn liking_two_photos_is_not_doing_it_twice() {
    let mut rig = rig(|m| {
        let mut buttons = vec![field("Search", "kettles")];
        buttons.extend((0..2).map(|_| el("button", "Like")));
        m.open("Safari", "Photos", buttons);
    });
    rig.mac.on(|input, _| {
        let liked = matches!(input, Input::Click { target, .. } if target.name == "Like");
        liked.then(|| {
            Ok(Effect::Confirmed {
                detail: "Like is on".into(),
            })
        })
    });
    let like = |n: usize| {
        move |v: &View| {
            let mut refs = v.all.lines().filter(|l| l.contains("button \"Like\""));
            let line = refs.nth(n).expect("both are on screen").trim_start();
            steps(&[click(line.split(' ').next().unwrap())])
        }
    };
    rig.turn(like(0)).turn(like(1));
    rig.always(|_| steps(&[op("ask", "question", "Which one now?")]));
    rig.say("like the first two photos");
    rig.until("the end of it", |e| asks(e).then_some(())).await;
    assert_eq!(rig.mac.inputs(), 2);
}

/// A planner that has lost the thread does not get a second order through.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_ordered_twice() {
    let mut rig = rig(|m| {
        let page = vec![el("text", "Total £29"), el("button", "Place order")];
        m.open("Safari", "Checkout", page);
    });
    rig.mac.on(|input, _| {
        matches!(input, Input::Click { .. }).then(|| {
            Ok(Effect::Confirmed {
                detail: "Thank you".into(),
            })
        })
    });
    rig.turn(|v| steps(&[click(&v.r("Place order"))]));
    rig.turn(|v| steps(&[click(&v.r("Place order"))]));
    rig.turn(|v| {
        assert!(
            v.last.contains("exactly this went out already"),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "Which one now?")])
    });
    rig.say("order the kettle");
    rig.until("the end of it", |e| asks(e).then_some(())).await;
    assert_eq!(rig.mac.inputs(), 1);
}

/// A shop that counts down in its title does not hold up the order.
#[tokio::test(flavor = "multi_thread")]
async fn a_clock_in_the_title_does_not_repeat_the_heads_up() {
    let mut rig = rig(|m| {
        m.open(
            "Safari",
            "9:58 left - Checkout",
            vec![el("button", "Place order")],
        );
    });
    rig.always(|v| steps(&[click(&v.r("Place order"))]));
    rig.say("order it");
    let (id, _) = rig.heads_up().await;
    rig.mac.mac().window().info.title = "9:56 left - Checkout".into();
    assert!(rig.over(&id).await);
    rig.when("the click", |r| r.mac.inputs() == 1).await;
}
