//! The engine crashes, restarts or runs out of room in the middle of a task.

mod common;
use common::*;
use contract::{
    ui::{Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
    *,
};
use std::{sync::atomic::Ordering::SeqCst, time::Duration};

fn told(rig: &Rig, what: &str) -> usize {
    rig.seen
        .iter()
        .filter(|e| matches!(e, UiEvent::Say { text } if text.contains(what)))
        .count()
}

fn gave_up(rig: &Rig) -> bool {
    rig.seen
        .iter()
        .any(|e| matches!(e, UiEvent::Problem { .. } | UiEvent::Finished { .. }))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_waits_for_an_engine_that_is_starting_again() {
    let mut rig = rig(note);
    rig.model
        .errors
        .lock()
        .unwrap()
        .extend(vec![ModelError::NotReady; 8]);
    rig.turn(|v| {
        assert_eq!(v.all.matches("TASK").count(), 1, "{}", v.all);
        steps(&[typing(&v.r("Note"), "hello")])
    });
    rig.turn(|_| steps(&[op("ask", "question", "Done?")]));
    rig.say("write hello in the note");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
    assert_eq!(told(&rig, "wake up"), 1, "said once: {:?}", rig.seen);
    assert!(!gave_up(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_wait_ends_and_can_be_stopped() {
    let mut rig = rig(note);
    *rig.model.fail.lock().unwrap() = Some(ModelError::NotReady);
    rig.say("write hello in the note");
    rig.until("the notice", |e| {
        matches!(e, UiEvent::Say { .. }).then_some(())
    })
    .await;
    rig.handle.command(contract::ui::UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    // Left alone, it gives up after the limit and says what helps. Why it happened is in the journal.
    rig.say("write hello in the note");
    let fix = rig
        .until("the problem", |e| match e {
            UiEvent::Problem { fix, .. } => Some(fix.clone()),
            _ => None,
        })
        .await;
    assert!(fix.starts_with("Ask me again."), "{fix}");
    for part in ["model", "engine", "not running"] {
        assert!(!fix.contains(part), "{fix}");
    }
    let journal = rig.handle.export_journal();
    assert!(journal.contains("gave up"), "{journal}");
    assert!(!rig.finished().await.1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_crash_in_the_middle_of_an_answer_does_not_end_the_task() {
    let mut rig = rig(note);
    rig.model.errors.lock().unwrap().extend([
        ModelError::Crashed("killed".into()),
        ModelError::NotReady,
        ModelError::NotReady,
    ]);
    // One step arrives before the engine dies.
    rig.turn(|v| {
        let whole = steps(&[typing(&v.r("Note"), "a")]);
        whole.trim_end_matches("]}").to_string()
    });
    rig.turn(|v| {
        assert!(
            v.last.contains("confirmed \"a\"") && v.last.contains("the end of the answer was lost"),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "Go on?")])
    });
    rig.say("write a in the note");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1, "what ran is not repeated");
    assert!(!gave_up(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_keeps_crashing_ends_the_task() {
    let mut rig = rig(note);
    rig.model
        .errors
        .lock()
        .unwrap()
        .extend(vec![ModelError::Crashed("killed".into()); 9]);
    rig.always(|_| r#"{"say":"","steps":["#.into());
    rig.say("write a in the note");
    assert!(!rig.finished().await.1);
    assert_eq!(rig.model.turn_count(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_does_not_fit_is_asked_for_again_in_smaller_pieces() {
    let mut rig = rig(note);
    rig.model
        .errors
        .lock()
        .unwrap()
        .push_back(ModelError::Truncated { max_tokens: 1200 });
    rig.turn(|v| {
        let whole = steps(&[
            typing(&v.r("Note"), "a"),
            typing(&v.r("Note"), "a long let"),
        ]);
        whole.trim_end_matches("\"}]}").to_string()
    });
    rig.turn(|v| {
        assert!(v.last.contains("too long"), "{}", v.last);
        steps(&[op("ask", "question", "Go on?")])
    });
    rig.say("write a letter in the note");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
    assert!(!gave_up(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_side_question_waits_for_the_engine_as_well() {
    let mut rig = rig(note);
    rig.verify(&[("hello", true, "hello")]);
    let model = rig.model.clone();
    rig.turn(move |v| {
        // The engine goes away before the check of the result.
        model
            .errors
            .lock()
            .unwrap()
            .extend([ModelError::Crashed("x".into()), ModelError::NotReady]);
        steps(&[typing(&v.r("Note"), "hello"), done("the note says hello")])
    });
    rig.verify(&[("hello", true, "hello")]);
    rig.say("write hello in the note");
    let (summary, verified) = rig.finished().await;
    assert!(verified, "{summary}");
    assert_eq!(rig.model.turn_count(), 1);
}

/// The engine rests when nobody needs it, so most requests begin while it starts.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_has_just_started_reads_ahead_and_hears_what_it_missed() {
    let mut rig = rig(note);
    let read = |rig: &Rig| rig.model.prefills.load(SeqCst);
    rig.handle.engine_has_started();
    rig.when("the prompt alone", |r| read(r) == 1).await;
    rig.handle.command(UiCommand::StartListening);
    rig.when("the screen", |r| read(r) == 2).await;

    // They pause, and the answer that is begun for them reaches nobody.
    rig.model
        .errors
        .lock()
        .unwrap()
        .push_back(ModelError::NotReady);
    let words = "tell me about this note";
    let paused = VoiceEvent::Paused { text: words.into() };
    rig.handle.voice(paused);
    rig.when("the first try", |r| {
        r.model.errors.lock().unwrap().is_empty()
    })
    .await;
    rig.turn(|_| steps(&[op("ask", "question", "What about it?")]));
    rig.handle.engine_has_started();
    rig.when("the second try", |r| r.model.turn_count() == 1)
        .await;
    assert_eq!(read(&rig), 3);
    rig.hear(words, true);
    rig.phase(Phase::Asking).await;
    assert_eq!(told(&rig, "wake up"), 0, "he was awake in time");
    assert_eq!(rig.model.turn_count(), 1, "it was ready with the last word");

    // A task has everything in its own question.
    rig.handle.engine_has_started();
    rig.quiet().await;
    assert_eq!(read(&rig), 3);
}

/// One engine may take seven minutes after an update, and the other three more. The app compares this with their real limits.
#[test]
fn the_shipping_wait_covers_loading_the_model_again() {
    let wait = harness::Pace::default().engine;
    assert!((Duration::from_secs(600)..=Duration::from_secs(660)).contains(&wait));
}
