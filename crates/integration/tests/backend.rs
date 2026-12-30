//! The app's real backend on the real harness, voice session, epoch counter and download code. Only the Mac, the
//! microphone, the loudspeaker and the engine are pretended.

mod rig;
#[allow(dead_code)]
mod stage;

use contract::{
    ControlError, Draw, Effect, Guard, Input, Mark, Rect, keep::Memory, marks, ui::*,
    voice::VoiceEvent,
};
use engine::Status;
use rig::{
    mac::{click, el, field, note, op, steps, typing},
    speak, wait,
};
use sound::Cue;
use stage::{EARS, Stage, r};
use std::time::{Duration, Instant};
use tippamitt_shell::{
    backend::Backend,
    network::Network,
    settings::Settings,
    types::{AppRule, EngineState, ModelState, PermissionState},
};
use voice::VoiceError;

fn submit(text: &str) -> UiCommand {
    UiCommand::Submit { text: text.into() }
}

fn is_phase(wanted: Phase) -> impl Fn(&UiEvent) -> bool {
    move |e| matches!(e, UiEvent::Phase { phase, .. } if *phase == wanted)
}

/// A window whose button can be pressed for ever.
fn list(m: &mut rig::mac::Mac) {
    let mut next = el("button", "Next");
    next.frame = Some(Rect {
        x: 100.0,
        y: 100.0,
        w: 80.0,
        h: 30.0,
    });
    m.open("Notes", "Shopping list", vec![next]);
}

/// Presses that button until something stops it.
async fn busy(settings: Settings) -> Stage {
    let mut stage = work_on(Stage::new(list, settings));
    stage
        .until("the first step", |e| matches!(e, UiEvent::Landed { .. }))
        .await;
    stage
}

/// Clicks on and on.
fn work_on(stage: Stage) -> Stage {
    stage.mac.on(|_, m| {
        m.window().info.title.push('.');
        None
    });
    stage.always(|all| steps(&[click(&r(all, "Next"))]));
    stage.send(submit("go through the list"));
    stage.speaks_from_now_on();
    stage
}

/// With a key that is held while speaking. `hands_free.rs` has what most people get.
fn held() -> Settings {
    Settings {
        hands_free: false,
        ..Settings::default()
    }
}

// Speaking.

#[tokio::test(flavor = "multi_thread")]
async fn holding_the_key_and_speaking_gets_the_work_done() {
    let mut stage = Stage::new(note, held());
    stage.turn(|all| {
        assert!(all.contains("TASK \"Write hello in the note.\""), "{all}");
        steps(&[typing(&r(all, "Note"), "hello")])
    });
    stage.turn(|_| steps(&[op("ask", "question", "Anything else?")]));
    stage.press();
    stage.until("listening", is_phase(Phase::Listening)).await;
    stage
        .until("a microphone that is really open", |e| {
            *e == UiEvent::Microphone { open: true }
        })
        .await;
    speak(&stage.person, "write hello in the note").await;
    stage.let_go();
    let events = stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert_eq!(stage.mac.inputs(), 1);
    let closed = events
        .iter()
        .position(|e| *e == UiEvent::Microphone { open: false });
    let began = events.iter().position(is_phase(Phase::Thinking));
    assert!(closed.unwrap() < began.unwrap(), "{events:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_button_in_the_page_needs_no_second_press_to_end_the_sentence() {
    let mut stage = Stage::new(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(UiCommand::StartListening);
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    stage.recording(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_recogniser_hears_of_names_on_screen_but_not_of_forbidden_apps() {
    let stage = Stage::new(
        |m| {
            m.open("Mail", "Secret plans", vec![el("button", "Hidden")]);
            m.open("Vault", "My passwords", vec![]);
            m.open(
                "Notes",
                "Shopping list",
                vec![
                    el("button", "Zucchini"),
                    field("Note", "a private sentence"),
                ],
            );
            m.front = 2;
        },
        held(),
    );
    stage
        .with(|b| b.set_app_rule("com.apple.mail", AppRule::Never).unwrap())
        .await;
    stage.press();
    stage.recording(true).await;
    // Without a key that is held, the recogniser begins with the first sound.
    speak(&stage.person, "hello").await;
    stage
        .when("names", |s| !s.person.lock().unwrap().names.is_empty())
        .await;
    let names = stage.person.lock().unwrap().names.clone();
    assert_eq!(names[..2], ["Shopping list", "Zucchini"]);
    for hidden in [
        "Secret plans",
        "Hidden",
        "My passwords",
        "a private sentence",
    ] {
        assert!(!names.iter().any(|n| n == hidden), "{names:?}");
    }
    assert!(names.iter().any(|n| n == "Notes"), "{names:?}");
}

/// The microphone is open most of the time, and knows Tip's own sounds from a person.
#[tokio::test(flavor = "multi_thread")]
async fn short_sounds_play_into_an_open_microphone_and_never_over_a_person() {
    let mut stage = Stage::new(
        note,
        Settings {
            hands_free: true,
            ..held()
        },
    );
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    stage
        .when("the call", |s| s.heard().contains(&Cue::NeedsYou))
        .await;
    wait(1_500).await;
    assert_eq!(stage.asked(), 1, "Tip answered himself");

    // Whatever is asked while somebody speaks has no sound.
    let person = stage.person.clone();
    let before = stage.heard().len();
    let words = tokio::spawn(async move {
        for _ in 0..3 {
            speak(&person, "never mind that one").await;
        }
    });
    wait(700).await;
    stage.send(UiCommand::Resume);
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    words.await.unwrap();
    assert_eq!(stage.heard().len(), before);

    stage.send(UiCommand::Stop);
    stage
        .when("the last sound", |s| {
            s.heard().last() == Some(&Cue::Stopped)
        })
        .await;
    let heard = stage.loudspeaker.heard.lock().unwrap().clone();
    assert!(heard.iter().all(|h| !h.over_person), "{heard:?}");
    let call = heard.iter().find(|h| h.cue == Cue::NeedsYou).unwrap();
    assert!(call.into_microphone, "hands-free would be silent otherwise");
    // The key was pressed by somebody who wants to speak at once.
    let announced = [Cue::Listening, Cue::Waking];
    assert!(
        heard.iter().all(|h| !announced.contains(&h.cue)),
        "{heard:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_click_the_microphone_lets_the_sound_go_first() {
    let stage = Stage::new(note, held());
    for (round, wanted) in [(1, Cue::Waking), (2, Cue::Listening)] {
        let pressed = Instant::now();
        stage.send(UiCommand::StartListening);
        stage
            .when("the sound", |s| s.heard().last() == Some(&wanted))
            .await;
        assert!(!stage.person.lock().unwrap().recording, "round {round}");
        stage.recording(true).await;
        assert!(pressed.elapsed() >= Duration::from_millis(350));
        // Whoever only listened is sent home.
        stage.send(UiCommand::Stop);
        stage
            .when("the way home", |s| s.heard().last() == Some(&Cue::Sleeping))
            .await;
        stage.recording(false).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sounds_and_spoken_replies_follow_the_settings_at_once() {
    let mut stage = Stage::new(
        note,
        Settings {
            sounds: false,
            ..held()
        },
    );
    stage.always(|_| steps(&[op("ask", "question", "Which note?")]));
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    wait(200).await;
    assert!(stage.heard().is_empty() && stage.person.lock().unwrap().told.is_empty());
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;

    stage
        .settings(Settings {
            spoken_replies: true,
            ..held()
        })
        .await;
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    stage
        .when("the words", |s| !s.person.lock().unwrap().told.is_empty())
        .await;
    assert_eq!(stage.person.lock().unwrap().told, ["Which note?"]);
    assert_eq!(stage.heard(), [Cue::NeedsYou]);
    let called = stage.loudspeaker.heard.lock().unwrap()[0].at;
    assert!(
        called.elapsed() > Duration::from_millis(800),
        "first the sound"
    );

    // Whoever stops him in between does not want to hear the words either.
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    stage.send(UiCommand::Stop);
    wait(1_200).await;
    assert_eq!(stage.person.lock().unwrap().told.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_opens_the_microphone_again_in_hands_free_mode() {
    let mut stage = Stage::new(
        note,
        Settings {
            hands_free: true,
            ..held()
        },
    );
    stage.turn(|_| steps(&[op("ask", "question", "Which note?")]));
    stage.always(|all| {
        // Also asked ahead of time, with the words as they were first heard.
        assert!(all.to_lowercase().contains("the blue one"), "{all}");
        steps(&[op("ask", "question", "Really?")])
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "change the note").await;
    // The person closes it, for example because someone comes in.
    stage.when("the request", |s| s.asked() == 1).await;
    stage.let_go();
    stage.recording(false).await;
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    stage.recording(true).await;
    assert_eq!(
        stage.phase(),
        Phase::Asking,
        "opening it does not take the question away"
    );
    speak(&stage.person, "the blue one").await;
    stage
        .until(
            "the next question",
            |e| matches!(e, UiEvent::Question { text, .. } if text == "Really?"),
        )
        .await;
}

/// The person closes the microphone in the moment in which Tip has a question. On a busy Mac either can come first.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_heard_although_the_microphone_was_just_closing() {
    let mut stage = Stage::new(
        note,
        Settings {
            hands_free: true,
            ..held()
        },
    );
    *stage.late_end.lock().unwrap() = std::time::Duration::from_millis(500);
    stage.turn(|_| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        steps(&[op("ask", "question", "Which note?")])
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "change the note").await;
    stage.when("the request", |s| s.asked() == 1).await;
    stage.let_go();
    stage.recording(false).await;
    let is_question = |e: &UiEvent| matches!(e, UiEvent::Question { .. });
    stage.until("the question", is_question).await;
    stage.recording(true).await;
    assert_eq!(stage.phase(), Phase::Asking);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_microphone_is_explained_and_can_be_tried_again() {
    let mut stage = Stage::new(note, held());
    stage.person.lock().unwrap().fault = Some(VoiceError::NoMicrophone);
    stage.press();
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(is_phase(Phase::Stuck)(&events[events.len() - 2]));
    assert!(matches!(
        events.last(),
        Some(UiEvent::Problem {
            permission: None,
            ..
        })
    ));
    stage.let_go();
    wait(300).await;
    assert_eq!(stage.phase(), Phase::Stuck, "it stays until it is read");

    stage.person.lock().unwrap().fault = None;
    stage.send(UiCommand::Resume);
    stage.recording(true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_pressed_by_mistake_leaves_nothing_on_screen() {
    let mut stage = Stage::new(note, held());
    stage.press();
    stage.recording(true).await;
    stage.let_go();
    let events = stage.until("rest", is_phase(Phase::Resting)).await;
    assert!(
        !events.iter().any(|e| matches!(e, UiEvent::Problem { .. })),
        "{events:#?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn practice_shows_the_words_and_leads_to_nothing() {
    let mut stage = Stage::new(note, held());
    stage.send(UiCommand::Practice { on: true });
    stage.send(UiCommand::StartListening);
    stage.recording(true).await;
    speak(&stage.person, "hello tip").await;
    let events = stage
        .until("the words", |e| {
            matches!(e, UiEvent::Practice { done: true, .. })
        })
        .await;
    assert!(matches!(
        events.last(),
        Some(UiEvent::Practice { committed, .. }) if committed == "Hello tip."
    ));
    stage.recording(false).await;
    wait(200).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Resting, 0));

    stage.send(UiCommand::Practice { on: false });
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage.let_go();
    stage
        .until("a real task", |e| matches!(e, UiEvent::Question { .. }))
        .await;
}

// Stopping and letting go.

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_wins_at_once_and_late_words_start_nothing() {
    let mut stage = busy(held()).await;
    let before = stage.live.current();
    stage.send(UiCommand::Stop);
    assert!(
        stage.live.current() > before,
        "the epoch moved within the call"
    );
    assert!(stage.live.check(before).is_err());
    stage.until("rest", is_phase(Phase::Resting)).await;
    assert_eq!(stage.landed(300).await, 0);

    // The recogniser is slow, and the person stops while it still works.
    stage.person.lock().unwrap().thinking = Some(Duration::from_millis(700));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "go through the list").await;
    stage.let_go();
    stage.recording(false).await;
    stage.send(UiCommand::Stop);
    assert_eq!(stage.landed(1_200).await, 0);
    assert_eq!(stage.phase(), Phase::Resting);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_before_the_microphone_opens_keeps_it_closed() {
    let stage = Stage::new(note, held());
    stage.press();
    stage.send(UiCommand::Stop);
    wait(500).await;
    assert!(!stage.person.lock().unwrap().recording);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_hand_is_watched_for_only_while_tip_works() {
    let mut stage = busy(held()).await;
    stage.when("the watch", |s| s.system.watching() == 1).await;
    // The held key repeats, and must not count as taking over.
    stage.press();
    assert_eq!(stage.system.watching(), 0);
    stage.recording(true).await;
    stage.let_go();
    stage
        .when("the watch again", |s| s.system.watching() == 1)
        .await;

    stage.live.take_over();
    stage.until("letting go", is_phase(Phase::Yielded)).await;
    assert_eq!(stage.system.watching(), 0);
    assert_eq!(stage.landed(200).await, 0);
    stage.always(|_| steps(&[op("ask", "question", "Which one?")]));
    stage.send(UiCommand::Resume);
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert_eq!(stage.system.watching(), 0, "answering takes the mouse");
}

/// A long task must not end on a dark and locked display, and a question must not keep it bright all night.
#[tokio::test(flavor = "multi_thread")]
async fn the_display_stays_on_for_as_long_as_tip_works() {
    let mut stage = busy(held()).await;
    stage.when("work", |s| s.system.is_kept_awake()).await;
    stage.live.take_over();
    stage.until("letting go", is_phase(Phase::Yielded)).await;
    assert!(!stage.system.is_kept_awake(), "the person is here");
    stage.always(|_| steps(&[op("ask", "question", "Which one?")]));
    stage.send(UiCommand::Resume);
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert!(!stage.system.is_kept_awake());
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    assert!(!stage.system.is_kept_awake());
}

#[tokio::test(flavor = "multi_thread")]
async fn each_step_is_shown_first_and_a_stop_still_wins() {
    let shown = Duration::from_millis(1_300);
    let mut stage = work_on(Stage::slowly(shown, list, held()));
    stage
        .until("an aim", |e| matches!(e, UiEvent::Aim { .. }))
        .await;
    let before = stage.mac.inputs();
    wait(700).await;
    assert_eq!(stage.mac.inputs(), before, "still showing");
    stage.send(UiCommand::Stop);
    wait(1_000).await;
    assert_eq!(stage.mac.inputs(), before, "nothing was pressed");
}

// Going on.

#[tokio::test(flavor = "multi_thread")]
async fn what_only_the_person_may_do_is_handed_over_and_taken_back() {
    let mut stage = Stage::new(note, held());
    stage.turn(|all| steps(&[typing(&r(all, "Note"), "hello")]));
    stage.always(|_| steps(&[op("ask", "question", "Anything else?")]));
    let mut first = true;
    let refused = std::sync::Mutex::new(std::mem::take(&mut first));
    stage.mac.on(move |_, _| {
        let mut refused = refused.lock().unwrap();
        std::mem::take(&mut *refused).then_some(Err(ControlError::SecureInput))
    });
    stage.send(submit("write hello in the note"));
    let events = stage
        .until("the hand-off", |e| matches!(e, UiEvent::HandOff { .. }))
        .await;
    assert!(is_phase(Phase::Yielded)(&events[events.len() - 2]));
    stage.send(UiCommand::Resume);
    stage
        .until("going on", |e| matches!(e, UiEvent::Question { .. }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_that_macos_holds_back_can_be_allowed_and_tried_again() {
    let mut stage = Stage::new(note, held());
    stage.always(|all| steps(&[typing(&r(all, "Note"), "hello")]));
    let allowed = stage.system.allowed.clone();
    stage.mac.on(move |input, _| match input {
        Input::Type { .. }
            if !allowed
                .lock()
                .unwrap()
                .iter()
                .any(|a| a == "com.apple.Notes") =>
        {
            Some(Err(ControlError::PermissionDenied {
                kind: contract::PermissionKind::Control,
                bundle_id: Some("com.apple.Notes".into()),
                name: "Notes".into(),
            }))
        }
        _ => None,
    });
    stage.send(submit("write hello in the note"));
    let events = stage
        .until("the obstacle", |e| {
            matches!(e, UiEvent::AppNotAllowed { .. })
        })
        .await;
    assert!(
        is_phase(Phase::Stuck)(&events[events.len() - 2]),
        "{events:#?}"
    );
    let written = || stage.mac.mac().named("Note").value.clone();
    assert_eq!(written().as_deref(), Some(""));

    stage
        .with(|b| b.allow_app("com.apple.Notes").unwrap())
        .await;
    stage.send(UiCommand::Resume);
    let events = stage
        .until("the step", |e| matches!(e, UiEvent::Landed { ok: true }))
        .await;
    assert!(
        events.contains(&UiEvent::Transcript {
            committed: "write hello in the note".into(),
            tentative: String::new(),
            done: true
        }),
        "history needs the words of a repeated request"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_problem_is_put_away_and_does_not_come_back() {
    let mut stage = Stage::new(note, held());
    stage.engines.refuse(true);
    stage.send(submit("do something clever"));
    stage
        .until("the problem", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    stage.send(UiCommand::Dismiss);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage.send(UiCommand::Dismiss);
    wait(100).await;
    assert_eq!(stage.phase(), Phase::Resting);
}

// The model.

#[tokio::test(flavor = "multi_thread")]
async fn without_a_model_tip_says_so_but_still_opens_apps() {
    let elsewhere = |m: &mut rig::mac::Mac| {
        note(m);
        m.front = m.open("Safari", "Home", vec![]);
    };
    let mut stage = Stage::without_model(elsewhere, held());
    stage.send(submit("write something nice"));
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "I have not settled in yet"),
        "{events:#?}"
    );
    stage.send(submit("open Notes"));
    stage.until("the result", is_phase(Phase::Done)).await;
    let inputs = stage.mac.mac().inputs.clone();
    assert!(matches!(inputs[..], [Input::OpenApp { .. }]), "{inputs:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_starts_with_the_first_request_and_ends_with_the_app() {
    let mut stage = Stage::new(note, held());
    wait(150).await;
    assert_eq!(
        stage.engines.running(),
        0,
        "nothing is loaded before it is needed"
    );
    assert_eq!(stage.with(|b| b.engine().state).await, EngineState::Stopped);
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert_eq!(stage.engines.running(), 1);
    assert_eq!(stage.with(|b| b.engine().state).await, EngineState::Ready);
    stage.with(|b| b.shutdown(Duration::from_secs(3))).await;
    assert_eq!(stage.engines.running(), 0);
    assert!(!stage.person.lock().unwrap().recording);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_does_not_start_is_reported_and_tried_again() {
    let mut stage = Stage::new(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.engines.refuse(true);
    stage.send(submit("change it"));
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "I could not wake up"),
        "{events:#?}"
    );
    assert_eq!(stage.with(|b| b.engine().state).await, EngineState::Failed);
    stage.engines.refuse(false);
    stage.send(UiCommand::Resume);
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_models_never_share_the_memory() {
    let mut stage = Stage::new(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    let other = stage.own_model("other");
    let added = stage
        .with(move |b| b.add_local_model(&other).unwrap())
        .await;
    assert_eq!(added.state, ModelState::Ready);
    let id = added.id.clone();
    stage.with(move |b| b.activate_model(&id).unwrap()).await;
    stage
        .when("the other one", |s| {
            s.engines.started() == 2 && s.engines.running() == 1
        })
        .await;
    assert_eq!(stage.engines.most(), 1);

    // Removing the one in use stops it first, and never touches the person's own file.
    let (id, file) = (added.id, stage.own_model("other"));
    stage.with(move |b| b.remove_model(&id).unwrap()).await;
    assert_eq!(stage.engines.running(), 0);
    assert!(file.exists());
    assert_eq!(stage.with(|b| b.engine().state).await, EngineState::NoModel);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_is_checked_used_and_removed_again() {
    let mut stage = Stage::without_model(note, held());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    // The first model goes to work by itself.
    stage.when("the engine", |s| s.engines.running() == 1).await;
    let models = stage.with(|b| b.models()).await;
    let tiny = models.iter().find(|m| m.id == "tiny").unwrap();
    assert!(tiny.active && tiny.state == ModelState::Ready && tiny.recommended);
    stage.with(|b| b.remove_model("tiny").unwrap()).await;
    let models = stage.with(|b| b.models()).await;
    let tiny = models.iter().find(|m| m.id == "tiny").unwrap();
    assert!(!tiny.active && tiny.state == ModelState::Available);
    assert_eq!(stage.engines.running(), 0);
}

/// Nobody has to find it in a list, and it does not hold up what Tip thinks with.
#[tokio::test(flavor = "multi_thread")]
async fn better_ears_come_by_themselves_once_tip_has_settled_in() {
    let mut stage = Stage::with_better_ears(note, Settings::default());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.download(EARS, ModelState::Ready).await;
    assert_eq!(stage.downloads(), 2);
}

const PHONE: Network = Network {
    online: true,
    costly: true,
};

/// 20 GB through a phone can cost somebody a month of internet.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_fetched_through_a_phone_without_a_yes() {
    let mut stage = Stage::with_better_ears(note, Settings::default());
    stage.network.send_replace(PHONE);
    wait(50).await;
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.waits_for_better("tiny").await;
    wait(300).await;
    assert_eq!(stage.downloads(), 0);
    // The yes is for everything that Tip needs, for as long as this connection lasts.
    stage
        .with(|b| b.download_model("tiny", true).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.download(EARS, ModelState::Ready).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_rests_while_the_mac_is_on_a_phone_and_goes_on_by_itself() {
    let mut stage = Stage::without_model(note, held());
    stage.hub_is_slow(true);
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Downloading).await;
    stage.network.send_replace(PHONE);
    stage.waits_for_better("tiny").await;
    stage.network.send_replace(Network::default());
    stage.download("tiny", ModelState::Ready).await;

    // The yes of last time does not count for the next phone.
    stage.with(|b| b.remove_model("tiny").unwrap()).await;
    stage.network.send_replace(PHONE);
    wait(50).await;
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.waits_for_better("tiny").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_can_be_paused_carried_on_and_cancelled() {
    let mut stage = Stage::without_model(note, held());
    stage.hub_is_slow(true);
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Downloading).await;
    stage.with(|b| b.pause_download("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Paused).await;
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Downloading).await;
    stage.with(|b| b.cancel_download("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Available).await;
    assert_eq!(stage.files_of_models(), 0, "nothing is left behind");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_known_model_from_another_folder_is_taken_over_without_a_download() {
    let mut stage = Stage::without_model(note, held());
    let file = stage.copy_of_tiny();
    let picked = file.clone();
    let model = stage
        .with(move |b| b.add_local_model(&picked).unwrap())
        .await;
    assert_eq!(model.id, "tiny", "recognised by name and size");
    stage.download("tiny", ModelState::Ready).await;
    assert_eq!(stage.downloads(), 0);
    assert!(file.exists(), "the original stays");
}

// What this Mac allows, and the end.

#[tokio::test(flavor = "multi_thread")]
async fn a_new_permission_is_noticed_without_being_asked() {
    let mut stage = Stage::new(note, held());
    stage.system.permissions.lock().unwrap().screen = PermissionState::Denied;
    stage
        .permission(|p| p.screen == PermissionState::Denied)
        .await;
    stage.system.permissions.lock().unwrap().screen = PermissionState::Granted;
    stage
        .permission(|p| p.screen == PermissionState::Granted)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn app_rules_work_at_once_and_after_a_restart() {
    let mut stage = Stage::new(note, held());
    stage
        .with(|b| b.set_app_rule("com.apple.Notes", AppRule::Never).unwrap())
        .await;
    stage.always(|all| {
        assert!(!all.contains("r1 "), "the window was read: {all}");
        steps(&[op("ask", "question", "May I?")])
    });
    stage.send(submit("write hello in the note"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    let allow = |id: &'static str| stage.with(move |b| b.set_app_rule(id, AppRule::Allow));
    assert!(allow("com.1password.1password").await.is_ok());
    assert!(allow("com.apple.SecurityAgent").await.is_err());

    let again = stage.restart().await;
    let apps = again.with(|b| b.apps()).await;
    assert_eq!(
        apps.iter().find(|a| a.name == "Notes").unwrap().rule,
        AppRule::Never
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_wants_kept_is_there_after_a_restart_and_gone_with_the_app() {
    let stage = Stage::new(note, held());
    let memory = Memory {
        instructions: "Keep mails short.".into(),
        notes: vec![],
    };
    let wanted = memory.clone();
    stage.with(|b| b.save_memory(memory).unwrap()).await;
    let secret = Memory {
        instructions: "My password is tulip".into(),
        notes: vec![],
    };
    assert!(stage.with(|b| b.save_memory(secret)).await.is_err());
    let again = stage.restart().await;
    assert_eq!(again.with(|b| b.memory()).await, Ok(wanted));
    assert_eq!(again.with(|b| b.routines()).await, Ok(vec![]));
    again.with(|b| b.erase().unwrap()).await;
    assert_eq!(again.files_left(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_tip_is_told_to_remember_is_on_the_page_and_in_the_file() {
    let mut stage = Stage::new(note, held());
    stage.send(submit("Remember that Sam means Sam Okafor"));
    stage
        .until("the result", |e| matches!(e, UiEvent::Finished { .. }))
        .await;
    assert_eq!(stage.asked(), 0, "no model is needed");
    let notes = stage.with(|b| b.memory().unwrap().notes).await;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].text, "Sam means Sam Okafor");
    let again = stage.restart().await;
    assert_eq!(again.with(|b| b.memory().unwrap().notes).await, notes);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_click_that_was_waited_for_is_no_takeover_and_its_result_waits_for_the_person() {
    let mut stage = Stage::new(
        |m| {
            m.open("Zoom", "Zoom", vec![el("button", "Leave")]);
            m.open("Notes", "Notes", vec![field("Note", "")]);
        },
        held(),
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
    stage
        .until("a closed hollow", is_phase(Phase::Resting))
        .await;

    // They work in Notes when it comes.
    stage.mac.mac().front = 1;
    stage.mac.change(|m| m.add(0, el("button", "Join")));
    let events = stage
        .until("the result", |e| matches!(e, UiEvent::Finished { .. }))
        .await;
    assert!(
        events.contains(&UiEvent::Happened {
            request: "Click Join when it appears".into()
        }),
        "{events:#?}"
    );
    assert_eq!((stage.mac.inputs(), stage.system.watching()), (1, 0));
    assert!(!events.iter().any(is_phase(Phase::Driving)));
}

/// AUTONOMY.md: Tip is useful before he has settled in.
#[tokio::test(flavor = "multi_thread")]
async fn simple_things_work_from_the_first_minute() {
    let mut stage = Stage::without_model(note, held());
    stage.mac.mac().window().focus = Some(contract::Ref(2));
    for words in ["open Notes", "turn the volume up", "type hello there"] {
        stage.send(submit(words));
        let events = stage
            .until("the result", |e| {
                matches!(e, UiEvent::Finished { .. } | UiEvent::Problem { .. })
            })
            .await;
        let is_problem = |e: &UiEvent| matches!(e, UiEvent::Problem { .. });
        assert!(!events.iter().any(is_problem), "{words}: {events:#?}");
    }
    assert_eq!(stage.mac.inputs(), 3);
    // What needs a thought says so, in words that name no part of the machinery.
    stage.send(submit("tidy up my notes and tell me what is left to do"));
    let events = stage
        .until("a problem", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    let UiEvent::Problem { title, fix, .. } = events.last().unwrap() else {
        unreachable!()
    };
    assert_eq!(title, "I have not settled in yet");
    assert!(!fix.to_lowercase().contains("model"), "{fix}");
}

/// The person has read it and puts it away. What came meanwhile need not wait any longer.
#[tokio::test(flavor = "multi_thread")]
async fn putting_a_result_away_makes_room_for_the_next() {
    let mut stage = Stage::new(
        |m| {
            m.open("Zoom", "Zoom", vec![el("text", "You are in the lobby")]);
            m.open("Notes", "Notes", vec![field("Note", "")]);
        },
        held(),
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
    stage.send(submit("open Notes"));
    let is_end = |e: &UiEvent| matches!(e, UiEvent::Finished { .. });
    stage.until("the first result", is_end).await;
    stage.mac.change(|m| m.add(0, el("button", "Join")));
    stage
        .when("the click", |s| {
            let m = s.mac.mac();
            let is_click = |i: &contract::Input| matches!(i, contract::Input::Click { .. });
            m.inputs.iter().any(is_click)
        })
        .await;
    let since = std::time::Instant::now();
    stage.send(UiCommand::Dismiss);
    stage.until("the second result", is_end).await;
    let took = since.elapsed();
    assert!(took < Duration::from_secs(2), "{took:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_lesson_the_mouse_is_theirs_and_one_stop_ends_it_all() {
    let mut stage = Stage::new(
        |m| {
            let row = |name, y| {
                let mut row = el("row", name);
                row.frame = Some(Rect {
                    x: 10.0,
                    y,
                    w: 80.0,
                    h: 30.0,
                });
                row
            };
            m.open(
                "Settings",
                "Settings",
                vec![row("Appearance", 100.0), row("Dark", 200.0)],
            );
        },
        held(),
    );
    stage.turn(|all| {
        let on = |name: &str| {
            serde_json::json!({"op": "click", "on": name, "r": r(all, name)}).to_string()
        };
        steps(&[on("Appearance"), on("Dark")])
    });
    stage.send(submit("Show me how to turn on dark mode"));
    let turn = |wanted: u32| move |e: &UiEvent| matches!(e, UiEvent::YourTurn { number, .. } if *number == wanted);
    stage.until("the first step", turn(1)).await;
    assert_eq!(stage.system.watching(), 0);
    stage.mac.by_hand("Appearance", |_| {});
    let events = stage.until("the second step", turn(2)).await;
    assert!(events.iter().any(is_phase(Phase::Thinking)));
    assert_eq!((stage.system.watching(), stage.mac.inputs()), (0, 0));
    assert!(stage.sheet.marks() > 0);
    stage.send(UiCommand::Stop);
    assert_eq!(stage.sheet.marks(), 0, "within the call");
    let events = stage.until("rest", is_phase(Phase::Resting)).await;
    assert!(events.contains(&UiEvent::Lesson { on: false }));
}

/// A routine that presses the button of [`list`] once, and is due now.
fn due_routine() -> serde_json::Value {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let clock = || {
        let now = std::process::Command::new("/bin/date")
            .arg("+%H:%M")
            .output();
        String::from_utf8(now.unwrap().stdout).unwrap()
    };
    // At the end of the day its time would be over before the app is ready.
    while clock().trim() == "23:59" {
        std::thread::sleep(Duration::from_secs(1));
    }
    serde_json::json!([{
        "id": "k1", "name": "Turn the page", "say": ["go to the page after ", 0], "gaps": ["one"],
        "acts": [
            {"op": "open", "app": "com.apple.Notes", "name": "Notes"},
            {"op": "click", "at": {"role": "button", "name": ["Next"]}},
        ],
        "proofs": [], "done": ["Turned the page"],
        "schedule": {
            "days": [0, 1, 2, 3, 4, 5, 6], "at": clock().trim(),
            "values": ["two"], "handled": now - 3_600,
        },
    }])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_routine_runs_when_its_time_has_come_and_nobody_is_there() {
    let mut stage = Stage::with_routines(&due_routine(), list, held());
    stage.mac.on(|input, m| {
        matches!(input, Input::Click { .. }).then(|| {
            m.window().info.title.push('.');
            Ok(Effect::Confirmed {
                detail: "the window changed".into(),
            })
        })
    });
    let events = stage
        .until(
            "the press",
            |e| matches!(e, UiEvent::Step { label, ok: Some(true), .. } if label.contains("Next")),
        )
        .await;
    assert!(events.contains(&UiEvent::Transcript {
        committed: "go to the page after two".into(),
        tentative: String::new(),
        done: true,
    }));
    assert_eq!(stage.system.watching(), 1, "taking over works as always");
    let routines = stage.with(|b| b.routines().unwrap()).await;
    let next = routines[0].next.unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    assert!(next > now.as_secs() + 3_600, "not again today");
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_leaves_nothing_on_the_screen() {
    let mut stage = busy(held()).await;
    let mark = Mark {
        id: 1,
        at: marks::Anchor::Window,
        shape: marks::Shape::Circle,
        note: String::new(),
        number: None,
        is_step: false,
    };
    stage.sheet.draw(vec![mark]);
    stage
        .until("a drawing", |e| *e == UiEvent::Drawing { on: true })
        .await;
    stage.send(UiCommand::Stop);
    assert_eq!(stage.sheet.marks(), 0, "within the call");
    stage
        .until("a clean screen", |e| *e == UiEvent::Drawing { on: false })
        .await;
}

/// Every app may be used, and the list says so. Only password managers begin as an exception.
#[tokio::test(flavor = "multi_thread")]
async fn apps_are_allowed_unless_they_are_password_managers() {
    let stage = Stage::new(
        |m| {
            note(m);
            m.open("Vault", "All items", vec![]);
            m.open("App", "Something new", vec![]);
        },
        held(),
    );
    let apps = stage.with(|b| b.apps()).await;
    let rule = |name: &str| apps.iter().find(|a| a.name == name).unwrap().rule;
    assert_eq!(
        (rule("Notes"), rule("App")),
        (AppRule::Allow, AppRule::Allow)
    );
    assert_eq!(rule("Vault"), AppRule::Never);
}

/// The same request under each setting, changed while the app runs.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_is_asked_as_often_as_they_chose() {
    let mut stage = Stage::new(rig::mac::draft, held());
    stage.always(|all| {
        let sent = all.lines().rev().find(|l| l.starts_with("RESULT ")) == Some("RESULT 1/1 ok");
        if sent {
            steps(&[op("ask", "question", "Anything else?")])
        } else {
            steps(&[click(&r(all, "Send"))])
        }
    });
    for (n, (ask_me, told, asked)) in [
        (AskMe::Never, false, false),
        (AskMe::Surprises, true, false),
        (AskMe::Always, false, true),
    ]
    .into_iter()
    .enumerate()
    {
        stage.settings(Settings { ask_me, ..held() }).await;
        stage.send(submit("send this to sam"));
        let events = stage
            .until("an answer to wait for", |e| {
                matches!(e, UiEvent::Question { .. } | UiEvent::ApprovalNeeded { .. })
            })
            .await;
        let has = |test: fn(&UiEvent) -> bool| events.iter().any(test);
        assert_eq!(
            has(|e| matches!(e, UiEvent::HeadsUp { .. })),
            told,
            "{ask_me:?}"
        );
        assert_eq!(
            has(|e| matches!(e, UiEvent::ApprovalNeeded { .. })),
            asked,
            "{ask_me:?}"
        );
        assert_eq!(stage.mac.inputs(), (n + 1).min(2), "{ask_me:?}");
        stage.send(UiCommand::Stop);
        stage.until("rest", is_phase(Phase::Resting)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_hand_on_the_mouse_counts_during_a_heads_up() {
    let mut stage = Stage::new(rig::mac::draft, held());
    stage.always(|all| steps(&[click(&r(all, "Send"))]));
    stage.send(submit("send this to sam"));
    stage
        .until("the heads-up", |e| matches!(e, UiEvent::HeadsUp { .. }))
        .await;
    assert_eq!(stage.system.watching(), 1, "somebody is watching for it");
    stage.live.take_over();
    stage
        .until("the end of it", |e| {
            matches!(
                e,
                UiEvent::HeadsUpOver {
                    went_ahead: false,
                    ..
                }
            )
        })
        .await;
    stage.until("letting go", is_phase(Phase::Yielded)).await;
    assert_eq!(stage.mac.inputs(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_the_app_leaves_nothing_running_and_nothing_on_disk() {
    let stage = Stage::without_model(note, held());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage
        .with(|b| b.set_app_rule("com.apple.Notes", AppRule::Allow).unwrap())
        .await;
    stage.press();
    stage.recording(true).await;
    stage.with(|b| b.erase().unwrap()).await;
    assert_eq!(stage.engines.running(), 0);
    assert!(!stage.person.lock().unwrap().recording);
    assert_eq!(stage.files_left(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_result_leaves_the_screen_by_itself_unless_something_new_begins() {
    let mut stage = Stage::new(note, held());
    stage.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    stage.send(submit("open Notes"));
    let events = stage
        .until("the result", |e| matches!(e, UiEvent::Finished { .. }))
        .await;
    assert!(
        is_phase(Phase::Done)(&events[events.len() - 2]),
        "{events:#?}"
    );
    stage.until("rest", is_phase(Phase::Resting)).await;
    assert_eq!(stage.heard(), [Cue::Sent]);
}

// What a reviewer tried.

/// The recogniser finishes on its own thread, so its last words can already be on their way when the person stops.
#[tokio::test(flavor = "multi_thread")]
async fn words_that_were_on_their_way_when_the_person_stopped_start_nothing() {
    let late = || VoiceEvent::Final {
        text: "write hello in the note".into(),
    };
    let stage = Stage::new(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.press();
    stage.recording(true).await;
    stage.send(UiCommand::Stop);
    stage.hear(late());
    wait(400).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Resting, 0));

    // Words of the tour, when the person leaves it in the middle of a sentence.
    stage.send(UiCommand::Practice { on: true });
    stage.send(UiCommand::StartListening);
    stage.recording(true).await;
    stage.send(UiCommand::Practice { on: false });
    stage.hear(late());
    wait(400).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Resting, 0));

    // Nor may they join what the person typed instead.
    stage.press();
    stage.recording(true).await;
    stage.send(submit("tell me about this note"));
    stage.hear(late());
    stage.when("the request", |s| s.asked() > 0).await;
    wait(200).await;
    assert_eq!((stage.phase(), stage.asked()), (Phase::Asking, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_the_work_in_every_state() {
    for state in ["thinking", "driving", "asking", "yielded", "listening"] {
        let mut stage = busy(held()).await;
        match state {
            "thinking" => {
                stage.always(|_| {
                    std::thread::sleep(Duration::from_millis(400));
                    steps(&[op("ask", "question", "What now?")])
                });
                wait(150).await;
            }
            "asking" => {
                stage.always(|_| steps(&[op("ask", "question", "What now?")]));
                stage.until(state, is_phase(Phase::Asking)).await;
            }
            "yielded" => {
                stage.live.take_over();
                stage.until(state, is_phase(Phase::Yielded)).await;
            }
            "listening" => {
                stage.press();
                stage.recording(true).await;
            }
            _ => {}
        }
        stage.send(UiCommand::Stop);
        stage.until(state, is_phase(Phase::Resting)).await;
        stage.recording(false).await;
        assert_eq!(stage.landed(300).await, 0, "{state}");
        assert_eq!(stage.phase(), Phase::Resting, "{state}");
        assert_eq!(stage.system.watching(), 0, "{state}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_in_the_middle_of_things_leaves_nothing_running() {
    let stage = busy(held()).await;
    stage.with(|b| b.shutdown(Duration::from_secs(3))).await;
    assert_eq!(stage.engines.running(), 0);
    assert_eq!(stage.landed(300).await, 0);

    // While the model is still being loaded.
    let stage = Stage::new(note, held());
    stage.send(submit("change it"));
    stage.when("a start", |s| s.engines.started() == 1).await;
    stage.with(|b| b.shutdown(Duration::from_secs(3))).await;
    wait(200).await;
    assert_eq!((stage.engines.started(), stage.engines.running()), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_gives_up_in_the_middle_of_a_task_ends_it_and_can_be_started_again() {
    let mut stage = busy(held()).await;
    stage.engines.report(Status::Failed {
        reason: "exit code 9".into(),
    });
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "I could not wake up"),
        "{events:#?}"
    );
    assert_eq!(stage.landed(200).await, 0);
    assert_eq!(stage.engines.running(), 0, "its memory is free");

    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(UiCommand::Resume);
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert_eq!((stage.engines.started(), stage.engines.running()), (2, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forbidden_app_is_left_at_once_even_in_the_middle_of_a_task() {
    let stage = busy(held()).await;
    stage
        .with(|b| b.set_app_rule("com.apple.Notes", AppRule::Never).unwrap())
        .await;
    assert_eq!(stage.landed(300).await, 0);
}

/// As long as the key is down the person is not finished, whatever the setting says about listening.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_shortcut_talks_for_as_long_as_it_is_held() {
    let mut stage = Stage::new(note, Settings::default());
    stage.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "Notes is open".into(),
        }))
    });
    stage.press();
    wait(350).await;
    stage.hold();
    stage.recording(true).await;
    speak(&stage.person, "open notes").await;
    // Much longer than any pause at the end of a sentence.
    wait(3_500).await;
    assert_eq!(stage.phase(), Phase::Listening);
    assert!(stage.person.lock().unwrap().recording);
    stage.let_go();
    stage.recording(false).await;
    stage
        .until("the end", |e| matches!(e, UiEvent::Finished { .. }))
        .await;
}

/// Waiting for the name is nothing that Tip does for somebody, and hearing it is the same as the shortcut.
#[tokio::test(flavor = "multi_thread")]
async fn the_name_begins_a_request_like_the_shortcut() {
    let mut stage = Stage::new(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.hear(VoiceEvent::NameWatch { on: true });
    stage.hear(VoiceEvent::Mic { open: true });
    stage
        .until("the open microphone", |e| {
            *e == UiEvent::Microphone { open: true }
        })
        .await;
    wait(100).await;
    assert_eq!(stage.phase(), Phase::Resting);
    stage.hear(VoiceEvent::NameWatch { on: false });
    stage.hear(VoiceEvent::Called);
    stage
        .until(
            "the open hollow",
            |e| matches!(e, UiEvent::Phase { phase, .. } if *phase == Phase::Listening),
        )
        .await;
    stage.hear(VoiceEvent::Language {
        code: "en-US".into(),
    });
    stage.hear(VoiceEvent::Final {
        text: "change it".into(),
    });
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    let is_asked = stage.engines.started() == 1;
    assert!(is_asked, "the engine was woken for it");
}

/// AUTONOMY.md, "For everyone": Tip checks and repairs what he runs on, and nobody hears about it.
#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_model_is_repaired_without_a_question() {
    let mut stage = Stage::without_model(note, held());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage.with(|b| b.shutdown(Duration::from_secs(2))).await;
    stage.rewrite_tiny(true);

    let mut again = stage.restart().await;
    again.failed_download("tiny").await;
    again.download("tiny", ModelState::Ready).await;
    assert_eq!(again.downloads(), 1);
    again.always(|_| steps(&[op("ask", "question", "What now?")]));
    again.send(submit("change it"));
    again
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
}

/// Whoever clears out their disk is offered the one button again, and not a Tip who seems well and cannot think.
#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_somebody_has_deleted_is_offered_again() {
    let mut stage = Stage::without_model(note, held());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage.with(|b| b.shutdown(Duration::from_secs(2))).await;
    stage.delete_models();

    let mut again = stage.restart().await;
    let tiny = again
        .with(|b| b.models().into_iter().find(|m| m.id == "tiny").unwrap())
        .await;
    assert_eq!((tiny.state, tiny.active), (ModelState::Available, false));
    assert_eq!(again.downloads(), 0, "that takes a yes");
    again
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    again.download("tiny", ModelState::Ready).await;
    again.when("the engine", |s| s.engines.running() == 1).await;
}

/// They pressed the one button there is, and quitting in between is no reason to ask for it again.
#[tokio::test(flavor = "multi_thread")]
async fn settling_in_goes_on_after_a_restart() {
    let mut stage = Stage::without_model(note, held());
    stage.hub_is_slow(true);
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Downloading).await;
    wait(100).await;
    stage.with(|b| b.shutdown(Duration::from_secs(2))).await;
    stage.hub_is_slow(false);

    let mut again = stage.restart().await;
    again.download("tiny", ModelState::Ready).await;
    again.when("the engine", |s| s.engines.running() == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_from_a_backup_is_checked_and_goes_back_to_work() {
    let mut stage = Stage::without_model(note, held());
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Ready).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage.with(|b| b.shutdown(Duration::from_secs(2))).await;
    stage.rewrite_tiny(false);

    let mut again = stage.restart().await;
    again.download("tiny", ModelState::Ready).await;
    assert_eq!(again.downloads(), 0);
    again.always(|_| steps(&[op("ask", "question", "What now?")]));
    again.send(submit("change it"));
    again
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_the_app_in_the_middle_of_a_download_leaves_no_file_behind() {
    let mut stage = Stage::without_model(note, held());
    stage.hub_is_slow(true);
    stage
        .with(|b| b.download_model("tiny", false).unwrap())
        .await;
    stage.download("tiny", ModelState::Downloading).await;
    wait(100).await;
    stage.with(|b| b.erase().unwrap()).await;
    wait(1_200).await;
    assert_eq!(stage.files_left(), Vec::<String>::new());
    assert_eq!(stage.phase(), Phase::Resting);
}

// Resting and waking up.

const PATIENCE: Duration = Duration::from_millis(400);

fn resting(setup: impl FnOnce(&mut rig::mac::Mac), settings: Settings) -> Stage {
    Stage::resting_after(PATIENCE, &serde_json::json!([]), setup, settings)
}

fn is_trouble(e: &UiEvent) -> bool {
    matches!(e, UiEvent::Problem { .. })
}

/// The first real evening: the window was closed, and 20 GB were held for three hours without a single request.
#[tokio::test(flavor = "multi_thread")]
async fn a_tip_that_nobody_needs_holds_no_memory_and_is_back_with_the_first_press() {
    let mut stage = resting(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("change it"));
    let is_question = |e: &UiEvent| matches!(e, UiEvent::Question { .. });
    stage.until("the question", is_question).await;
    wait(1_200).await;
    assert_eq!(stage.engines.running(), 1, "it waits for an answer");

    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
    let state = stage.with(|b| b.engine().state).await;
    assert_eq!(state, EngineState::Stopped, "which is no failure");

    stage.speaks_from_now_on();
    let before = stage.read_ahead();
    stage.press();
    stage.recording(true).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage
        .when("the prompt", |s| s.read_ahead() == before + 1)
        .await;
    wait(1_000).await;
    assert_eq!(stage.engines.running(), 1, "somebody is about to speak");
    speak(&stage.person, "tell me about this note").await;
    stage.let_go();
    let events = stage.until("the question", is_question).await;
    let is_talk = |e: &UiEvent| matches!(e, UiEvent::Say { .. });
    assert!(!events.iter().any(|e| is_trouble(e) || is_talk(e)));
    assert_eq!((stage.engines.started(), stage.engines.most()), (2, 1));
}

/// The real engine refused this for a day, because nobody had said anything yet, and the first answer was slow.
#[tokio::test(flavor = "multi_thread")]
async fn the_fixed_part_is_read_right_after_the_very_first_start() {
    let stage = Stage::new(note, held());
    stage.with(|b| b.get_ready()).await;
    stage.when("the prompt", |s| s.read_ahead() == 1).await;
    assert_eq!(stage.asked(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn words_that_are_finished_first_are_kept_and_the_work_begins_by_itself() {
    let mut stage = resting(note, held());
    stage.engines.load_for(Duration::from_millis(1_500));
    stage.always(|all| {
        assert!(all.contains("Tell me about this note"), "{all}");
        steps(&[op("ask", "question", "What now?")])
    });
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage.let_go();
    let events = stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    let told: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            UiEvent::Say { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(told, ["I need a moment to wake up. Then I’ll go on."]);
    assert!(!events.iter().any(is_trouble), "{events:#?}");
    assert_eq!((stage.engines.started(), stage.asked()), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_while_he_wakes_up_starts_nothing_and_the_memory_goes_again() {
    let mut stage = resting(note, held());
    stage.engines.load_for(Duration::from_millis(200));
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("change it"));
    stage
        .until("the notice", |e| matches!(e, UiEvent::Say { .. }))
        .await;
    stage.send(UiCommand::Stop);
    let events = stage.until("rest", is_phase(Phase::Resting)).await;
    assert!(!events.iter().any(is_trouble), "{events:#?}");
    let is_ready = |s: &Stage| s.read_ahead() > 0;
    stage.when("the end of loading", is_ready).await;
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
    assert_eq!((stage.asked(), stage.phase()), (0, Phase::Resting));

    // The next request is a new one.
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert_eq!((stage.engines.started(), stage.engines.most()), (2, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_start_that_fails_says_what_helps_and_that_helps() {
    let mut stage = resting(note, held());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.with(|b| b.get_ready()).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
    stage.engines.refuse(true);
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage.let_go();
    let events = stage.until("the reason", is_trouble).await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "I could not wake up"),
        "{events:#?}"
    );
    assert_eq!(stage.engines.running(), 0);
    stage.engines.refuse(false);
    stage.send(UiCommand::Resume);
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lesson_holds_the_memory_for_as_long_as_it_takes() {
    let mut stage = resting(
        |m| {
            m.open("Zoom", "Zoom", vec![el("button", "Leave")]);
        },
        held(),
    );
    stage.turn(|all| {
        let r = r(all, "Leave");
        steps(&[serde_json::json!({"op": "click", "on": "Leave", "r": r}).to_string()])
    });
    stage.send(submit("Show me how to leave this meeting"));
    stage
        .until("their turn", |e| matches!(e, UiEvent::YourTurn { .. }))
        .await;
    wait(1_200).await;
    assert_eq!(stage.engines.running(), 1);
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
}

/// It may lie hours ahead. What comes after it needs a thought, so he is back in time for that.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_holds_no_memory_and_the_work_after_it_goes_on() {
    let mut stage = resting(
        |m| {
            m.open("Zoom", "Zoom", vec![el("button", "Leave")]);
        },
        held(),
    );
    stage.turn(|_| {
        steps(&[
            serde_json::json!({"op": "watch", "until": "appears", "text": "Join", "then": "go_on"})
                .to_string(),
        ])
    });
    stage.send(submit("When Join appears, ask me what to do"));
    let is_waiting = |e: &UiEvent| matches!(e, UiEvent::Waits { items } if !items.is_empty());
    stage.until("a wait", is_waiting).await;
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
    wait(1_000).await;
    assert_eq!(stage.engines.started(), 1, "nothing is asked meanwhile");
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.mac.change(|m| m.add(0, el("button", "Join")));
    let events = stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert!(!events.iter().any(is_trouble), "{events:#?}");
    assert_eq!((stage.engines.started(), stage.engines.most()), (2, 1));
}

/// It writes something new each time, so it needs the model. It is due long after the last request.
#[tokio::test(flavor = "multi_thread")]
async fn a_routine_brings_him_back_after_a_long_rest() {
    let mut routines = due_routine();
    routines[0]["acts"][1] = serde_json::json!({
        "op": "type", "at": {"role": "text_area", "name": ["Note"]}, "text": ["hello"], "mode": "replace", "origin": "anew"
    });
    let mut stage = Stage::resting_after(PATIENCE, &routines, note, held());
    stage
        .system
        .film
        .store(true, std::sync::atomic::Ordering::SeqCst);
    stage.with(|b| b.get_ready()).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage
        .when("free memory", |s| s.engines.running() == 0)
        .await;
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage
        .system
        .film
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let events = stage.until("the work", is_phase(Phase::Thinking)).await;
    assert!(!events.iter().any(is_trouble), "{events:#?}");
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage.when("a question", |s| s.asked() > 0).await;
    assert_eq!((stage.engines.started(), stage.engines.most()), (2, 1));
}
