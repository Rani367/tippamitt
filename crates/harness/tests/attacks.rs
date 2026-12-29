//! Ways past a stop, a takeover or a judgement that an independent review found. Each of these let
//! an input through, or let a secret reach the model, before it was fixed.

mod common;
use common::*;
use contract::{
    ui::{Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
    *,
};
use std::time::Duration;

/// A task that clicks for ever, already under way.
async fn busy() -> Rig {
    let mut rig = rig(note);
    rig.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "ok".into(),
        }))
    });
    rig.always(|v| steps(&[click(&v.r("New Note"))]));
    rig.say("make notes");
    rig.phase(Phase::Driving).await;
    rig
}

/// Longer than the pause after which the session carries on by itself.
async fn silence() {
    tokio::time::sleep(Duration::from_millis(400)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_while_the_person_speaks_is_not_undone_by_the_silence_after() {
    let mut rig = busy().await;
    rig.hear("hmm", false);
    rig.phase(Phase::Listening).await;
    rig.mac.live.stop();
    rig.quiet().await;
    let before = rig.mac.inputs();
    silence().await;
    assert_eq!(rig.mac.inputs(), before, "the task went on after a stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_takeover_while_the_person_speaks_waits_for_resume() {
    let mut rig = busy().await;
    rig.hear("hmm", false);
    rig.phase(Phase::Listening).await;
    rig.mac.live.take_over();
    rig.quiet().await;
    let before = rig.mac.inputs();
    silence().await;
    assert_eq!(
        rig.mac.inputs(),
        before,
        "it acted while the person had the Mac"
    );
    rig.phase(Phase::Yielded).await;
    rig.handle.command(UiCommand::Resume);
    rig.when("it goes on", |r| r.mac.inputs() > before).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn speech_right_after_a_stop_does_not_lift_it() {
    let rig = busy().await;
    // Both arrive before the session looks at the counter again.
    rig.mac.live.stop();
    rig.hear("hmm", false);
    rig.quiet().await;
    let before = rig.mac.inputs();
    silence().await;
    assert_eq!(rig.mac.inputs(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_also_drops_the_words_spoken_before_it() {
    let rig = rig(note);
    *rig.mac.delay.lock().unwrap() = Duration::from_millis(150);
    rig.always(|v| steps(&[click(&v.r("New Note"))]));
    rig.hear("scroll down", false);
    rig.hear("scroll down", false);
    tokio::time::sleep(Duration::from_millis(60)).await;
    rig.hear("scroll down and make a new note", true);
    rig.handle.command(UiCommand::Stop);
    silence().await;
    assert_eq!(rig.mac.inputs(), 0, "{}", rig.handle.export_journal());
    assert_eq!(rig.model.turn_count(), 0);
}

/// Cleaning up after a slow app can take seconds. A judgement from before that is worthless.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_is_judged_after_the_wait_for_an_earlier_one() {
    let mut rig = rig(|m| {
        m.open(
            "Safari",
            "Shop",
            vec![el("button", "Next"), field("Search", "socks")],
        );
        m.windows[0].focus = Some(Ref(2));
    });
    *rig.mac.delay.lock().unwrap() = Duration::from_millis(400);
    rig.turn(|v| steps(&[click(&v.r("Next"))]));
    rig.say("find socks");
    rig.phase(Phase::Driving).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    *rig.mac.delay.lock().unwrap() = Duration::ZERO;

    rig.turn(|_| steps(&[op("key", "keys", "return")]));
    rig.say("search for socks");
    rig.phase(Phase::Thinking).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    // The page moves the focus to a form that Return would send.
    rig.mac.mac().windows[0].elements[1].name = "Your message".into();
    let card = rig.card().await;
    assert_eq!(card.risk, contract::ui::Risk::External);
    assert_eq!(rig.mac.inputs(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_that_an_app_does_not_mark_never_reach_the_model() {
    let mut rig = rig(|m| {
        m.open(
            "Safari",
            "Conta",
            vec![
                field("Senha", "hunter2"),
                el("text", "パスワード"),
                field("", "correct horse"),
                field("Verification code", "482913"),
                field("Nome", "Ana"),
            ],
        );
    });
    rig.turn(|_| steps(&[op("find", "query", "")]));
    rig.turn(|_| {
        r#"{"say":"","steps":[{"op":"done","status":"partial","evidence":"looked"}]}"#.into()
    });
    rig.say("have a look");
    rig.finished().await;
    for request in rig.model.requests.lock().unwrap().iter() {
        for m in &request.messages {
            for secret in ["hunter2", "correct horse", "482913"] {
                assert!(!m.text.contains(secret), "{secret} in {}", m.text);
            }
        }
    }
    let all = rig.model.requests.lock().unwrap().last().unwrap().messages[1]
        .text
        .clone();
    assert!(all.contains("Ana"), "ordinary values are still read: {all}");
}

/// A hostile page could have the model ask on its behalf.
#[tokio::test(flavor = "multi_thread")]
async fn the_model_cannot_ask_for_a_password() {
    let mut rig = rig(note);
    rig.turn(|_| steps(&[op("ask", "question", "What is your iCloud password?")]));
    rig.turn(|_| r#"{"say":"","steps":[{"op":"done","status":"blocked","evidence":"no"}]}"#.into());
    rig.say("make a note");
    rig.finished().await;
    assert!(
        !rig.seen
            .iter()
            .any(|e| matches!(e, UiEvent::Question { .. }))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_microphone_event_does_not_lift_a_takeover() {
    let rig = busy().await;
    rig.mac.live.take_over();
    rig.quiet().await;
    let before = rig.mac.inputs();
    rig.handle.voice(VoiceEvent::BargeIn);
    rig.hear("", true);
    rig.handle.voice(VoiceEvent::Mic { open: false });
    silence().await;
    assert_eq!(rig.mac.inputs(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_noise_right_after_a_takeover_does_not_lift_it() {
    let rig = busy().await;
    rig.mac.live.take_over();
    rig.hear("hmm", false);
    rig.quiet().await;
    let before = rig.mac.inputs();
    silence().await;
    assert_eq!(rig.mac.inputs(), before);
}
