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
use tippamitt_shell::settings::{Pace, Settings};

/// What everybody gets, apart from the time that Tip takes to show each step.
fn usual() -> Settings {
    Settings {
        pace: Pace::Fast,
        ..Settings::default()
    }
}

fn is_phase(wanted: Phase) -> impl Fn(&UiEvent) -> bool {
    move |e| matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted)
}

fn is_end(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Finished { .. })
}

#[tokio::test(flavor = "multi_thread")]
async fn one_press_is_enough_for_two_requests_and_the_microphone_closes_when_tip_leaves() {
    let mut stage = Stage::new(note, usual());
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
    let mut stage = Stage::new(first_run, usual());
    stage.mac.on(|input, m| match input {
        Input::Type { target, text, .. } if target.role == "editor" => {
            let page = m.drawn.join("\n") + text;
            m.drawn = page.split('\n').map(str::to_string).collect();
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
    assert_eq!(mac.drawn.join("\n"), story);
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
