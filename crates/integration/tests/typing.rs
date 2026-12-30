//! Somebody types and never speaks. The microphone of these tests counts how often it is opened, and that is never.

mod rig;
#[allow(dead_code)]
mod stage;

use contract::{Effect, Rect, ui::*};
use rig::{
    mac::{click, done, el, field, note, op, steps, typing},
    speak, wait,
};
use sound::Cue;
use stage::{EARS, Stage, r};
use std::time::Duration;
use tippamitt_shell::{
    backend::Backend,
    settings::Settings,
    types::{ModelState, PermissionState},
};

fn submit(text: &str) -> UiCommand {
    UiCommand::Submit { text: text.into() }
}
fn is_phase(wanted: Phase) -> impl Fn(&UiEvent) -> bool {
    move |e| matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted)
}
fn is_question(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Question { .. })
}

/// Everything else is what most people have, also what only concerns speaking.
fn types() -> Settings {
    Settings {
        typing_only: true,
        ..Settings::default()
    }
}
fn speaks() -> Settings {
    Settings::default()
}

fn opened(stage: &Stage) -> usize {
    stage.person.lock().unwrap().opened
}

/// Clicks on and on, slowly enough that he does not find himself going in circles before a test is over.
async fn busy(settings: Settings) -> Stage {
    let mut stage = Stage::slowly(
        Duration::from_millis(150),
        |m| {
            let mut next = el("button", "Next");
            next.frame = Some(Rect {
                x: 100.0,
                y: 100.0,
                w: 80.0,
                h: 30.0,
            });
            m.open("Notes", "Shopping list", vec![next]);
        },
        settings,
    );
    // Something comes of every press, so that he never has a reason to stop by himself.
    stage.mac.on(|_, m| {
        m.window().info.title.push('.');
        Some(Ok(Effect::Confirmed {
            detail: "the window changed".into(),
        }))
    });
    stage.always(|all| steps(&[click(&r(all, "Next"))]));
    stage.send(submit("go through the list"));
    stage
        .until("the first step", |e| matches!(e, UiEvent::Landed { .. }))
        .await;
    stage
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shortcut_waits_for_a_typed_request_for_as_long_as_it_takes() {
    let mut stage = Stage::new(note, types());
    stage.turn(|all| {
        assert!(all.contains("TASK \"Write hello in the note\""), "{all}");
        steps(&[typing(&r(all, "Note"), "hello")])
    });
    stage.turn(|_| steps(&[op("ask", "question", "Anything else?")]));
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    // Longer than somebody who speaks may be silent in the middle of a task.
    wait(1_500).await;
    assert_eq!(stage.phase(), Phase::Listening);
    stage.send(submit("Write hello in the note"));
    let events = stage.until("the question", is_question).await;
    assert_eq!(stage.mac.inputs(), 1);
    let is_open = |e: &UiEvent| matches!(e, UiEvent::Microphone { .. });
    assert!(!events.iter().any(is_open), "{events:#?}");
    // Hands-free is on, and the question opens nothing.
    wait(500).await;
    let UiEvent::Question { id, .. } = events.last().unwrap() else {
        unreachable!()
    };
    stage.turn(|all| {
        assert!(all.contains("no, thank you"), "{all}");
        steps(&[op("ask", "question", "Really?")])
    });
    stage.send(UiCommand::Answer {
        id: id.clone(),
        text: "no, thank you".into(),
    });
    stage.until("the next question", is_question).await;
    assert_eq!(opened(&stage), 0);
    let calls = [Cue::Listening, Cue::Waking, Cue::Sleeping];
    assert!(!stage.heard().iter().any(|c| calls.contains(c)));
}

/// Somebody who thinks about their words for a while should not lose Tip in the middle of the sentence.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_field_holds_the_engine_and_an_empty_one_that_closes_lets_it_go() {
    let patience = Duration::from_millis(400);
    let mut stage = Stage::resting_after(patience, &serde_json::json!([]), note, types());
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    wait(1_500).await;
    assert_eq!(stage.engines.running(), 1, "somebody is writing");
    stage.send(UiCommand::StopListening);
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
    assert_eq!((stage.engines.started(), opened(&stage)), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_opens_the_microphone_whatever_is_pressed() {
    let mut stage = Stage::new(note, types());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    // Holding it, a second press, and a button of the page.
    stage.press();
    stage.hold();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.let_go();
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.send(UiCommand::StartListening);
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;

    // The tour. It shows that the shortcut has arrived, and nothing else.
    stage.send(UiCommand::Practice { on: true });
    stage.press();
    let shown = |on: bool| move |e: &UiEvent| matches!(e, UiEvent::Practice { listening, .. } if *listening == on);
    stage.until("the shortcut", shown(true)).await;
    stage.until("its end", shown(false)).await;
    stage.hold();
    stage.let_go();
    stage.send(UiCommand::Practice { on: false });

    // During work, during a question, and trying something again.
    stage.send(submit("change it"));
    stage.until("the question", is_question).await;
    stage.press();
    stage.hold();
    stage.let_go();
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.send(UiCommand::Resume);
    stage.until("the question again", is_question).await;
    wait(300).await;
    assert!(!stage.heard().contains(&Cue::Sleeping));
    assert_eq!(opened(&stage), 0);
    assert!(!stage.person.lock().unwrap().is_loaded);
}

#[tokio::test(flavor = "multi_thread")]
async fn waits_lessons_and_routines_need_no_microphone_either() {
    let leave = serde_json::json!([{
        "id": "k1", "name": "Leave", "say": ["leave the meeting"], "gaps": [],
        "acts": [
            {"op": "open", "app": "test.Zoom", "name": "Zoom"},
            {"op": "click", "at": {"role": "button", "name": ["Leave"]}},
        ],
        "proofs": [], "done": ["Left the meeting"],
    }]);
    let mut stage = Stage::with_routines(
        &leave,
        |m| {
            m.open(
                "Zoom",
                "Zoom",
                vec![el("button", "Leave"), el("row", "Sound")],
            );
        },
        types(),
    );
    stage.turn(|_| {
        steps(&[
            serde_json::json!({"op": "watch", "until": "appears", "text": "Join", "then": "click"})
                .to_string(),
        ])
    });
    stage.send(submit("Click Join when it appears"));
    let is_waiting = |e: &UiEvent| matches!(e, UiEvent::Waits { items } if !items.is_empty());
    stage.until("a wait", is_waiting).await;
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.mac.change(|m| m.add(0, el("button", "Join")));
    let is_end = |e: &UiEvent| matches!(e, UiEvent::Finished { .. });
    stage.until("the result", is_end).await;
    stage.mac.on(|_, m| {
        m.window().info.title.push('.');
        Some(Ok(Effect::Confirmed {
            detail: "the window changed".into(),
        }))
    });
    stage.send(UiCommand::Run {
        routine: "k1".into(),
        values: vec![],
    });
    let is_pressed = |e: &UiEvent| matches!(e, UiEvent::Step { ok: Some(true), .. });
    stage.until("the press of the routine", is_pressed).await;
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;

    stage.always(|all| {
        let sound = r(all, "Sound");
        steps(&[
            serde_json::json!({"op": "click", "on": "Sound", "r": sound}).to_string(),
            done("it is open"),
        ])
    });
    stage.send(submit("Show me how to open the sound settings"));
    stage
        .until("their turn", |e| matches!(e, UiEvent::YourTurn { .. }))
        .await;
    // The step stays theirs when they leave the field again.
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.let_go();
    stage
        .until("their turn", |e| matches!(e, UiEvent::YourTurn { .. }))
        .await;
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    assert_eq!(opened(&stage), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn work_rests_while_somebody_writes_and_goes_on_with_an_empty_field() {
    let mut stage = busy(types()).await;
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    // Their keys are for Tip, and nobody takes over.
    assert_eq!(stage.system.watching(), 0);
    assert_eq!(stage.landed(300).await, 0);
    stage.let_go();
    stage.until("work", is_phase(Phase::Driving)).await;
    assert!(stage.landed(400).await > 0);

    // Written and taken back again.
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    for on in [true, false] {
        stage.send(UiCommand::Draft { on });
    }
    stage.let_go();
    stage.until("work", is_phase(Phase::Driving)).await;
}

/// One of the words may have been "stop".
#[tokio::test(flavor = "multi_thread")]
async fn a_task_does_not_go_on_after_words_that_were_never_sent() {
    let mut stage = busy(types()).await;
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.send(UiCommand::Draft { on: true });
    stage.let_go();
    let events = stage.until("a rest", is_phase(Phase::Yielded)).await;
    let said: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            UiEvent::Say { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        said.last(),
        Some(
            &"You wrote something and did not send it, so I stopped. Send it, or let me carry on."
        )
    );
    assert_eq!(stage.landed(300).await, 0);
    stage.send(UiCommand::Resume);
    stage.until("work", is_phase(Phase::Driving)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn typed_words_steer_the_task_in_hand() {
    let mut stage = busy(types()).await;
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.send(UiCommand::Draft { on: true });
    stage.always(|all| {
        assert!(all.contains("only the first three"), "{all}");
        steps(&[op("ask", "question", "Is that all?")])
    });
    stage.send(submit("only the first three"));
    stage.until("the question", is_question).await;
    assert_eq!(opened(&stage), 0);
    // A stop in the middle of writing is a stop.
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage
        .when("its sound", |s| s.heard().last() == Some(&Cue::Stopped))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn choosing_to_type_closes_an_open_microphone_and_drops_half_a_sentence() {
    for hands_free in [true, false] {
        let mut stage = Stage::new(
            note,
            Settings {
                hands_free,
                ..speaks()
            },
        );
        stage.always(|_| steps(&[op("ask", "question", "What now?")]));
        stage.press();
        stage.recording(true).await;
        {
            let mut person = stage.person.lock().unwrap();
            (person.words, person.speaking) = ("delete all my files", true);
        }
        stage
            .until("their words", |e| matches!(e, UiEvent::Transcript { .. }))
            .await;
        stage
            .settings(Settings {
                hands_free,
                ..types()
            })
            .await;
        stage.recording(false).await;
        stage.until("rest", is_phase(Phase::Resting)).await;
        wait(1_500).await;
        assert_eq!((stage.phase(), stage.asked()), (Phase::Resting, 0));
        assert!(!stage.person.lock().unwrap().is_loaded);

        // And at once the other way works.
        stage.person.lock().unwrap().speaking = false;
        stage.press();
        stage.until("a field", is_phase(Phase::Listening)).await;
        stage.send(submit("tell me about this note"));
        stage.until("the question", is_question).await;
        assert_eq!(opened(&stage), 1, "only while they spoke");
    }
}

/// The key goes down, and the choice falls before the microphone is open.
#[tokio::test(flavor = "multi_thread")]
async fn a_microphone_that_is_just_opening_leaves_nothing_behind() {
    let mut stage = Stage::new(note, speaks());
    stage.press();
    stage.settings(types()).await;
    stage.until("rest", is_phase(Phase::Resting)).await;
    wait(500).await;
    assert_eq!(stage.phase(), Phase::Resting);
    assert!(!stage.person.lock().unwrap().recording);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_choice_arrives_in_the_middle_of_a_task() {
    let mut stage = busy(speaks()).await;
    stage.settings(types()).await;
    assert!(stage.landed(400).await > 0, "work goes on");
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    assert_eq!(opened(&stage), 0);
    // Back again, with the field still open: it goes, and so does the pause.
    stage.settings(speaks()).await;
    stage.until("work", is_phase(Phase::Driving)).await;
    stage
        .when("the recogniser", |s| s.person.lock().unwrap().is_loaded)
        .await;
    stage.press();
    stage.recording(true).await;

    // Half a sentence about a task leaves it with the person.
    {
        let mut person = stage.person.lock().unwrap();
        (person.words, person.speaking) = ("do not press that", true);
    }
    stage
        .until("their words", |e| matches!(e, UiEvent::Transcript { committed, tentative, .. } if format!("{committed}{tentative}").contains("not")))
        .await;
    stage.settings(types()).await;
    stage.recording(false).await;
    let events = stage.until("a rest", is_phase(Phase::Yielded)).await;
    let is_told = |e: &UiEvent| matches!(e, UiEvent::Say { text } if text.contains("Write to me"));
    assert!(events.iter().any(is_told), "{events:#?}");
    let asks_to_speak = |e: &UiEvent| matches!(e, UiEvent::Say { text } if text.contains("Say"));
    assert!(!events.iter().any(asks_to_speak), "{events:#?}");
    assert_eq!(stage.landed(300).await, 0);
}

/// Tip listens for the answer, and somebody comes into the room.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_stays_open_for_a_typed_answer_when_the_choice_falls_there() {
    let mut stage = Stage::new(note, speaks());
    stage.turn(|_| steps(&[op("ask", "question", "Which list?")]));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    let events = stage.until("the question", is_question).await;
    let UiEvent::Question { id, .. } = events.last().unwrap() else {
        unreachable!()
    };
    stage.recording(true).await;
    let before = opened(&stage);
    {
        let mut person = stage.person.lock().unwrap();
        (person.words, person.speaking) = ("the long one", true);
    }
    wait(200).await;
    stage.settings(types()).await;
    stage.recording(false).await;
    wait(1_000).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Asking, 1));
    stage.turn(|all| {
        assert!(all.contains("the short one"), "{all}");
        assert!(!all.contains("the long one"), "{all}");
        steps(&[op("ask", "question", "Really?")])
    });
    stage.send(UiCommand::Answer {
        id: id.clone(),
        text: "the short one".into(),
    });
    stage.until("the next question", is_question).await;
    wait(300).await;
    assert_eq!(opened(&stage), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn macos_is_never_asked_for_a_microphone_that_nobody_uses() {
    let stage = Stage::new(note, types());
    stage.system.permissions.lock().unwrap().microphone = PermissionState::Unknown;
    stage
        .with(|b| {
            b.request_permission(Permission::Microphone).unwrap();
            b.request_permission(Permission::Screen).unwrap();
        })
        .await;
    stage.press();
    wait(200).await;
    let requested = stage.system.requested.lock().unwrap().clone();
    assert_eq!(requested, [Permission::Screen]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_makes_tip_hear_better_is_fetched_only_for_somebody_who_speaks() {
    let mut stage = Stage::with_better_ears(note, types());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.with(|b| b.download_model(EARS, false).unwrap()).await;
    wait(500).await;
    assert_eq!(stage.downloads(), 1);
    // On its way when they choose to type, and then again when they speak.
    stage.hub_is_slow(true);
    stage.settings(speaks()).await;
    stage.download(EARS, ModelState::Downloading).await;
    stage.settings(types()).await;
    stage.download(EARS, ModelState::Paused).await;
    stage.settings(speaks()).await;
    stage.download(EARS, ModelState::Ready).await;
}

/// They have turned the microphone down in macOS and never chose anything here.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_choice_a_refused_microphone_is_explained_as_before() {
    let mut stage = Stage::new(
        |m| {
            m.open("Notes", "Notes", vec![field("Note", "")]);
        },
        speaks(),
    );
    stage.person.lock().unwrap().refused = true;
    stage.press();
    stage
        .until("the reason", |e| {
            matches!(
                e,
                UiEvent::Problem {
                    permission: Some(Permission::Microphone),
                    ..
                }
            )
        })
        .await;
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("tell me about this note"));
    stage.until("the question", is_question).await;
}

/// The same person again, who has something to say.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_speaks_again_has_everything_as_it_was() {
    let mut stage = Stage::new(note, types());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.settings(speaks()).await;
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage.until("the question", is_question).await;
    // Hands-free, as before.
    stage.recording(true).await;
}
