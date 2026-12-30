//! The person speaks up during a task, or pauses in the middle of a request.

mod common;
use common::*;
use contract::{
    ui::{Phase, UiCommand, UiEvent},
    voice::{EndedReason, VoiceEvent, VoiceFailure},
};
use std::{
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant},
};

const OPEN: VoiceEvent = VoiceEvent::Mic { open: true };
const CLOSED: VoiceEvent = VoiceEvent::Mic { open: false };

fn failed(kind: VoiceFailure) -> VoiceEvent {
    VoiceEvent::Failed {
        kind,
        message: "no words".into(),
    }
}
fn ended(reason: EndedReason) -> VoiceEvent {
    VoiceEvent::Ended { reason }
}
fn paused(text: &str) -> VoiceEvent {
    VoiceEvent::Paused { text: text.into() }
}

/// A task that clicks for ever, one click per turn, already under way.
async fn busy() -> Rig {
    let mut rig = rig_with(
        |m| {
            m.open("Notes", "List", vec![el("button", "Next")]);
        },
        |c| c.limits.turns = 10_000,
    );
    rig.mac.on(|_, m| {
        m.window().info.title.push('.');
        None
    });
    rig.always(|v| steps(&[click(&v.r("Next"))]));
    rig.say("go through the list");
    rig.when("it runs", |r| r.mac.inputs() > 2).await;
    rig.phase(Phase::Driving).await;
    rig
}

async fn ms(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// How many inputs land in this time. Leaves a moment for what was already under way.
async fn landed(rig: &Rig, during: u64) -> usize {
    ms(30).await;
    let before = rig.mac.inputs();
    ms(during).await;
    rig.mac.inputs() - before
}

/// The session thinks that words were lost.
fn gave_up_listening(rig: &mut Rig) -> bool {
    while let Ok(event) = rig.events.try_recv() {
        rig.seen.push(event);
    }
    rig.seen
        .iter()
        .any(|e| matches!(e, UiEvent::Say { text } if text.contains("did not get")))
}

/// Somebody was about to say something, and nobody knows what.
#[tokio::test(flavor = "multi_thread")]
async fn an_ending_that_failed_holds_the_task_and_an_empty_one_does_not() {
    for (reason, goes_on) in [(EndedReason::Failed, false), (EndedReason::Finished, true)] {
        let mut rig = busy().await;
        rig.handle.command(UiCommand::StartListening);
        rig.handle.voice(OPEN);
        rig.phase(Phase::Listening).await;
        assert_eq!(landed(&rig, 100).await, 0);
        rig.handle.voice(CLOSED);
        rig.handle.voice(ended(reason));
        if goes_on {
            rig.phase(Phase::Thinking).await;
        } else {
            rig.phase(Phase::Yielded).await;
        }
        assert_eq!(gave_up_listening(&mut rig), !goes_on);
        assert_eq!(landed(&rig, 100).await > 0, goes_on);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_talk_key_and_the_microphone_pause_a_task_before_any_words() {
    let signs: [fn(&Rig); 2] = [
        |r| r.handle.command(UiCommand::StartListening),
        |r| r.handle.voice(OPEN),
    ];
    for sign in signs {
        let mut rig = busy().await;
        sign(&rig);
        rig.phase(Phase::Listening).await;
        // The key is held for much longer than a silence that would let the task go on.
        rig.handle.voice(OPEN);
        assert_eq!(
            landed(&rig, 500).await,
            0,
            "it went on while the key was held"
        );
        assert!(!gave_up_listening(&mut rig), "the key is still down");
        rig.hear("stop", true);
        rig.phase(Phase::Resting).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_runs_while_the_final_words_are_owed() {
    let mut rig = busy().await;
    rig.handle.voice(OPEN);
    rig.hear("no not that", false);
    rig.handle.voice(CLOSED);
    // Longer than the silence after a noise, shorter than the limit for the final words.
    assert_eq!(landed(&rig, 250).await, 0);
    assert!(!gave_up_listening(&mut rig), "the words are on their way");
    rig.turn(|v| {
        assert!(
            v.last
                .contains("PERSON (interrupting) \"no, not that one\""),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "Which one?")])
    });
    rig.hear("no, not that one", true);
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_never_goes_on_after_words_that_were_lost() {
    let losses: [&[VoiceEvent]; 6] = [
        // The final words never come.
        &[OPEN, CLOSED],
        &[failed(VoiceFailure::WordsLost)],
        &[OPEN, failed(VoiceFailure::TooLong)],
        // Nothing was heard, because nothing could be: the person may well have spoken.
        &[OPEN, failed(VoiceFailure::Microphone)],
        &[paused("not that one"), ended(EndedReason::Stopped)],
        &[
            OPEN,
            paused("not that one"),
            CLOSED,
            failed(VoiceFailure::NothingHeard),
        ],
    ];
    for events in losses {
        let mut rig = busy().await;
        events.iter().for_each(|e| rig.handle.voice(e.clone()));
        rig.phase(Phase::Yielded).await;
        assert_eq!(landed(&rig, 500).await, 0, "{events:?}");
        assert!(
            !rig.seen
                .iter()
                .any(|e| matches!(e, UiEvent::Problem { .. } | UiEvent::Finished { .. })),
            "the task is only paused"
        );
        let before = rig.mac.inputs();
        rig.handle.command(UiCommand::Resume);
        rig.when("it goes on", |r| r.mac.inputs() > before).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_goes_on_when_certainly_nothing_was_said() {
    let nothing: [&[VoiceEvent]; 4] = [
        &[OPEN, CLOSED, failed(VoiceFailure::NothingHeard)],
        &[OPEN, CLOSED, ended(EndedReason::Idle)],
        // A cough, in hands-free mode.
        &[VoiceEvent::BargeIn],
        &[
            VoiceEvent::BargeIn,
            VoiceEvent::Partial {
                committed: String::new(),
                tentative: String::new(),
            },
        ],
    ];
    for events in nothing {
        let mut rig = busy().await;
        events.iter().for_each(|e| rig.handle.voice(e.clone()));
        rig.phase(Phase::Listening).await;
        let before = rig.mac.inputs();
        rig.when("it goes on", |r| r.mac.inputs() > before + 3)
            .await;
        assert!(
            !rig.seen.iter().any(|e| matches!(
                e,
                UiEvent::Phase {
                    phase: Phase::Yielded,
                    ..
                }
            )),
            "{events:?}"
        );
    }
}

/// Voice and interface events come from two threads, so the end of listening before can arrive after the key press.
#[tokio::test(flavor = "multi_thread")]
async fn an_old_end_does_not_cancel_a_new_key_press() {
    let mut rig = busy().await;
    rig.handle.command(UiCommand::StartListening);
    rig.handle.voice(ended(EndedReason::Finished));
    rig.phase(Phase::Listening).await;
    assert_eq!(landed(&rig, 100).await, 0);
    rig.handle.voice(OPEN);
    assert_eq!(landed(&rig, 300).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_talk_key_closes_a_card() {
    let mut rig = rig(draft);
    rig.always(|v| steps(&[click(&v.r("Send"))]));
    rig.say("look over this draft");
    let card = rig.card().await;
    rig.handle.command(UiCommand::StartListening);
    rig.until("the card to close", |e| {
        matches!(e, UiEvent::ApprovalClosed { id } if *id == card.id).then_some(())
    })
    .await;
    rig.approve(&card.id);
    rig.quiet().await;
    assert!(rig.mac.mac().sent.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn words_can_still_follow_when_they_were_lost_once() {
    let mut rig = busy().await;
    rig.handle.voice(failed(VoiceFailure::WordsLost));
    rig.phase(Phase::Yielded).await;
    rig.turn(|_| steps(&[op("ask", "question", "Understood?")]));
    rig.handle.command(UiCommand::StartListening);
    rig.phase(Phase::Listening).await;
    rig.hear("only the first three", true);
    rig.phase(Phase::Asking).await;
}

#[test]
fn the_wait_for_final_words_outlasts_speech_recognition() {
    // voice::FINAL_LIMIT is 5 s. The integration tests compare with the real value.
    assert!(harness::Pace::default().final_words > Duration::from_secs(5));
}

// ---- Thinking ahead ----

#[tokio::test(flavor = "multi_thread")]
async fn the_model_starts_in_a_pause_and_acts_only_after_the_final_words() {
    let mut rig = rig(note);
    rig.turn(|v| {
        assert!(v.last.contains("TASK \"write hello in the note\""));
        steps(&[typing(&v.r("Note"), "hello")])
    });
    rig.turn(|_| steps(&[op("ask", "question", "Done?")]));
    rig.hear("write hello in the note", false);
    rig.handle.voice(paused("write hello in the note"));
    rig.when("an early request", |r| r.model.turn_count() == 1)
        .await;
    ms(200).await;
    assert_eq!(rig.mac.inputs(), 0, "a pause is not a request");
    // The final pass adds a capital and a full stop.
    rig.hear("Write hello in the note.", true);
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
    assert_eq!(rig.model.turn_count(), 2, "the early answer was used");
    assert_eq!(rig.model.cancelled.load(SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_early_answer_saves_the_person_the_wait() {
    let rig = rig(note);
    *rig.model.pace.lock().unwrap() = Duration::from_millis(60);
    rig.turn(|v| steps(&[typing(&v.r("Note"), "hello, this is a little longer")]));
    rig.turn(|_| steps(&[op("ask", "question", "Done?")]));
    rig.handle.voice(paused("write hello in the note"));
    rig.when("an early request", |r| r.model.turn_count() == 1)
        .await;
    ms(600).await;
    let final_words = Instant::now();
    rig.hear("write hello in the note", true);
    rig.when("the step", |r| r.mac.inputs() == 1).await;
    assert!(
        final_words.elapsed() < Duration::from_millis(200),
        "{:?}",
        final_words.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_early_answer_to_other_words_is_thrown_away() {
    for goes_on in [true, false] {
        let mut rig = rig(note);
        *rig.model.pace.lock().unwrap() = Duration::from_millis(20);
        rig.turn(|v| {
            steps(&[
                typing(&v.r("Note"), "wrong"),
                typing(&v.r("Note"), &"wrong ".repeat(60)),
            ])
        });
        rig.turn(|v| {
            assert!(!v.all.contains("TASK \"write hello\""), "{}", v.all);
            assert!(v.last.contains("TASK \"write hello but not in the note\""));
            steps(&[op("ask", "question", "Where?")])
        });
        rig.handle.voice(paused("write hello"));
        rig.when("an early request", |r| r.model.turn_count() == 1)
            .await;
        if goes_on {
            rig.handle.voice(VoiceEvent::Resumed);
            rig.when("the request to be cancelled", |r| {
                r.model.cancelled.load(SeqCst) == 1
            })
            .await;
        }
        rig.hear("write hello but not in the note", true);
        rig.phase(Phase::Asking).await;
        assert_eq!(rig.mac.inputs(), 0);
        rig.when("one request to be cancelled", |r| {
            r.model.cancelled.load(SeqCst) == 1
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pause_costs_nothing_when_no_model_is_needed() {
    let mut rig = rig(|m| {
        note(m);
        m.open("Safari", "Start", vec![]);
    });
    for words in ["open Safari", "stop", "wait", ""] {
        rig.handle.voice(paused(words));
    }
    rig.quiet().await;
    assert_eq!((rig.model.turn_count(), rig.mac.inputs()), (0, 0));
    rig.hear("open Safari", true);
    assert!(rig.finished().await.1);
    // And a pause that leads to nothing leaves nothing behind.
    *rig.model.pace.lock().unwrap() = Duration::from_millis(50);
    rig.turn(|_| steps(&[op("ask", "question", "What?")]));
    rig.handle.voice(paused("tell me something about this"));
    rig.when("an early request", |r| r.model.turn_count() == 1)
        .await;
    rig.handle.voice(ended(EndedReason::Stopped));
    rig.when("the request to be cancelled", |r| {
        r.model.cancelled.load(SeqCst) == 1
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_correction_is_thought_about_ahead_too() {
    let mut rig = busy().await;
    let before = rig.model.turn_count();
    rig.handle.command(UiCommand::StartListening);
    rig.phase(Phase::Listening).await;
    let running = rig.model.turn_count();
    assert!(running >= before);
    rig.turn(|v| {
        assert!(
            v.last
                .contains("PERSON (interrupting) \"no, ask me first\""),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "Shall I?")])
    });
    rig.handle.voice(OPEN);
    rig.handle.voice(paused("no, ask me first"));
    rig.when("an early request", |r| r.model.turn_count() == running + 1)
        .await;
    assert_eq!(landed(&rig, 100).await, 0);
    rig.hear("No, ask me first.", true);
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.model.turn_count(), running + 1);
    // The conversation has the correction once.
    let requests = rig.model.requests.lock().unwrap();
    let all: String = requests
        .last()
        .unwrap()
        .messages
        .iter()
        .map(|m| m.text.clone())
        .collect();
    assert_eq!(all.matches("ask me first").count(), 1);
}
