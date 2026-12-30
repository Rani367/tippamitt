//! Requests that wait for something, while the Mac and Tip are free for others.

mod common;
use common::*;
use contract::{
    ui::{AskMe, Phase, UiCommand, UiEvent},
    voice::VoiceEvent,
    *,
};
use policy::AppRule;
use serde_json::json;
use std::time::Duration;

const ZOOM: usize = 0;
const NOTES: usize = 1;

fn watch(until: &str, text: &str, then: &str) -> String {
    json!({"op": "watch", "until": until, "text": text, "then": then}).to_string()
}
fn partial() -> String {
    json!({"op": "done", "status": "partial", "evidence": "that is all"}).to_string()
}
fn join() -> Element {
    el("button", "Join")
}
/// A meeting that has not begun, and another app.
fn lobby(m: &mut Mac) {
    m.open(
        "Zoom",
        "Zoom",
        vec![
            el("text", "The host will let you in soon"),
            el("button", "Leave"),
        ],
    );
    m.open(
        "Notes",
        "Notes",
        vec![el("button", "New Note"), field("Note", "")],
    );
}
/// Pressing the button that was waited for opens the meeting.
fn joins(rig: &Rig) {
    rig.mac.on(|input, m| {
        let Input::Click { target, .. } = input else {
            return None;
        };
        (target.name == "Join").then(|| {
            m.windows[ZOOM].info.title = "Meeting".into();
            Ok(Effect::Confirmed {
                detail: "the meeting is open".into(),
            })
        })
    });
}
/// Somebody waits for Join, and the person has gone on in Notes.
async fn waiting(words: &str, then: &'static str) -> Rig {
    waiting_with(words, then, |_| {}).await
}
async fn waiting_with(
    words: &str,
    then: &'static str,
    tune: impl FnOnce(&mut harness::Config),
) -> Rig {
    let mut rig = rig_with(lobby, tune);
    joins(&rig);
    rig.turn(move |_| steps(&[watch("appears", "Join", then)]));
    rig.say(words);
    assert_eq!(rig.waits().await.len(), 1);
    rig.phase(Phase::Done).await;
    rig.when("it is watched", |r| r.mac.watchers() == 1).await;
    rig.mac.mac().front = NOTES;
    rig
}
fn appears(rig: &Rig) {
    rig.mac.change(|m| m.add(ZOOM, join()));
}
fn clicks(rig: &Rig) -> Vec<String> {
    let m = rig.mac.mac();
    let clicked = m.inputs.iter().filter_map(|i| match i {
        Input::Click { target, .. } => Some(target.name.clone()),
        _ => None,
    });
    clicked.collect()
}
fn has_said(rig: &Rig, wanted: impl Fn(&UiEvent) -> bool) -> bool {
    rig.seen.iter().any(wanted)
}

#[tokio::test(flavor = "multi_thread")]
async fn it_clicks_what_appears_behind_other_windows_and_needs_no_model() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    let words = rig.seen.iter().find_map(|e| match e {
        UiEvent::Waits { items } => Some(items[0].words.clone()),
        _ => None,
    });
    assert_eq!(words.unwrap(), "I’ll click “Join” when it appears in Zoom");
    assert!(
        !has_said(&rig, |e| matches!(e, UiEvent::Finished { .. })),
        "nothing is finished yet"
    );
    rig.seen.clear();
    appears(&rig);
    assert_eq!(rig.happened().await, "Click Join when it appears");
    assert!(rig.waits().await.is_empty());
    assert_eq!(
        rig.finished().await,
        ("Clicked “Join” in Zoom".into(), true)
    );
    assert_eq!(rig.mac.mac().front, NOTES, "their window stays in front");
    assert_eq!(rig.model.turn_count(), 1);
    assert!(
        !has_said(&rig, |e| matches!(
            e,
            UiEvent::Phase {
                phase: Phase::Driving | Phase::Thinking,
                ..
            } | UiEvent::Aim { .. }
        )),
        "nobody's hand on the mouse is a takeover here"
    );
    rig.when("nobody looks on any more", |r| r.mac.watchers() == 0)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_these_very_words_count() {
    let rig = waiting("Click Join when it appears", "click").await;
    rig.mac
        .change(|m| m.add(ZOOM, el("button", "Join and pay €5")));
    rig.mac.change(|m| {
        let mut join = join();
        join.states.disabled = true;
        m.add(ZOOM, join);
    });
    rig.quiet().await;
    assert!(clicks(&rig).is_empty());
    rig.mac.change(|m| m.named("Join").states.disabled = false);
    rig.when("it can be used", |r| clicks(r) == ["Join"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_window_of_the_app_counts_as_well() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    rig.mac.change(|m| {
        m.open("Zoom", "Invitation", vec![join()]);
    });
    assert!(rig.finished().await.1);
    assert_eq!(clicks(&rig), ["Join"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_works_where_nothing_tells_of_changes() {
    let mut rig = rig(|m| {
        lobby(m);
        m.is_silent = true;
    });
    joins(&rig);
    rig.turn(|_| steps(&[watch("appears", "Join", "tell")]));
    rig.say("Tell me when I can join");
    rig.waits().await;
    rig.mac.mac().add(ZOOM, join());
    assert_eq!(
        rig.finished().await,
        ("“Join” appeared in Zoom".into(), true)
    );
    assert!(clicks(&rig).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn another_task_runs_meanwhile_and_neither_gains_words_from_the_other() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    // Between two turns of the other task.
    let mac = rig.mac.clone();
    rig.turn(move |v| {
        mac.change(|m| m.add(ZOOM, join()));
        steps(&[typing(&v.r("Note"), "Milk")])
    });
    rig.turn(|v| {
        // By now it is clicked, and the model of this task hears nothing of it.
        assert!(!v.last.contains("Join"), "{}", v.last);
        std::thread::sleep(Duration::from_millis(60));
        steps(&[typing(&v.r("Note"), " and bread")])
    });
    rig.turn(|_| steps(&[partial()]));
    rig.say("Make a note called Milk");
    assert_eq!(rig.finished().await.0, "that is all");
    assert_eq!(clicks(&rig), ["Join"], "at once, and not after the task");
    let began = std::time::Instant::now();
    assert_eq!(rig.happened().await, "Click Join when it appears");
    assert!(
        began.elapsed() > Duration::from_millis(80),
        "the other result has to be read first"
    );
    assert_eq!(rig.finished().await.0, "Clicked “Join” in Zoom");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_result_that_is_owed_comes_as_soon_as_the_other_is_put_away() {
    let mut rig = waiting_with("Tell me when I can join", "tell", |c| {
        c.pace.result = Duration::from_secs(60);
    })
    .await;
    let mac = rig.mac.clone();
    rig.turn(move |_| {
        mac.change(|m| m.add(ZOOM, join()));
        steps(&[partial()])
    });
    rig.say("Look at my notes");
    rig.finished().await;
    rig.quiet().await;
    assert!(rig.events.try_recv().is_ok(), "the phase");
    assert!(rig.events.try_recv().is_err(), "nothing else yet");
    rig.handle.command(UiCommand::Dismiss);
    assert_eq!(rig.happened().await, "Tell me when I can join");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_goes_on_with_the_rest_once_the_hands_rest() {
    let mut rig = waiting(
        "When Join appears, open the chat and then say hello",
        "go_on",
    )
    .await;
    rig.mac.mac().entry = Some(Entry {
        since_key: Duration::ZERO,
        since_touch: Duration::ZERO,
        ..Entry::default()
    });
    rig.turn(|v| {
        assert!(
            v.last
                .contains("what you waited for has happened: \"“Join” appeared in Zoom\""),
            "{}",
            v.last
        );
        assert!(v.last.contains("TASK \"When Join appears"), "{}", v.last);
        steps(&[partial()])
    });
    appears(&rig);
    rig.quiet().await;
    assert_eq!(rig.model.turn_count(), 1, "they are typing");
    rig.mac.mac().entry = None;
    rig.happened().await;
    assert_eq!(rig.finished().await.0, "that is all");
    assert_eq!(rig.mac.mac().front, ZOOM);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_click_with_more_to_do_after_it_goes_on_with_the_model() {
    let mut rig = waiting("Click Join when it appears and mute me", "click").await;
    rig.turn(|v| {
        assert!(v.last.contains("Clicked “Join” in Zoom"), "{}", v.last);
        assert!(v.last.contains("Done before: \"Click"), "{}", v.last);
        steps(&[partial()])
    });
    appears(&rig);
    assert_eq!(rig.finished().await.0, "that is all");
    assert_eq!(clicks(&rig), ["Join"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_during_work_ends_every_wait_and_closing_the_hollow_does_not() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    rig.handle.command(UiCommand::StartListening);
    rig.phase(Phase::Listening).await;
    rig.handle.command(UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    rig.say("never mind");
    rig.phase(Phase::Resting).await;
    assert_eq!(rig.mac.watchers(), 1, "opened by accident");

    rig.always(|_| {
        std::thread::sleep(Duration::from_millis(20));
        steps(&[op("wait_for", "text", "nothing")])
    });
    rig.say("Look at my notes");
    rig.phase(Phase::Thinking).await;
    rig.handle.command(UiCommand::Stop);
    assert!(rig.waits().await.is_empty());
    rig.phase(Phase::Resting).await;
    appears(&rig);
    rig.quiet().await;
    assert!(clicks(&rig).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_can_be_given_up_in_words_with_a_button_or_by_a_rule() {
    let ways: [fn(&mut Rig); 4] = [
        |r| r.say("stop"),
        |r| r.say("stop waiting"),
        |r| {
            let id = r.seen.iter().find_map(|e| match e {
                UiEvent::Waits { items } => Some(items[0].id.clone()),
                _ => None,
            });
            r.handle.command(UiCommand::StopWaiting { id: id.unwrap() });
        },
        |r| r.handle.set_rule("test.Zoom", AppRule::Never),
    ];
    for (i, way) in ways.into_iter().enumerate() {
        let mut rig = waiting("Click Join when it appears", "click").await;
        way(&mut rig);
        assert!(rig.waits().await.is_empty(), "way {i}");
        appears(&rig);
        rig.quiet().await;
        assert!(clicks(&rig).is_empty(), "way {i}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_waiting_leaves_the_work_in_hand_alone() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    let handle = rig.handle.clone();
    rig.turn(move |v| {
        handle.command(UiCommand::Submit {
            text: "stop waiting".into(),
        });
        std::thread::sleep(Duration::from_millis(20));
        steps(&[typing(&v.r("Note"), "Milk"), partial()])
    });
    rig.say("Make a note called Milk");
    assert!(rig.waits().await.is_empty());
    assert_eq!(rig.finished().await.0, "that is all");
    assert_eq!(rig.model.turn_count(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn something_final_is_announced_when_it_comes_and_can_be_called_off() {
    let shop = |m: &mut Mac| {
        m.open("Shop", "Lamp", vec![el("text", "Sold out")]);
        m.open("Notes", "Notes", vec![field("Note", "")]);
    };
    for objects in [false, true] {
        let mut rig = rig_with(shop, |c| c.pace.heads_up = Duration::from_millis(100));
        rig.turn(|_| steps(&[watch("appears", "Buy now", "click")]));
        rig.say("Buy the lamp as soon as it is back in stock");
        rig.waits().await;
        rig.mac.mac().front = 1;
        rig.mac.change(|m| m.add(0, el("button", "Buy now")));
        let (id, line) = rig.heads_up().await;
        assert!(line.contains("Buy"), "{line}");
        assert!(clicks(&rig).is_empty());
        if objects {
            rig.handle.command(UiCommand::Stop);
        }
        assert_eq!(rig.over(&id).await, !objects);
        if objects {
            assert!(rig.waits().await.is_empty());
            rig.quiet().await;
            assert!(clicks(&rig).is_empty());
        } else {
            rig.happened().await;
            rig.finished().await;
            assert_eq!(clicks(&rig), ["Buy now"]);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_who_wants_to_be_asked_is_asked() {
    let mut rig = rig_with(
        |m| {
            m.open("Shop", "Lamp", vec![el("text", "Sold out")]);
        },
        |c| c.ask_me = AskMe::Always,
    );
    rig.turn(|_| steps(&[watch("appears", "Buy now", "click")]));
    rig.say("Buy the lamp as soon as it is back in stock");
    rig.waits().await;
    rig.mac.change(|m| m.add(0, el("button", "Buy now")));
    let card = rig.card().await;
    rig.decline(&card.id);
    let (summary, verified) = rig.finished().await;
    assert!(!verified && summary.contains("You said no"), "{summary}");
    assert!(clicks(&rig).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_clicks_while_the_task_in_hand_waits_for_an_answer() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    rig.turn(|_| steps(&[op("ask", "question", "Which note?")]))
        .turn(|v| {
            assert!(v.all.contains("ANSWER \"Milk\""), "{}", v.all);
            steps(&[partial()])
        });
    rig.say("Open the note");
    let id = rig
        .until("a question", |e| match e {
            UiEvent::Question { id, .. } => Some(id.clone()),
            _ => None,
        })
        .await;
    appears(&rig);
    rig.when("it is clicked", |r| clicks(r) == ["Join"]).await;
    rig.handle.command(UiCommand::Answer {
        id,
        text: "Milk".into(),
    });
    assert_eq!(rig.finished().await.0, "that is all");
    rig.happened().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_clicks_while_the_person_has_the_mac_and_gives_nothing_back_to_the_task() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    rig.always(|v| steps(&[typing(&v.r("Note"), ".")]));
    rig.say("Fill my notes with dots");
    rig.when("it works", |r| r.mac.inputs() > 2).await;
    rig.mac.live.take_over();
    rig.phase(Phase::Yielded).await;
    let before = rig.mac.inputs();
    appears(&rig);
    rig.when("it is clicked", |r| clicks(r) == ["Join"]).await;
    rig.quiet().await;
    assert_eq!(rig.mac.inputs(), before + 1, "the task stays where it is");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_says_comes_before_what_has_come() {
    let mut rig = waiting("Tell me when I can join", "tell").await;
    rig.handle.voice(VoiceEvent::Mic { open: true });
    rig.phase(Phase::Listening).await;
    appears(&rig);
    rig.quiet().await;
    rig.turn(|_| steps(&[partial()]));
    rig.hear("Look at my notes", true);
    assert_eq!(rig.finished().await.0, "that is all");
    assert!(!has_said(&rig, |e| matches!(e, UiEvent::Happened { .. })));
    rig.happened().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn gone_needs_two_looks_and_something_to_go() {
    let export = |m: &mut Mac| {
        m.open(
            "Film",
            "Harbour",
            vec![el("text", "Exporting"), el("button", "Play")],
        );
    };
    let mut rig = rig_with(export, |c| c.pace.second_look = Duration::from_millis(80));
    rig.turn(|_| steps(&[watch("gone", "Importing", "tell")]))
        .turn(|v| {
            assert!(
                v.last.contains("\"Importing\" is not there now"),
                "{}",
                v.last
            );
            steps(&[watch("gone", "Exporting", "tell")])
        });
    rig.say("Tell me when the export is finished");
    rig.waits().await;
    rig.when("it is watched", |r| r.mac.watchers() == 1).await;
    // A page that draws itself again.
    rig.mac
        .change(|m| m.windows[0].elements[0].name = String::new());
    tokio::time::sleep(Duration::from_millis(20)).await;
    rig.mac
        .change(|m| m.windows[0].elements[0].name = "Exporting".into());
    rig.quiet().await;
    assert!(rig.mac.watchers() == 1);
    rig.mac.change(|m| {
        m.windows[0].elements.remove(0);
    });
    assert_eq!(
        rig.finished().await,
        ("“Exporting” is gone in Film".into(), true)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_in_a_chat_is_a_change_and_the_persons_own_typing_is_none() {
    let mut rig = rig(|m| {
        m.open(
            "Messages",
            "Dana",
            vec![el("text", "See you"), field("Message", "")],
        );
    });
    rig.turn(|_| steps(&[watch("changes", "", "tell")]));
    rig.say("Tell me when Dana answers");
    rig.waits().await;
    rig.when("it is watched", |r| r.mac.watchers() == 1).await;
    rig.mac
        .change(|m| m.named("Message").value = Some("I am".into()));
    rig.quiet().await;
    assert_eq!(rig.mac.watchers(), 1);
    rig.mac
        .change(|m| m.add(0, el("text", "Thursday works for me")));
    assert_eq!(
        rig.finished().await.0,
        "New in Messages: “Thursday works for me”"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_that_is_closed_ends_the_wait_without_a_claim() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    rig.mac.close(1);
    let (summary, verified) = rig.finished().await;
    assert!(!verified, "{summary}");
    assert_eq!(summary, "Zoom was closed while I waited for “Join”");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_meeting_that_opens_after_its_lobby_has_closed_is_found() {
    let rig = waiting("Click Join when it appears", "click").await;
    let mac = &rig.mac;
    mac.mac()
        .open("Zoom", "Chat", vec![el("text", "Hello everyone")]);
    mac.close(1);
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Nobody tells of this one.
    mac.mac().open("Zoom", "Meeting", vec![join()]);
    rig.when("it is clicked", |r| clicks(r) == ["Join"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_on_another_desktop_is_not_closed() {
    let rig = waiting("Click Join when it appears", "click").await;
    let zoom = WindowRef(1);
    rig.mac.change(|m| {
        m.closed.insert(zoom);
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(rig.mac.watchers(), 1);
    rig.mac.change(|m| {
        m.closed.clear();
        m.add(ZOOM, join());
    });
    rig.when("it is clicked", |r| clicks(r) == ["Join"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn behind_the_lock_screen_nothing_counts_as_closed() {
    let rig = waiting("Click Join when it appears", "click").await;
    rig.mac.change(|m| {
        m.closed.insert(WindowRef(1));
        m.entry = Some(Entry {
            protected: true,
            ..Entry::default()
        });
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    rig.mac.change(|m| {
        m.closed.clear();
        m.entry = None;
        m.add(ZOOM, join());
    });
    rig.when("it goes on after that", |r| clicks(r) == ["Join"])
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_needs_no_model_and_its_end_is_told_as_it_was() {
    for (state, share, wanted) in [
        (
            Loading::Finished,
            1.0,
            ("Xcode.dmg has finished downloading", true),
        ),
        (
            Loading::Ended,
            0.637,
            ("The download of Xcode.dmg stopped at 63%", false),
        ),
    ] {
        let mut rig = rig(|m| {
            lobby(m);
            m.downloads = vec![loading("Xcode.dmg", 0.2, Loading::Running)];
        });
        rig.say("Tell me when the download is done");
        assert_eq!(
            rig.waits().await[0].words,
            "I’ll tell you when the download is done"
        );
        rig.mac.download("Xcode.dmg", 0.5, Loading::Running);
        rig.mac.download("Xcode.dmg", share, state);
        assert_eq!(rig.finished().await, (wanted.0.into(), wanted.1));
        assert_eq!(rig.model.turn_count(), 0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_download_that_was_named_counts() {
    let mut rig = rig(|m| {
        lobby(m);
        m.downloads = vec![
            loading("Xcode.dmg", 0.2, Loading::Running),
            loading("holiday.zip", 0.2, Loading::Running),
        ];
    });
    rig.turn(|_| steps(&[watch("download", "holiday", "tell")]));
    rig.say("Say something once the holiday pictures are here");
    rig.waits().await;
    rig.mac.download("Xcode.dmg", 1.0, Loading::Finished);
    rig.mac.download("holiday.zip", 1.0, Loading::Finished);
    assert_eq!(
        rig.finished().await.0,
        "holiday.zip has finished downloading"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_download_the_model_looks_for_another_way() {
    let mut rig = rig(lobby);
    rig.turn(|v| {
        assert!(v.last.contains("no download is running"), "{}", v.last);
        steps(&[partial()])
    });
    rig.say("Tell me when the download is done");
    rig.finished().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_makes_no_sense_to_wait_for_is_said_at_once() {
    let mut rig = rig(lobby);
    rig.turn(|_| steps(&[watch("gone", "Leave", "click")]))
        .turn(|v| {
            assert!(v.last.contains("only something that appears"), "{}", v.last);
            steps(&[watch("appears", "The host", "tell")])
        })
        .turn(|v| {
            assert!(v.last.contains("is there already"), "{}", v.last);
            // What can be clicked now is clicked now.
            steps(&[watch("appears", "Leave", "click")])
        });
    rig.mac.on(|input, _| {
        let is_it = matches!(input, Input::Click { target, .. } if target.name == "Leave");
        is_it.then(|| {
            Ok(Effect::Confirmed {
                detail: "left".into(),
            })
        })
    });
    rig.say("Click Leave when it appears");
    assert_eq!(
        rig.finished().await,
        ("Clicked “Leave” in Zoom".into(), true)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn three_waits_are_enough() {
    let mut rig = rig(lobby);
    for i in 0..3 {
        rig.turn(|_| steps(&[watch("appears", "Join", "tell")]));
        rig.say("Tell me when I can join");
        assert_eq!(rig.waits().await.len(), i + 1);
        rig.phase(Phase::Done).await;
    }
    rig.turn(|_| steps(&[watch("appears", "Join", "tell")]))
        .turn(|v| {
            assert!(v.last.contains("three things already"), "{}", v.last);
            steps(&[partial()])
        });
    rig.say("Tell me when I can join");
    rig.finished().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn several_things_of_that_name_are_left_to_the_model() {
    let mut rig = waiting("Click Join when it appears", "click").await;
    rig.turn(|v| {
        assert!(v.last.contains("appeared more than once"), "{}", v.last);
        steps(&[partial()])
    });
    rig.mac.change(|m| {
        m.add(ZOOM, join());
        m.add(ZOOM, join());
    });
    rig.finished().await;
    assert!(clicks(&rig).is_empty());
}

/// "When the upload is done" comes first, whatever the model would like to begin with.
#[tokio::test(flavor = "multi_thread")]
async fn what_has_to_come_first_is_asked_about_once() {
    let window = |m: &mut Mac| {
        let all = vec![el("text", "Uploading 3 pictures"), el("button", "Archive")];
        m.open("App", "Pictures", all);
    };
    for words in [
        "when the upload is done, press Archive",
        "press Archive once the upload is done",
    ] {
        let mut rig = rig(window);
        rig.turn(|v| steps(&[click(&v.r("Archive"))]));
        rig.turn(|v| {
            assert!(
                v.last.contains("SCREEN shows \"Uploading 3 pictures\""),
                "{}",
                v.last
            );
            // It says that it has happened, and is believed.
            steps(&[click(&v.r("Archive"))])
        });
        rig.turn(|_| steps(&[op("ask", "question", "And now?")]));
        rig.say(words);
        rig.phase(Phase::Asking).await;
        assert_eq!(rig.mac.inputs(), 1, "{words}");
    }
}
