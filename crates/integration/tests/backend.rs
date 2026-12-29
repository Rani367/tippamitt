//! The app's real backend on the real harness, voice session, epoch counter and download code. Only the Mac, the
//! microphone, the loudspeaker and the engine are pretended.

mod rig;
mod stage;

use contract::{ControlError, Effect, Guard, Input, Rect, ui::*, voice::VoiceEvent};
use engine::Status;
use rig::{
    mac::{click, el, field, note, op, steps, typing},
    speak, wait,
};
use stage::{Stage, r};
use std::time::Duration;
use tippamitt_shell::{
    backend::Backend,
    settings::{EngineMode, Pace, Settings},
    sounds::Tap,
    types::{AppRule, EngineState, ModelState, PermissionState},
};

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
    let mut stage = Stage::new(list, settings);
    stage.mac.on(|_, m| {
        m.window().info.title.push('.');
        None
    });
    stage.always(|all| steps(&[click(&r(all, "Next"))]));
    stage.send(submit("go through the list"));
    stage
        .until("the first step", |e| matches!(e, UiEvent::Landed { .. }))
        .await;
    stage
}

/// With a key that is held while speaking. `hands_free.rs` has what most people get.
fn fast() -> Settings {
    Settings {
        pace: Pace::Fast,
        hands_free: false,
        ..Settings::default()
    }
}

// Speaking.

#[tokio::test(flavor = "multi_thread")]
async fn holding_the_key_and_speaking_gets_the_work_done() {
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::new(note, fast());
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
        Settings::default(),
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

#[tokio::test(flavor = "multi_thread")]
async fn taps_are_never_played_into_an_open_microphone() {
    let mut stage = Stage::new(
        note,
        Settings {
            hands_free: true,
            ..fast()
        },
    );
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.press();
    stage.recording(true).await;
    speak(&stage.person, "tell me about this note").await;
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert_eq!(stage.taps(), [Tap::Listening], "it is still recording");
    stage.send(UiCommand::Stop);
    stage.recording(false).await;
    stage.when("the last tap", |s| s.taps().len() == 2).await;
    assert_eq!(stage.taps(), [Tap::Listening, Tap::Stopped]);
    assert!(!stage.chime.disturbed(), "a tap was recorded");
}

#[tokio::test(flavor = "multi_thread")]
async fn sounds_and_spoken_replies_follow_the_settings_at_once() {
    let mut stage = Stage::new(
        note,
        Settings {
            sounds: false,
            ..fast()
        },
    );
    stage.always(|_| steps(&[op("ask", "question", "Which note?")]));
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    assert!(stage.taps().is_empty() && stage.person.lock().unwrap().told.is_empty());
    stage.send(UiCommand::Stop);
    stage.until("rest", is_phase(Phase::Resting)).await;

    stage
        .settings(Settings {
            spoken_replies: true,
            ..fast()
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
    assert_eq!(stage.taps(), [Tap::NeedsYou]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_opens_the_microphone_again_in_hands_free_mode() {
    let mut stage = Stage::new(
        note,
        Settings {
            hands_free: true,
            ..fast()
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
            ..fast()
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
async fn a_refused_microphone_is_explained_and_can_be_tried_again() {
    let mut stage = Stage::new(note, fast());
    stage.person.lock().unwrap().refused = true;
    stage.press();
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(is_phase(Phase::Stuck)(&events[events.len() - 2]));
    assert!(matches!(
        events.last(),
        Some(UiEvent::Problem {
            permission: Some(Permission::Microphone),
            ..
        })
    ));
    stage.let_go();
    wait(300).await;
    assert_eq!(stage.phase(), Phase::Stuck, "it stays until it is read");

    stage.person.lock().unwrap().refused = false;
    stage.send(UiCommand::Resume);
    stage.recording(true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_pressed_by_mistake_leaves_nothing_on_screen() {
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::new(note, fast());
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
    let mut stage = busy(fast()).await;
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
    let stage = Stage::new(note, fast());
    stage.press();
    stage.send(UiCommand::Stop);
    wait(500).await;
    assert!(!stage.person.lock().unwrap().recording);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_hand_is_watched_for_only_while_tip_works() {
    let mut stage = busy(fast()).await;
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

#[tokio::test(flavor = "multi_thread")]
async fn a_deliberate_pace_shows_each_step_first_and_a_stop_still_wins() {
    let mut stage = busy(fast()).await;
    stage
        .settings(Settings {
            pace: Pace::Deliberate,
            ..Settings::default()
        })
        .await;
    wait(100).await;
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
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::without_model(elsewhere, fast());
    stage.send(submit("write something nice"));
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "I have no model yet"),
        "{events:#?}"
    );
    stage.send(submit("open Notes"));
    stage.until("the result", is_phase(Phase::Done)).await;
    let inputs = stage.mac.mac().inputs.clone();
    assert!(matches!(inputs[..], [Input::OpenApp { .. }]), "{inputs:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_starts_with_the_first_request_and_ends_with_the_app() {
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::new(note, fast());
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.engines.refuse(true);
    stage.send(submit("change it"));
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "My model does not start"),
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
    let mut stage = Stage::new(note, fast());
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
async fn another_mode_starts_the_engine_again_but_never_in_the_middle_of_a_task() {
    let mut stage = Stage::new(note, fast());
    let quick = Settings {
        engine_mode: EngineMode::Fast,
        ..fast()
    };
    stage.always(|_| steps(&[op("ask", "question", "What now?")]));
    stage.send(submit("change it"));
    stage
        .until("the question", |e| matches!(e, UiEvent::Question { .. }))
        .await;
    stage.settings(quick).await;
    wait(150).await;
    assert_eq!(stage.engines.modes(), [EngineMode::Steady]);

    stage.send(UiCommand::Stop);
    stage
        .when("the other mode", |s| {
            s.engines.modes() == [EngineMode::Steady, EngineMode::Fast] && s.engines.running() == 1
        })
        .await;
    assert_eq!(stage.engines.most(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mode_does_not_load_a_model_that_nobody_asked_for() {
    let stage = Stage::new(note, fast());
    stage
        .settings(Settings {
            engine_mode: EngineMode::Fast,
            ..fast()
        })
        .await;
    wait(150).await;
    assert_eq!(stage.engines.started(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_is_checked_used_and_removed_again() {
    let mut stage = Stage::without_model(note, fast());
    stage.with(|b| b.download_model("tiny").unwrap()).await;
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

#[tokio::test(flavor = "multi_thread")]
async fn a_download_can_be_paused_carried_on_and_cancelled() {
    let mut stage = Stage::without_model(note, fast());
    stage.hub_is_slow(true);
    stage.with(|b| b.download_model("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Downloading).await;
    stage.with(|b| b.pause_download("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Paused).await;
    stage.with(|b| b.download_model("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Downloading).await;
    stage.with(|b| b.cancel_download("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Available).await;
    assert_eq!(stage.files_of_models(), 0, "nothing is left behind");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_known_model_from_another_folder_is_taken_over_without_a_download() {
    let mut stage = Stage::without_model(note, fast());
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
    let mut stage = Stage::new(note, fast());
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
    let mut stage = Stage::new(note, fast());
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

/// Every app may be used, and the list says so. Only password managers begin as an exception.
#[tokio::test(flavor = "multi_thread")]
async fn apps_are_allowed_unless_they_are_password_managers() {
    let stage = Stage::new(
        |m| {
            note(m);
            m.open("Vault", "All items", vec![]);
            m.open("App", "Something new", vec![]);
        },
        fast(),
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
    let mut stage = Stage::new(rig::mac::draft, fast());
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
        stage.settings(Settings { ask_me, ..fast() }).await;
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
    let mut stage = Stage::new(rig::mac::draft, fast());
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
    let stage = Stage::without_model(note, fast());
    stage.with(|b| b.download_model("tiny").unwrap()).await;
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
    let mut stage = Stage::new(note, fast());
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
    assert_eq!(stage.taps(), [Tap::Done]);
}

// What a reviewer tried.

/// The recogniser finishes on its own thread, so its last words can already be on their way when the person stops.
#[tokio::test(flavor = "multi_thread")]
async fn words_that_were_on_their_way_when_the_person_stopped_start_nothing() {
    let late = || VoiceEvent::Final {
        text: "write hello in the note".into(),
    };
    let stage = Stage::new(note, fast());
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
        let mut stage = busy(fast()).await;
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
    let stage = busy(fast()).await;
    stage.with(|b| b.shutdown(Duration::from_secs(3))).await;
    assert_eq!(stage.engines.running(), 0);
    assert_eq!(stage.landed(300).await, 0);

    // While the model is still being loaded.
    let stage = Stage::new(note, fast());
    stage.send(submit("change it"));
    stage.when("a start", |s| s.engines.started() == 1).await;
    stage.with(|b| b.shutdown(Duration::from_secs(3))).await;
    wait(200).await;
    assert_eq!((stage.engines.started(), stage.engines.running()), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_gives_up_in_the_middle_of_a_task_ends_it_and_can_be_started_again() {
    let mut stage = busy(fast()).await;
    stage.engines.report(Status::Failed {
        reason: "exit code 9".into(),
    });
    let events = stage
        .until("the reason", |e| matches!(e, UiEvent::Problem { .. }))
        .await;
    assert!(
        matches!(events.last(), Some(UiEvent::Problem { title, .. }) if title == "My model does not start"),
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
    let stage = busy(fast()).await;
    stage
        .with(|b| b.set_app_rule("com.apple.Notes", AppRule::Never).unwrap())
        .await;
    assert_eq!(stage.landed(300).await, 0);
}

/// After setup the network is only used when the person asks for a download.
#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_model_is_reported_and_never_downloaded_again_unasked() {
    let mut stage = Stage::without_model(note, fast());
    stage.with(|b| b.download_model("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Ready).await;
    stage.when("the engine", |s| s.engines.running() == 1).await;
    stage.with(|b| b.shutdown(Duration::from_secs(2))).await;
    stage.rewrite_tiny(true);

    let mut again = stage.restart().await;
    again.failed_download("tiny").await;
    wait(300).await;
    assert_eq!(again.downloads(), 0, "nobody asked for it");
    let models = again.with(|b| b.models()).await;
    let tiny = models.iter().find(|m| m.id == "tiny").unwrap();
    assert_eq!(tiny.state, ModelState::Failed);

    again.with(|b| b.download_model("tiny").unwrap()).await;
    again.download("tiny", ModelState::Ready).await;
    assert_eq!(again.downloads(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_from_a_backup_is_checked_and_goes_back_to_work() {
    let mut stage = Stage::without_model(note, fast());
    stage.with(|b| b.download_model("tiny").unwrap()).await;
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
    let mut stage = Stage::without_model(note, fast());
    stage.hub_is_slow(true);
    stage.with(|b| b.download_model("tiny").unwrap()).await;
    stage.download("tiny", ModelState::Downloading).await;
    wait(100).await;
    stage.with(|b| b.erase().unwrap()).await;
    wait(1_200).await;
    assert_eq!(stage.files_left(), Vec::<String>::new());
    assert_eq!(stage.phase(), Phase::Resting);
}
