//! The field and the microphone button. The microphone of these tests counts how often it is opened, by whatever.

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
use voice::VoiceError;

fn submit(text: &str) -> UiCommand {
    UiCommand::Submit { text: text.into() }
}
fn is_phase(wanted: Phase) -> impl Fn(&UiEvent) -> bool {
    move |e| matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted)
}
fn is_question(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Question { .. })
}

/// They typed what they asked for last. Everything else is what most people have, also what only concerns speaking.
fn off() -> Settings {
    Settings {
        microphone_off: true,
        ..Settings::default()
    }
}
fn on() -> Settings {
    Settings::default()
}

fn opened(stage: &Stage) -> usize {
    stage.person.lock().unwrap().opened
}

/// Clicks on and on, slowly enough that he does not find himself going in circles before a test is over.
async fn busy(settings: Settings) -> Stage {
    let is_on = !settings.microphone_off;
    let mut stage = next_and_next(settings);
    stage.send(submit("go through the list"));
    if is_on {
        stage.speaks_from_now_on();
    }
    stage.until("the first step", is_landed).await;
    stage
}

fn is_landed(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Landed { .. })
}

fn next_and_next(settings: Settings) -> Stage {
    let stage = Stage::slowly(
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
    stage
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shortcut_waits_for_a_typed_request_for_as_long_as_it_takes() {
    let mut stage = Stage::new(note, off());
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
    let mut stage = Stage::resting_after(patience, &serde_json::json!([]), note, off());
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
    let mut stage = Stage::new(note, off());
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
        off(),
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
    let mut stage = busy(off()).await;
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
    for has_words in [true, false] {
        stage.field(true, has_words);
    }
    stage.let_go();
    stage.until("work", is_phase(Phase::Driving)).await;
}

/// One of the words may have been "stop".
#[tokio::test(flavor = "multi_thread")]
async fn a_task_does_not_go_on_after_words_that_were_never_sent() {
    let mut stage = busy(off()).await;
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.field(true, true);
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
    let mut stage = busy(off()).await;
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.field(true, true);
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

/// What the person says while the microphone is open. They go on until they are told to stop.
fn begins_to_say(stage: &Stage, words: &'static str) {
    let mut person = stage.person.lock().unwrap();
    (person.words, person.speaking) = (words, true);
}
fn is_silent(stage: &Stage) {
    stage.person.lock().unwrap().speaking = false;
}
fn is_told(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Transcript { tentative, .. } if !tentative.is_empty())
}
fn is_loaded(stage: &Stage) -> bool {
    stage.person.lock().unwrap().is_loaded
}
fn is_problem(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Problem { .. })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_letter_closes_the_microphone_and_drops_half_a_sentence() {
    for hands_free in [true, false] {
        let settings = Settings { hands_free, ..on() };
        let mut stage = Stage::new(note, settings);
        stage.press();
        stage.recording(true).await;
        begins_to_say(&stage, "delete all my files");
        stage.until("their words", is_told).await;
        stage.field(true, true);
        stage.recording(false).await;
        let is_dropped = |e: &UiEvent| matches!(e, UiEvent::Transcript { committed, tentative, .. } if committed.is_empty() && tentative.is_empty());
        stage.until("nothing half said", is_dropped).await;
        // Whoever goes on talking in the room is not heard, for as long as it takes.
        wait(1_500).await;
        assert_eq!((stage.phase(), stage.asked()), (Phase::Listening, 0));
        assert!(is_loaded(&stage), "the button has to work at once");

        // Deleted again, and he listens as before.
        is_silent(&stage);
        stage.field(true, false);
        stage.recording(true).await;
        stage.always(|all| {
            assert!(!all.contains("delete"), "{all}");
            steps(&[op("ask", "question", "What now?")])
        });
        speak(&stage.person, "tell me about this note").await;
        if !hands_free {
            stage.let_go();
        }
        stage.until("the question", is_question).await;
        assert_eq!(opened(&stage), 2);
    }
}

/// Not for the next request, not for a question, not after the shortcut, not after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_typed_and_sent_turns_the_microphone_off_until_its_button_is_pressed() {
    let mut stage = Stage::new(note, on());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.press();
    stage.recording(true).await;
    stage.field(true, true);
    stage.recording(false).await;
    stage.send(submit("tell me about this note"));
    let events = stage.until("the question", is_question).await;
    wait(400).await;
    assert_eq!(opened(&stage), 1, "not for the question");
    let UiEvent::Question { id, .. } = events.last().unwrap() else {
        unreachable!()
    };
    stage.send(UiCommand::Answer {
        id: id.clone(),
        text: "nothing".into(),
    });
    stage.until("the next question", is_question).await;
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.press();
    stage.hold();
    stage.until("the field", is_phase(Phase::Listening)).await;
    wait(400).await;
    assert_eq!(opened(&stage), 1, "not for the shortcut");
    stage.let_go();
    stage.until("rest", is_phase(Phase::Resting)).await;

    let mut stage = stage.restart().await;
    stage.press();
    stage.until("the field", is_phase(Phase::Listening)).await;
    wait(400).await;
    assert_eq!(opened(&stage), 0, "not after a restart");
    assert!(!is_loaded(&stage));

    // One press, and speaking is the way again, also for the next request and after another restart.
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(UiCommand::Microphone { on: true });
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage.until("the question", is_question).await;
    stage.recording(true).await;
    let stage = stage.restart().await;
    stage.press();
    stage.recording(true).await;
}

/// Somebody types one request and speaks the next. The memory goes with everything else, once nobody needs him.
#[tokio::test(flavor = "multi_thread")]
async fn a_typed_request_does_not_throw_the_recogniser_out() {
    let patience = Duration::from_millis(1_500);
    let mut stage = Stage::resting_after(patience, &serde_json::json!([]), note, on());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage.until("the question", is_question).await;
    stage.recording(true).await;
    stage.field(true, true);
    stage.send(submit("and about the other one"));
    stage.recording(false).await;
    stage.until("the next question", is_question).await;
    wait(300).await;
    assert!(is_loaded(&stage));
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    assert!(is_loaded(&stage));
    stage.when("free memory", |s| !is_loaded(s)).await;
    assert_eq!(stage.engines.running(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_button_turns_the_microphone_off_and_leaves_the_field() {
    let mut stage = Stage::new(note, on());
    stage.press();
    stage.recording(true).await;
    begins_to_say(&stage, "delete all my files");
    stage.until("their words", is_told).await;
    stage.send(UiCommand::Microphone { on: false });
    stage.recording(false).await;
    wait(1_200).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Listening, 0));
    is_silent(&stage);
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("tell me about this note"));
    stage.until("the question", is_question).await;
    // On again while the question stands, which stays for the answer.
    stage.send(UiCommand::Microphone { on: true });
    stage.recording(true).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Asking, 1));
    speak(&stage.person, "the long one").await;
    stage.until("the next question", is_question).await;
}

/// They would rather say it after all.
#[tokio::test(flavor = "multi_thread")]
async fn the_button_listens_at_once_also_with_words_in_the_field() {
    for settings in [on(), off()] {
        let mut stage = Stage::new(note, settings);
        stage.press();
        stage.until("the field", is_phase(Phase::Listening)).await;
        stage.field(true, true);
        stage.recording(false).await;
        stage.send(UiCommand::Microphone { on: true });
        stage.recording(true).await;
        stage.always(|_| steps(&[op("ask", "question", "What now?")]));
        speak(&stage.person, "tell me about this note").await;
        stage.until("the question", is_question).await;
    }
}

/// A button is not something typed.
#[tokio::test(flavor = "multi_thread")]
async fn having_him_do_it_leaves_the_microphone_on() {
    let mut stage = Stage::new(
        |m| {
            m.open("Zoom", "Zoom", vec![el("row", "Sound")]);
        },
        on(),
    );
    stage.always(|all| {
        let sound = r(all, "Sound");
        steps(&[
            serde_json::json!({"op": "click", "on": "Sound", "r": sound}).to_string(),
            done("it is open"),
        ])
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "show me how to open the sound settings").await;
    stage
        .until("their turn", |e| matches!(e, UiEvent::YourTurn { .. }))
        .await;
    let before = stage.mac.inputs();
    stage.send(UiCommand::DoItForMe);
    stage.when("his click", |s| s.mac.inputs() > before).await;
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.recording(false).await;
    stage.press();
    stage.recording(true).await;
}

/// The key goes down, and the first letter or the button comes before the microphone is open.
#[tokio::test(flavor = "multi_thread")]
async fn a_microphone_that_is_just_opening_gives_way_to_the_field() {
    for button in [true, false] {
        let mut stage = Stage::new(note, on());
        stage.press();
        if button {
            stage.send(UiCommand::Microphone { on: false });
        } else {
            stage.field(true, true);
        }
        stage.until("the field", is_phase(Phase::Listening)).await;
        wait(800).await;
        assert_eq!(stage.phase(), Phase::Listening);
        assert!(!stage.person.lock().unwrap().recording);
        stage.let_go();
        stage.until("rest", is_phase(Phase::Resting)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_while_he_works_makes_the_work_rest_and_deleting_it_lets_it_go_on() {
    for settings in [on(), off()] {
        let mut stage = busy(settings).await;
        stage.field(true, true);
        stage.until("a rest", is_phase(Phase::Listening)).await;
        assert_eq!(stage.landed(300).await, 0);
        stage.field(true, false);
        stage.until("work", is_phase(Phase::Driving)).await;
        assert!(stage.landed(400).await > 0);
        assert_eq!(opened(&stage), 0, "nobody had listened before");
    }
}

/// The microphone has stayed open since they asked for it. It opens again, and that is not them speaking up.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_was_asked_for_aloud_goes_on_as_well_and_he_listens_again() {
    let mut stage = next_and_next(on());
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "go through the list").await;
    stage.until("the first step", is_landed).await;
    stage.recording(true).await;
    stage.field(true, true);
    stage.recording(false).await;
    stage.until("a rest", is_phase(Phase::Listening)).await;
    assert_eq!(stage.landed(300).await, 0);
    stage.field(true, false);
    stage.recording(true).await;
    wait(300).await;
    assert_eq!(stage.phase(), Phase::Driving);
    assert!(stage.landed(400).await > 0);
}

/// They speak up in the middle of a task, begin to type instead, and go away. One of the words may have been "stop".
#[tokio::test(flavor = "multi_thread")]
async fn he_listens_again_when_they_leave_the_field_and_the_task_does_not_go_on() {
    let mut stage = busy(on()).await;
    stage.press();
    stage.recording(true).await;
    stage.field(true, true);
    stage.recording(false).await;
    stage.field(false, true);
    stage.recording(true).await;
    assert_eq!(stage.landed(300).await, 0);
    stage.let_go();
    let events = stage.until("a rest", is_phase(Phase::Yielded)).await;
    let is_told = |e: &UiEvent| matches!(e, UiEvent::Say { text } if text.contains("did not send"));
    assert!(events.iter().any(is_told), "{events:#?}");
    assert_eq!(stage.landed(300).await, 0);
    stage.send(UiCommand::Resume);
    stage.until("work", is_phase(Phase::Driving)).await;

    // Taken back before they left, there is nothing to wait for.
    stage.press();
    stage.recording(true).await;
    stage.field(true, true);
    stage.recording(false).await;
    stage.field(true, false);
    stage.recording(true).await;
    stage.let_go();
    stage.until("work", is_phase(Phase::Driving)).await;
}

/// Tip listens for the answer, and somebody comes into the room.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_stays_open_while_they_type_the_answer() {
    let mut stage = Stage::new(note, on());
    stage.turn(|_| steps(&[op("ask", "question", "Which list?")]));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    let events = stage.until("the question", is_question).await;
    let UiEvent::Question { id, .. } = events.last().unwrap() else {
        unreachable!()
    };
    stage.recording(true).await;
    stage.field(true, true);
    stage.recording(false).await;
    begins_to_say(&stage, "the long one");
    wait(1_000).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Asking, 1));
    is_silent(&stage);
    stage.field(true, false);
    stage.recording(true).await;
    assert_eq!(stage.phase(), Phase::Asking);
    stage.field(true, true);
    stage.recording(false).await;
    let before = opened(&stage);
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

/// With "Keep listening" the microphone is open below the result.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_stays_while_they_type_the_next_request_below_it() {
    let mut stage = Stage::new(note, on());
    stage.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "open notes").await;
    let is_end = |e: &UiEvent| matches!(e, UiEvent::Finished { .. });
    stage.until("the end", is_end).await;
    stage.recording(true).await;
    // A click into the field, and later the first letter. Together longer than a result is shown.
    stage.field(true, false);
    wait(5_000).await;
    stage.field(true, true);
    stage.recording(false).await;
    wait(4_500).await;
    assert_eq!(stage.phase(), Phase::Done);
    stage.field(true, false);
    stage.recording(true).await;
    assert_eq!(stage.phase(), Phase::Done);
    stage.field(true, true);
    stage.send(submit("open notes"));
    stage.until("the next end", is_end).await;
    stage.recording(false).await;
}

/// Nothing is asked, loaded or complained about before somebody presses the button.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_never_gave_the_microphone_away_has_a_field_and_no_question() {
    for access in [PermissionState::Unknown, PermissionState::Denied] {
        let mut stage = Stage::with_access(access, note, on());
        stage.always(|_| steps(&[op("ask", "question", "What now?")]));
        stage.press();
        let events = stage.until("the field", is_phase(Phase::Listening)).await;
        assert!(!events.iter().any(is_problem), "{events:#?}");
        wait(300).await;
        assert_eq!(stage.phase(), Phase::Listening);
        assert!(!is_loaded(&stage));
        let asked = || stage.system.requested.lock().unwrap().clone();
        let shown = || stage.system.settings.lock().unwrap().clone();
        assert!(asked().is_empty() && shown().is_empty());

        stage.send(UiCommand::Microphone { on: true });
        stage
            .when("a way to allow it", |s| {
                let system = &s.system;
                system.requested.lock().unwrap().len() + system.settings.lock().unwrap().len() == 1
            })
            .await;
        if access == PermissionState::Unknown {
            assert_eq!(asked(), [Permission::Microphone]);
        } else {
            assert_eq!(shown(), [Permission::Microphone]);
        }
        assert_eq!((opened(&stage), stage.phase()), (0, Phase::Listening));
        // They say yes, and he listens without another press.
        stage.system.permissions.lock().unwrap().microphone = PermissionState::Granted;
        stage.recording(true).await;
        speak(&stage.person, "tell me about this note").await;
        let events = stage.until("the question", is_question).await;
        assert!(!events.iter().any(is_problem), "{events:#?}");
    }
}

/// They pressed the button, macOS asked, and they typed after all.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_yes_opens_nothing_for_somebody_who_types_by_then() {
    let mut stage = Stage::with_access(PermissionState::Unknown, note, on());
    stage.press();
    stage.until("the field", is_phase(Phase::Listening)).await;
    stage.send(UiCommand::Microphone { on: true });
    stage.field(true, true);
    stage.system.permissions.lock().unwrap().microphone = PermissionState::Granted;
    wait(1_500).await;
    assert_eq!((opened(&stage), stage.phase()), (0, Phase::Listening));
}

/// They pressed the button while he worked, left macOS without an answer, and said yes long after he had gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_yes_opens_nothing_once_he_has_gone() {
    let mut stage = Stage::with_access(PermissionState::Unknown, note, on());
    stage.mac.on(|_, _| {
        std::thread::sleep(Duration::from_millis(600));
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    stage.send(submit("open notes"));
    stage.until("work", is_phase(Phase::Driving)).await;
    stage.send(UiCommand::Microphone { on: true });
    let is_end = |e: &UiEvent| matches!(e, UiEvent::Finished { .. });
    stage.until("the end", is_end).await;
    assert_eq!(stage.system.requested.lock().unwrap().len(), 1);
    stage.send(UiCommand::Dismiss);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.system.permissions.lock().unwrap().microphone = PermissionState::Granted;
    wait(1_500).await;
    assert_eq!((opened(&stage), stage.phase()), (0, Phase::Resting));
}

/// Words that were left below a result went with him. What they say the next time has nothing to do with them.
#[tokio::test(flavor = "multi_thread")]
async fn words_that_were_left_long_ago_do_not_stop_the_next_task() {
    let mut stage = next_and_next(on());
    stage.press();
    stage.until("a field", is_phase(Phase::Listening)).await;
    stage.recording(true).await;
    stage.mac.on(|_, m| {
        m.window().info.title.push('.');
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    speak(&stage.person, "open notes").await;
    let is_end = |e: &UiEvent| matches!(e, UiEvent::Finished { .. });
    stage.until("the end", is_end).await;
    stage.field(true, true);
    stage.field(false, true);
    stage.send(UiCommand::Dismiss);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.recording(false).await;
    // By holding the shortcut, so that the page never has the keyboard. During the work they hold it by mistake.
    for words in ["go through the list", ""] {
        stage.press();
        stage.hold();
        stage.recording(true).await;
        if !words.is_empty() {
            speak(&stage.person, words).await;
        }
        stage.let_go();
        stage.recording(false).await;
        stage.until("a step", is_landed).await;
    }
    assert!(stage.landed(600).await > 0);
}

/// Taken away in System Settings a moment ago. Nobody is told that this is a problem.
#[tokio::test(flavor = "multi_thread")]
async fn a_microphone_that_macos_has_just_taken_away_leaves_the_field() {
    let mut stage = Stage::new(
        |m| {
            m.open("Notes", "Notes", vec![field("Note", "")]);
        },
        on(),
    );
    stage.person.lock().unwrap().fault = Some(VoiceError::MicrophoneDenied);
    stage.system.permissions.lock().unwrap().microphone = PermissionState::Denied;
    stage.press();
    stage.until("the field", is_phase(Phase::Listening)).await;
    stage
        .permission(|p| p.microphone == PermissionState::Denied)
        .await;
    wait(300).await;
    assert_eq!(stage.phase(), Phase::Listening);
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("tell me about this note"));
    let events = stage.until("the question", is_question).await;
    assert!(!events.iter().any(is_problem), "{events:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_makes_tip_hear_better_is_fetched_only_while_the_microphone_is_on() {
    let mut stage = Stage::with_better_ears(note, off());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.with(|b| b.download_model(EARS, false).unwrap()).await;
    wait(500).await;
    assert_eq!(stage.downloads(), 1);
    // On its way when they type, and then again when they press the button.
    stage.hub_is_slow(true);
    stage.settings(on()).await;
    stage.download(EARS, ModelState::Downloading).await;
    stage.settings(off()).await;
    stage.download(EARS, ModelState::Paused).await;
    stage.settings(on()).await;
    stage.download(EARS, ModelState::Ready).await;
}

/// The tour. Its button is the same one.
#[tokio::test(flavor = "multi_thread")]
async fn the_button_works_in_the_tour() {
    let mut stage = Stage::with_access(PermissionState::Unknown, note, off());
    stage.send(UiCommand::Practice { on: true });
    stage.send(UiCommand::Microphone { on: true });
    stage
        .when("the question of macOS", |s| {
            *s.system.requested.lock().unwrap() == [Permission::Microphone]
        })
        .await;
    stage.system.permissions.lock().unwrap().microphone = PermissionState::Granted;
    stage.recording(true).await;
    speak(&stage.person, "hello tip").await;
    let is_heard = |e: &UiEvent| matches!(e, UiEvent::Practice { done: true, .. });
    stage.until("the hello", is_heard).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Resting, 0));
}
