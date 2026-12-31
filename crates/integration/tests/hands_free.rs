//! Hands-free listening, which is on by default, and the first real run of the app from the shortcut to the end.

mod rig;
#[allow(dead_code)]
mod stage;

use contract::{Effect, Element, Input, ui::*};
use rig::{
    mac::{Mac, el, field, note, op, steps, typing},
    speak, wait,
};
use stage::{Stage, r};
use std::{
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
    time::Duration,
};
use tippamitt_shell::settings::Settings;

fn is_phase(wanted: Phase) -> impl Fn(&UiEvent) -> bool {
    move |e| matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted)
}

fn is_end(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Finished { .. })
}

#[tokio::test(flavor = "multi_thread")]
async fn one_press_is_enough_for_two_requests_and_the_microphone_closes_when_tip_leaves() {
    let mut stage = Stage::new(note, Settings::default());
    stage.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "open notes").await;
    stage.until("the end", is_end).await;
    assert!(stage.person.lock().unwrap().recording);
    speak(&stage.person, "open notes please").await;
    let events = stage.until("the second end", is_end).await;
    let shown = events.iter().position(is_phase(Phase::Listening));
    let began = events.iter().position(is_phase(Phase::Thinking));
    assert!(shown.is_some() && shown < began, "{events:#?}");
    assert!(stage.person.lock().unwrap().recording);
    wait(300).await;
    stage.send(UiCommand::Dismiss);
    stage.recording(false).await;
}

/// A blank Google Doc in Safari, and Brave behind it with tabs of the person.
fn first_run(m: &mut Mac) {
    let mut bar = field("smart search field", "docs.google.com");
    bar.identifier = Some("WEB_BROWSER_ADDRESS_AND_SEARCH_FIELD".into());
    let page = Element {
        multiline: true,
        ..el("editor", "the document")
    };
    let own = vec![
        el("button", "Close window"),
        bar,
        el("button", "Bold"),
        page,
    ];
    m.open("Safari", "Untitled document", own);
    let tabs = vec![
        el("button", "Close window"),
        el("tab", "Bank"),
        el("tab", "Flight"),
    ];
    m.open("Brave", "Bank", tabs);
}

/// The same words, the same document, the same mistakes of the model. Everything between the microphone and the Mac is
/// real, also the client of the engine.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_real_run_ends_with_a_story_in_the_document() {
    const STUB: &str =
        "The old lighthouse stood tall against the crashing waves, guiding sailors home";
    let story = "The Keeper\n\nAda counted the ships at nine. There were eleven, as there always were.\n\n\
On the last night of October there were twelve, and the twelfth one was counting her.";
    let mut stage = Stage::new(first_run, Settings::default());
    stage.mac.on(|input, m| match input {
        Input::Type { target, text, .. } if target.role == "editor" => {
            let page = m.reads.join("\n") + text;
            m.reads = page.split('\n').map(str::to_string).collect();
            Some(Ok(Effect::Unknown))
        }
        _ => None,
    });
    stage.turn(|all| {
        assert!(all.contains("DRAWN"), "{all}");
        let bar = r(all, "smart search field");
        steps(&[typing(&bar, STUB), op("key", "keys", "return")])
    });
    stage.turn(|all| {
        assert!(all.contains("takes web addresses and searches"), "{all}");
        steps(&[op("open", "app", "Brave")])
    });
    stage.turn(|all| {
        assert!(all.contains("Nothing in it needs another app"), "{all}");
        let page = r(all, "the document");
        let write =
            format!(r#"{{"op":"write","on":"the document","r":"{page}","what":"a short story"}}"#);
        steps(&[
            write,
            r#"{"op":"done","status":"complete","evidence":"The document has a short story"}"#
                .into(),
        ])
    });
    stage.turn(move |all| {
        assert!(
            all.starts_with("ASKED \"Write a short story in this documents.\""),
            "{all}"
        );
        story.into()
    });
    stage.turn(|_| r#"{"shows":"a story of three paragraphs","done":true}"#.into());

    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "write a short story in this documents").await;
    let events = stage.until("the end", is_end).await;
    let end = events.last().unwrap();
    assert!(
        matches!(end, UiEvent::Finished { verified: true, .. }),
        "{end:?}"
    );

    let mac = stage.mac.mac();
    assert_eq!(mac.reads.join("\n"), story);
    let is_text =
        |i: &Input| matches!(i, Input::Type { target, .. } if target.name == "the document");
    assert!(
        mac.inputs.iter().all(is_text),
        "nothing else was touched: {:?}",
        mac.inputs
    );
    assert_eq!(mac.front, 0);
    drop(mac);
    let shown: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            UiEvent::Step {
                label,
                ok: Some(ok),
                ..
            } => Some((label.as_str(), *ok)),
            _ => None,
        })
        .collect();
    assert_eq!(shown, [("Write into \"Untitled document\"", true)]);
    assert!(!events.iter().any(|e| matches!(e, UiEvent::Question { .. })));
    // The next request needs no key.
    assert!(stage.person.lock().unwrap().recording);
}

// ---- While the Mac plays something ----

/// A task that goes on and on, asked for by voice.
async fn at_work() -> Stage {
    let mut stage = Stage::new(
        |m| _ = m.open("Notes", "List", vec![el("button", "Page 1")]),
        Settings::default(),
    );
    // Every page leads to the next one, so he gets on and never has a reason to ask.
    let page = AtomicUsize::new(1);
    stage.mac.on(move |_, m| {
        m.window().elements[0].name = format!("Page {}", page.fetch_add(1, SeqCst) + 1);
        None
    });
    stage.always(|all| {
        let shows = |l: &&str| {
            let l = l.trim_start_matches(['+', '~', ' ']);
            l.starts_with('r') && l.contains(" button \"Page ")
        };
        let line = all.lines().rev().find(shows).unwrap();
        let page = line.split('"').nth(1).unwrap();
        steps(&[format!(
            r#"{{"op":"click","on":"{page}","r":"{}"}}"#,
            r(all, page)
        )])
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "go through the list").await;
    stage.until("work", is_phase(Phase::Driving)).await;
    stage
}

fn plays(stage: &Stage, on: bool) {
    stage.system.sound.store(on, SeqCst);
}

/// It plays, and somebody in it says this. No recogniser has the first words of a film sooner.
async fn film_says(stage: &Stage, words: &'static str) {
    plays(stage, true);
    wait(400).await;
    speak(&stage.person, words).await;
}

fn is_playing(wanted: bool) -> impl Fn(&UiEvent) -> bool {
    move |e| matches!(e, UiEvent::Playing { on } if *on == wanted)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_film_closes_the_microphone_while_he_works_and_he_goes_on() {
    let mut stage = at_work().await;
    // A message comes in, which is no film.
    plays(&stage, true);
    wait(200).await;
    plays(&stage, false);
    wait(700).await;
    assert!(stage.person.lock().unwrap().recording);

    film_says(&stage, "stop").await;
    let events = stage.until("a closed microphone", is_playing(true)).await;
    assert!(!events.iter().any(is_phase(Phase::Listening)));
    stage.recording(false).await;
    speak(&stage.person, "no the other one").await;
    assert!(stage.landed(300).await > 0, "his work goes on");
    assert!(!stage.person.lock().unwrap().recording);

    // Whoever presses for it is heard as ever.
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "stop").await;
    stage.until("the end", is_phase(Phase::Resting)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn after_the_film_he_listens_again() {
    let mut stage = at_work().await;
    plays(&stage, true);
    stage.until("a closed microphone", is_playing(true)).await;
    plays(&stage, false);
    stage.until("the end of the film", is_playing(false)).await;
    stage.recording(true).await;
    speak(&stage.person, "stop").await;
    stage.until("the end", is_phase(Phase::Resting)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_film_begins_no_task_and_answers_no_question() {
    let mut stage = Stage::new(note, Settings::default());
    stage.turn(|_| steps(&[op("ask", "question", "Which note?")]));
    stage.press();
    stage.recording(true).await;
    // He opens the video himself, so it plays before he has a question.
    speak(&stage.person, "write that down").await;
    plays(&stage, true);
    stage.until("a question", is_phase(Phase::Asking)).await;
    film_says(&stage, "the second one").await;
    wait(1_500).await;
    assert_eq!(stage.phase(), Phase::Asking, "the film has said that");
    assert_eq!(stage.asked(), 1);
    stage.recording(false).await;
    // An answer after a press is one.
    stage.turn(|all| {
        assert!(all.contains("The first one"), "{all}");
        steps(&[op("ask", "question", "And then?")])
    });
    stage.send(UiCommand::Microphone { on: true });
    stage.recording(true).await;
    speak(&stage.person, "the first one").await;
    stage.when("the answer", |s| s.asked() == 2).await;

    let mut stage = Stage::new(note, Settings::default());
    stage.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "open notes").await;
    stage.until("the end", is_end).await;
    film_says(&stage, "open notes please").await;
    wait(1_500).await;
    assert_eq!(stage.phase(), Phase::Done);
    assert_eq!(stage.mac.inputs(), 1);
}

/// Tip reads something out, and somebody in the room coughs, talks to somebody else, and then to him.
#[tokio::test(flavor = "multi_thread")]
async fn he_falls_silent_for_words_that_are_for_him_and_for_nothing_else() {
    let mut stage = at_work().await;
    {
        let mut person = stage.person.lock().unwrap();
        (person.listens_on, person.is_told) = (true, true);
    }
    speak(&stage.person, "").await;
    assert!(stage.person.lock().unwrap().is_told, "a cough");
    speak(&stage.person, "she left the house at nine").await;
    assert!(stage.person.lock().unwrap().is_told, "{}", stage.journal());
    speak(&stage.person, "no the other one").await;
    stage
        .until("him listening", is_phase(Phase::Listening))
        .await;
    stage
        .when("silence", |s| !s.person.lock().unwrap().is_told)
        .await;
}

/// The microphone closes and opens again by itself, and nobody has called him.
#[tokio::test(flavor = "multi_thread")]
async fn putting_on_headphones_does_not_stop_his_work() {
    let mut stage = at_work().await;
    // Longer than a microphone has to work before it may be changed.
    wait(1_500).await;
    let opened = stage.person.lock().unwrap().opened;
    stage.person.lock().unwrap().changes_microphone = true;
    stage
        .when("another microphone", |s| {
            s.person.lock().unwrap().opened > opened
        })
        .await;
    assert!(stage.landed(400).await > 0, "{}", stage.journal());
    assert!(!stage.journal().contains("began to speak"));
    assert!(stage.person.lock().unwrap().recording);
    speak(&stage.person, "stop").await;
    stage.until("the end", is_phase(Phase::Resting)).await;
}

/// They press, and need a while to find the words. The microphone was open anyway.
#[tokio::test(flavor = "multi_thread")]
async fn a_press_on_an_open_microphone_waits_for_as_long_as_one_that_opens_it() {
    let mut stage = at_work().await;
    stage.press();
    stage
        .until("him listening", is_phase(Phase::Listening))
        .await;
    wait(9_000).await;
    assert_eq!(stage.phase(), Phase::Listening, "{}", stage.journal());
    speak(&stage.person, "stop").await;
    stage.until("the end", is_phase(Phase::Resting)).await;
}

/// The same, but they never say anything.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_press_without_words_he_works_on_and_still_hears_a_stop() {
    let mut stage = at_work().await;
    stage.press();
    stage
        .until("him listening", is_phase(Phase::Listening))
        .await;
    let opened = stage.person.lock().unwrap().opened;
    // The microphone closes after half a minute of silence.
    wait(28_000).await;
    stage.until("work", is_phase(Phase::Driving)).await;
    stage
        .when("an open microphone", |s| {
            let person = s.person.lock().unwrap();
            person.recording && person.opened > opened
        })
        .await;
    assert!(stage.landed(300).await > 0, "{}", stage.journal());
    speak(&stage.person, "stop").await;
    stage.until("the end", is_phase(Phase::Resting)).await;
}

/// They stop him and call him again while the voice session is still closing the microphone.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_end_of_the_listening_before_does_not_end_this_one() {
    let mut stage = at_work().await;
    *stage.late_end.lock().unwrap() = Duration::from_millis(400);
    stage.send(UiCommand::Stop);
    stage.until("a stop", is_phase(Phase::Resting)).await;
    stage.press();
    wait(1_000).await;
    assert_eq!(stage.phase(), Phase::Listening);
    assert!(stage.person.lock().unwrap().recording);
    // It still closes with him.
    stage.send(UiCommand::Dismiss);
    stage.send(UiCommand::Stop);
    stage.recording(false).await;
}

fn asks_every_time() -> Settings {
    Settings {
        hands_free: false,
        ..Settings::default()
    }
}

/// Without "Keep listening" the button is good for one request, whatever plays meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_a_film_opens_no_microphone_that_was_open_for_one_request() {
    let mut stage = Stage::new(note, asks_every_time());
    stage.turn(|_| steps(&[op("ask", "question", "Which note?")]));
    plays(&stage, true);
    // Long enough for a look at the Mac in between.
    *stage.late_end.lock().unwrap() = Duration::from_millis(1_000);
    stage.send(UiCommand::Microphone { on: true });
    stage.recording(true).await;
    wait(1_000).await;
    speak(&stage.person, "write that down").await;
    let mut events = stage.until("a question", is_phase(Phase::Asking)).await;
    stage.recording(false).await;
    wait(1_200).await;
    plays(&stage, false);
    wait(2_500).await;
    assert_eq!(stage.phase(), Phase::Asking);
    assert_eq!(stage.person.lock().unwrap().opened, 1);
    stage.send(UiCommand::Stop);
    events.extend(stage.until("a stop", is_phase(Phase::Resting)).await);
    assert!(!events.iter().any(is_playing(true)), "{events:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_turns_listening_off_during_a_film_is_not_heard_after_it() {
    let mut stage = at_work().await;
    plays(&stage, true);
    stage.until("a closed microphone", is_playing(true)).await;
    stage.recording(false).await;
    let opened = stage.person.lock().unwrap().opened;
    stage.settings(asks_every_time()).await;
    stage.until("nothing to wait for", is_playing(false)).await;
    plays(&stage, false);
    wait(2_500).await;
    assert_eq!(stage.person.lock().unwrap().opened, opened);
}
