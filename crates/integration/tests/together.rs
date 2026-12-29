//! The harness on the real epoch counter, the real engine client and the real voice session.

mod rig;

use contract::{Guard, ui::*};
use rig::{
    Rig,
    mac::{click, el, note, op, steps, typing},
    rig as start, wait,
};
use std::time::{Duration, Instant};

/// The newest ref printed for an element with this name.
fn r(all: &str, name: &str) -> String {
    let wanted = format!(" \"{name}\"");
    let lines = all
        .lines()
        .rev()
        .map(|l| l.trim_start_matches(['+', '~', ' ']));
    let line = lines
        .into_iter()
        .find(|l| l.starts_with('r') && l.contains(&wanted));
    let line = line.unwrap_or_else(|| panic!("{name} is not on screen:\n{all}"));
    line.split(' ').next().unwrap().to_string()
}

fn ask(question: &str) -> String {
    steps(&[op("ask", "question", question)])
}

/// Clicks for ever, already under way.
async fn busy() -> Rig {
    let rig = start(|m| {
        m.open("Notes", "List", vec![el("button", "Next")]);
    });
    rig.mac.on(|_, m| {
        m.window().info.title.push('.');
        None
    });
    *rig.script.always.lock().unwrap() = Some(Box::new(|all| steps(&[click(&r(all, "Next"))])));
    rig.handle.command(UiCommand::Submit {
        text: "go through the list".into(),
    });
    rig.when("it runs", |r| r.mac.inputs() > 2).await;
    rig
}

#[tokio::test(flavor = "multi_thread")]
async fn a_spoken_request_reaches_the_model_and_the_mac() {
    let mut rig = start(note);
    rig.script.turn(|all| {
        assert!(all.contains("TASK \"Write hello in the note.\""), "{all}");
        steps(&[typing(&r(all, "Note"), "hello")])
    });
    rig.script.turn(|all| {
        assert!(all.contains("confirmed \"hello\""), "{all}");
        ask("Anything else?")
    });
    rig.press();
    rig.speak("write hello in the note").await;
    rig.let_go();
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_thinks_during_a_pause_and_nothing_happens_before_the_key_goes_up() {
    let mut rig = start(note);
    rig.script
        .turn(|all| steps(&[typing(&r(all, "Note"), "hello")]));
    rig.script.turn(|_| ask("Anything else?"));
    rig.press();
    rig.speak("write hello in the note").await;
    rig.when("an early request", |r| r.asked() == 1).await;
    assert_eq!(rig.landed(500).await, 0, "the key is still down");
    rig.let_go();
    rig.phase(Phase::Asking).await;
    assert_eq!((rig.mac.inputs(), rig.asked()), (1, 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_correction_stops_the_task_at_the_key_press_and_waits_for_a_slow_recogniser() {
    let mut rig = busy().await;
    // Longer than the harness once waited, and less than speech recognition may take.
    rig.person.lock().unwrap().thinking = Some(Duration::from_millis(3_500));
    rig.press();
    assert_eq!(rig.landed(400).await, 0, "before a single word");
    rig.speak("no not that list").await;
    rig.let_go();
    assert_eq!(rig.landed(2_800).await, 0, "the final words are owed");
    // What was thought ahead may have taken this turn already, so answer everything the same way from here on.
    *rig.script.always.lock().unwrap() = Some(Box::new(|all| {
        assert!(all.contains("PERSON (interrupting)"), "{all}");
        ask("Which one?")
    }));
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_the_recogniser_never_returns_hold_the_task() {
    let mut rig = busy().await;
    rig.person.lock().unwrap().thinking = None;
    rig.press();
    rig.speak("no not that list").await;
    rig.let_go();
    let let_go = Instant::now();
    rig.phase(Phase::Yielded).await;
    assert!(let_go.elapsed() >= voice::FINAL_LIMIT);
    assert_eq!(rig.landed(500).await, 0);
    let before = rig.mac.inputs();
    rig.handle.command(UiCommand::Resume);
    rig.when("it goes on", |r| r.mac.inputs() > before).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_pressed_without_a_word_lets_the_task_go_on() {
    let mut rig = busy().await;
    rig.press();
    rig.phase(Phase::Listening).await;
    assert_eq!(rig.landed(300).await, 0);
    let before = rig.mac.inputs();
    rig.let_go();
    rig.when("it goes on", |r| r.mac.inputs() > before + 2)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn hands_free_speech_interrupts_and_steers() {
    let mut rig = start(|m| {
        m.open("Notes", "List", vec![el("button", "Next")]);
    });
    rig.mac.on(|_, m| {
        m.window().info.title.push('.');
        None
    });
    *rig.script.always.lock().unwrap() = Some(Box::new(|all| {
        if all.contains("PERSON (interrupting)") {
            ask("Which one?")
        } else {
            steps(&[click(&r(all, "Next"))])
        }
    }));
    rig.hands_free();
    rig.speak("go through the list").await;
    rig.when("it runs", |r| r.mac.inputs() > 2).await;
    rig.speak("no not that list").await;
    rig.phase(Phase::Asking).await;
}

/// The real counter does not move when it is stopped twice, unlike a simple fake.
#[tokio::test(flavor = "multi_thread")]
async fn the_stop_key_holds_against_speech_and_the_next_request_works() {
    let mut rig = busy().await;
    let mut hung_up = rig.engine.as_ref().unwrap().hung_up.clone();
    hung_up.borrow_and_update();
    rig.live.stop();
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    assert_eq!(rig.landed(300).await, 0);
    let stopped = rig.live.current();
    assert!(rig.live.check(stopped).is_err());

    rig.script.turn(|_| ask("What now?"));
    rig.press();
    rig.speak("tell me about this list").await;
    rig.let_go();
    rig.phase(Phase::Asking).await;
    assert!(rig.live.check(rig.live.current()).is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_takeover_on_the_real_counter_pauses_until_resume() {
    let mut rig = busy().await;
    rig.live.take_over();
    rig.phase(Phase::Yielded).await;
    assert_eq!(rig.landed(300).await, 0);
    // Pressing the talk key and saying nothing does not hand the Mac back.
    rig.press();
    wait(200).await;
    rig.let_go();
    assert_eq!(rig.landed(500).await, 0);
    let before = rig.mac.inputs();
    rig.handle.command(UiCommand::Resume);
    rig.when("it goes on", |r| r.mac.inputs() > before).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_survives_an_engine_that_goes_away_and_comes_back() {
    let mut rig = busy().await;
    rig.kill_engine();
    rig.until("the notice", |e| {
        matches!(e, UiEvent::Say { text } if text.contains("starting again")).then_some(())
    })
    .await;
    assert_eq!(rig.landed(300).await, 0);
    let before = rig.mac.inputs();
    rig.restart_engine();
    rig.when("it goes on", |r| r.mac.inputs() > before + 2)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_closes_the_connection_to_the_engine() {
    let mut rig = start(note);
    // No answer in the script: the engine thinks for ever.
    rig.handle.command(UiCommand::Submit {
        text: "write something nice in the note".into(),
    });
    rig.when("the request", |r| r.asked() == 1).await;
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    let mut hung_up = rig.engine.as_ref().unwrap().hung_up.clone();
    tokio::time::timeout(Duration::from_secs(2), hung_up.wait_for(|n| *n == 1))
        .await
        .expect("the engine would go on generating")
        .unwrap();
}

#[test]
fn the_harness_waits_longer_than_speech_recognition_may_take() {
    let tail = voice::SessionConfig::default().release_tail;
    assert!(harness::Pace::default().final_words > voice::FINAL_LIMIT + tail);
}
