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
        &[OPEN, failed(VoiceFailure::WordsLost)],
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
    let nothing: [&[VoiceEvent]; 2] = [
        &[OPEN, CLOSED, failed(VoiceFailure::NothingHeard)],
        &[OPEN, CLOSED, ended(EndedReason::Idle)],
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
    rig.handle.voice(OPEN);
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

// ---- A loud room ----

/// What a television, a film and two people at a table say, as the recogniser writes it down.
const ROOM: &[&str] = &[
    "Good evening.",
    "The minister said that she was pleased. No, she told reporters, there was no danger of a strike.",
    "Stop right there and put the lamp down",
    "Wait. You are his daughter, are you not?",
    "Don't make me laugh, I'll fall.",
    "There is a letter for you. It came yesterday.",
    "Go back upstairs, love.",
    "Close it behind you and don't turn on the light",
    "He left a very good tip.",
    "No",
    "No, I can't do that.",
    "And now the weather",
    "Who are you?",
    "What are you doing in my house?",
    "Close the window, it's freezing.",
    "No, no, no!",
    "Copy that.",
    "She took the second one.",
    "Remember what I told you.",
];

/// A task of so many pages, each of which leads to the next one.
async fn pages(most: usize) -> Rig {
    let mut rig = rig_with(
        |m| _ = m.open("Notes", "List", vec![el("button", "Page 1")]),
        |c| c.limits.turns = 10_000,
    );
    let page = std::sync::atomic::AtomicUsize::new(1);
    rig.mac.on(move |_, m| {
        let next = page.fetch_add(1, SeqCst) + 1;
        m.window().elements[0].name = format!("Page {next}");
        None
    });
    *rig.model.pace.lock().unwrap() = Duration::from_millis(15);
    rig.always(move |v| {
        // As SCREEN shows it, and not a RESULT about it.
        let shows = |l: &&str| {
            let l = l.trim_start_matches(['+', '~', ' ']);
            l.starts_with('r') && l.contains(" button \"Page ")
        };
        let line = v.all.lines().rev().find(shows).unwrap();
        let page = line.split("Page ").nth(1).unwrap();
        let page = page.split('"').next().unwrap();
        if page == most.to_string() {
            return steps(&[format!(
                r#"{{"op":"done","status":"partial","evidence":"This is page {page}"}}"#
            )]);
        }
        let page = format!("Page {page}");
        steps(&[format!(
            r#"{{"op":"click","on":"{page}","r":"{}"}}"#,
            v.r(&page)
        )])
    });
    rig.handle.command(UiCommand::StartListening);
    rig.handle.voice(OPEN);
    rig.hear("go through the pages", true);
    rig.phase(Phase::Driving).await;
    rig
}

/// The owner had a video on. Ten requests in thirteen seconds were thrown away, and the task never ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_loud_room_costs_no_request_and_no_time() {
    let mut costs = Vec::new();
    for is_loud in [false, true] {
        let mut rig = pages(40).await;
        let handle = rig.handle.clone();
        let room = tokio::spawn(async move {
            let lines = if is_loud { ROOM } else { &[] };
            for line in lines.iter().cycle() {
                let mut so_far = String::new();
                for word in line.split(' ') {
                    so_far = format!("{so_far} {word}").trim().into();
                    handle.voice(VoiceEvent::Partial {
                        committed: String::new(),
                        tentative: so_far.clone(),
                    });
                    // Many times as fast as anybody talks.
                    ms(15).await;
                }
                handle.voice(paused(line));
                handle.voice(VoiceEvent::Resumed);
                handle.voice(VoiceEvent::Final {
                    text: (*line).into(),
                });
            }
        });
        let began = Instant::now();
        assert_eq!(rig.finished().await.0, "This is page 40");
        room.abort();
        let cost = (
            rig.model.turn_count(),
            rig.model.cancelled.load(SeqCst),
            rig.mac.inputs(),
        );
        costs.push((cost, began.elapsed()));
        let broke_in = |e: &harness::JournalEntry| e.event == harness::JournalEvent::Interrupted;
        assert!(
            !rig.handle.journal().iter().any(broke_in),
            "{}",
            rig.handle.export_journal()
        );
    }
    let [(quiet, _), (loud, took)] = costs[..] else {
        unreachable!()
    };
    assert_eq!((quiet.0, quiet.2), (loud.0, loud.2));
    // A reply is also cut short once its last step is done, in every room.
    assert!(loud.1 <= quiet.1, "{costs:?}");
    // Somebody who begins with "no" may hold a step, and never for long.
    assert!(took < Duration::from_secs(8), "{costs:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_may_be_saying_no_holds_the_next_step_and_not_the_thought() {
    let rig = pages(1_000).await;
    rig.hear("no", false);
    assert_eq!(landed(&rig, 300).await, 0);
    let before = (rig.model.turn_count(), rig.model.cancelled.load(SeqCst));
    rig.hear("No, I can't do that.", true);
    rig.when("the step", |r| r.mac.inputs() > 1).await;
    ms(20).await;
    assert!(rig.model.turn_count() <= before.0 + 2);
    let journal = rig.handle.export_journal();
    assert!(!journal.contains("began to speak"), "{journal}");
}

/// He says that he is about to send it, and hears a plain "no".
#[tokio::test(flavor = "multi_thread")]
async fn a_no_calls_off_what_he_has_announced_and_the_model_hears_of_it() {
    let mut rig = rig_with(draft, |c| c.pace.heads_up = Duration::from_millis(300));
    rig.turn(|v| steps(&[click(&v.r("Send"))]));
    rig.turn(|v| {
        assert!(v.last.contains("(interrupting) \"No.\""), "{}", v.last);
        steps(&[op("ask", "question", "What shall I change?")])
    });
    rig.say("send this to sam");
    let (id, _) = rig.heads_up().await;
    rig.hear("Not at this hour.", false);
    rig.hear("No", false);
    assert!(!rig.over(&id).await);
    rig.hear("No.", true);
    rig.phase(Phase::Asking).await;
    assert!(rig.mac.mac().sent.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_counts_once_they_pause_and_stop_the_car_does_not() {
    let mut rig = pages(1_000).await;
    rig.hear("stop", false);
    assert_eq!(landed(&rig, 200).await, 0, "nothing more happens at once");
    rig.hear("stop the car", false);
    let before = rig.mac.inputs();
    rig.when("it goes on", |r| r.mac.inputs() > before + 2)
        .await;
    rig.hear("stop the car", true);
    rig.hear("We are there. Stop", false);
    rig.pause("We are there. Stop");
    rig.phase(Phase::Resting).await;

    // The same words come again as the final ones, and begin nothing. A request behind them does.
    let before = rig.model.turn_count();
    rig.hear("We are there. Stop. Get out.", false);
    rig.hear("We are there. Stop. Get out.", true);
    rig.quiet().await;
    assert_eq!(rig.model.turn_count(), before);
    let mut rig = pages(1_000).await;
    rig.pause("Stop.");
    rig.phase(Phase::Resting).await;
    rig.hear("Stop. Write a letter to Dana.", true);
    rig.phase(Phase::Thinking).await;

    // It is so loud that nobody can hear a pause.
    let mut rig = pages(1_000).await;
    rig.hear("stop", false);
    rig.phase(Phase::Resting).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_correction_in_the_middle_of_talk_is_cut_out_and_taken_although_the_talk_goes_on() {
    let mut rig = pages(1_000).await;
    rig.hear("Good evening. No, the other one.", false);
    rig.phase(Phase::Listening).await;
    rig.always(|v| {
        assert!(
            v.all.contains("(interrupting) \"No, the other one.\""),
            "{}",
            v.all
        );
        steps(&[op("ask", "question", "Which one?")])
    });
    // It never gets quiet, so no final words come.
    rig.phase(Phase::Asking).await;
}

/// Words that would be for nobody while he works.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_is_heard_to_its_end() {
    let mut rig = rig(note);
    rig.turn(|_| steps(&[op("ask", "question", "Which note?")]));
    rig.say("change the note");
    rig.phase(Phase::Asking).await;
    rig.turn(|v| {
        assert!(
            v.last.contains("\"The one about the garden.\""),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "Really?")])
    });
    rig.hear("the one", false);
    rig.hear("the one about the garden", false);
    rig.hear("The one about the garden.", true);
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn his_name_alone_makes_him_listen_and_he_goes_on_if_nothing_follows() {
    let mut rig = pages(1_000).await;
    rig.hear("Hey Tip!", true);
    rig.phase(Phase::Listening).await;
    let before = rig.mac.inputs();
    rig.when("it goes on", |r| r.mac.inputs() > before + 2)
        .await;
    rig.hear("Tip.", true);
    rig.phase(Phase::Listening).await;
    rig.turn(|v| {
        assert!(
            v.last.contains("(interrupting) \"the last page\""),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "This one?")])
    });
    rig.hear("the last page", true);
    rig.phase(Phase::Asking).await;
}

/// The microphone stays open for the next request, and the television goes on.
#[tokio::test(flavor = "multi_thread")]
async fn where_others_talk_all_the_time_only_a_request_begins_a_task() {
    let mut rig = pages(3).await;
    rig.finished().await;
    assert!(rig.handle.may_begin_with("Fares will not rise"));
    let mut rig = pages(1_000).await;
    for line in ["Good evening.", "Fares will not rise."] {
        rig.hear(line, true);
    }
    rig.quiet().await;
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    let before = rig.model.turn_count();
    for line in ["The trains are old.", "And now the weather."] {
        assert!(!rig.handle.may_begin_with(line));
        rig.pause(line);
        rig.hear(line, true);
    }
    rig.quiet().await;
    assert_eq!(rig.model.turn_count(), before);
    for line in [
        "Tip, what is this?",
        "make the title bigger",
        "write a letter to Dana",
    ] {
        assert!(rig.handle.may_begin_with(line), "{line}");
    }
    rig.hear("write a letter to Dana", true);
    rig.phase(Phase::Thinking).await;
    // Whoever presses for it may say anything.
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    rig.handle.command(UiCommand::StartListening);
    rig.hear("The trains are old.", true);
    rig.phase(Phase::Thinking).await;
}

/// Two lines of a television, after which he knows that there are others.
fn others_talk(rig: &Rig) {
    for line in ["Good evening.", "Fares will not rise."] {
        rig.hear(line, true);
    }
}

/// Every film has a "go back". Where nobody else has been talking it is for him, and until they pause he keeps his thought.
#[tokio::test(flavor = "multi_thread")]
async fn a_plain_remark_counts_in_a_quiet_room_and_only_at_the_pause() {
    let interrupted = |rig: &Rig| {
        let journal = rig.handle.journal();
        let broke_in = journal
            .iter()
            .filter(|e| e.event == harness::JournalEvent::Interrupted);
        broke_in.count()
    };
    let mut rig = pages(1_000).await;
    rig.hear("go back", false);
    assert_eq!(landed(&rig, 200).await, 0, "the next step waits");
    assert_eq!(interrupted(&rig), 0);
    rig.pause("Go back.");
    rig.phase(Phase::Listening).await;
    rig.turn(|v| {
        assert!(v.last.contains("(interrupting) \"Go back.\""), "{}", v.last);
        steps(&[op("ask", "question", "This far?")])
    });
    rig.hear("Go back.", true);
    rig.phase(Phase::Asking).await;

    let rig = pages(1_000).await;
    others_talk(&rig);
    rig.hear("go back", false);
    rig.pause("Go back.");
    rig.hear("Go back.", true);
    let before = rig.mac.inputs();
    rig.when("it goes on", |r| r.mac.inputs() > before + 5)
        .await;
    assert_eq!(interrupted(&rig), 0);
}

/// The talk goes on for a minute without a pause, and he has already taken a correction from the middle of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_counts_also_after_a_correction_in_endless_talk() {
    let mut rig = pages(1_000).await;
    let so_far = "Good evening. No, the other one.";
    rig.hear(so_far, false);
    rig.phase(Phase::Listening).await;
    rig.phase(Phase::Driving).await;
    rig.hear(&format!("{so_far} And now the weather"), false);
    let before = rig.mac.inputs();
    rig.when("it goes on", |r| r.mac.inputs() > before + 5)
        .await;
    rig.hear(&format!("{so_far} And now the weather. Stop"), false);
    rig.phase(Phase::Resting).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_has_said_wait_may_say_anything_next() {
    let mut rig = pages(1_000).await;
    rig.hear("Wait.", true);
    rig.phase(Phase::Yielded).await;
    rig.turn(|v| {
        assert!(
            v.last
                .contains("\"my brother prefers the ones about gardens\""),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "Which garden?")])
    });
    rig.hear("my brother prefers the ones about gardens", true);
    rig.phase(Phase::Asking).await;
}

/// He has asked something, and a television is on.
#[tokio::test(flavor = "multi_thread")]
async fn a_story_answers_no_question_and_a_few_words_do() {
    let mut rig = pages(1_000).await;
    others_talk(&rig);
    rig.always(|_| steps(&[op("ask", "question", "Which list?")]));
    rig.phase(Phase::Asking).await;
    let before = rig.model.turn_count();
    for line in [
        "The minister said that she was pleased.",
        "Who are you?",
        "I am not moving.",
    ] {
        rig.hear(line, false);
        rig.pause(line);
        rig.hear(line, true);
    }
    rig.quiet().await;
    assert_eq!(rig.model.turn_count(), before);
    rig.turn(|v| {
        assert!(v.last.contains("\"The shopping list.\""), "{}", v.last);
        steps(&[op("ask", "question", "And then?")])
    });
    rig.hear("the shopping list", false);
    rig.hear("The shopping list.", true);
    rig.when("the answer", |r| r.model.turn_count() == before + 1)
        .await;
}

/// They have pressed the shortcut beside a television, which goes on for a minute.
#[tokio::test(flavor = "multi_thread")]
async fn a_television_behind_a_request_does_not_begin_one_answer_after_the_other() {
    let rig = rig(note);
    rig.always(|_| steps(&[op("ask", "question", "And then?")]));
    rig.handle.command(UiCommand::StartListening);
    rig.handle.voice(OPEN);
    let mut so_far = String::from("write a letter to Dana");
    for line in ROOM {
        rig.hear(&so_far, false);
        rig.pause(&so_far);
        ms(60).await;
        rig.handle.voice(VoiceEvent::Resumed);
        so_far = format!("{so_far}. {line}");
    }
    rig.quiet().await;
    let begun = rig.model.turn_count();
    assert!((1..=4).contains(&begun), "{begun}");
}

/// The input lands at once, and what came of it is read back while they are speaking.
#[tokio::test(flavor = "multi_thread")]
async fn what_landed_while_they_spoke_is_not_forgotten_and_not_done_again() {
    for repeats in [false, true] {
        let mut rig = rig(draft);
        let has_landed = std::sync::Arc::new(std::sync::atomic::AtomicBool::default());
        let landed = has_landed.clone();
        rig.mac.on(move |input, m| {
            if !matches!(input, contract::Input::Click { target, .. } if target.name == "Send") {
                return None;
            }
            m.sent.push("the mail".into());
            m.window().info.title = "Sent".into();
            landed.store(true, SeqCst);
            std::thread::sleep(Duration::from_millis(100));
            Some(Ok(contract::Effect::Unknown))
        });
        rig.turn(|v| steps(&[click(&v.r("Send"))]));
        if repeats {
            rig.turn(|v| steps(&[click(&v.r("Send"))]));
        }
        rig.turn(|_| steps(&[done("I sent the mail to Sam")]));
        rig.always(|v| {
            assert!(!v.all.contains("Nothing was sent"), "{}", v.last);
            steps(&[done("I sent the mail to Sam")])
        });
        for _ in 0..4 {
            rig.verify(&[("the mail sent to Sam", true, "c1")]);
        }
        rig.say("send this to sam");
        rig.when("it lands", |_| has_landed.load(SeqCst)).await;
        rig.say("and tell her I'm late");
        let (summary, _) = rig.finished().await;
        assert!(summary.starts_with("I sent the mail"), "{summary}");
        assert_eq!(rig.mac.mac().sent.len(), 1, "sent twice");
    }
}
