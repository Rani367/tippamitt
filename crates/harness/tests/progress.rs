//! What the model is told and offered while it works: the truth about each step, no way that leads nowhere, and a
//! moment to think when something went wrong.

mod common;
use common::*;
use contract::{
    ui::{Phase, UiCommand, UiEvent},
    *,
};
use serde_json::Value;

/// The references that the form of a request allows for an operation. `None` if it is not offered at all.
fn offered(request: &Request, op: &str) -> Option<Vec<String>> {
    let schema = request.schema.as_ref().expect("a schema");
    let steps = schema["properties"]["steps"]["items"]["anyOf"].as_array()?;
    let step = steps
        .iter()
        .find(|s| s["properties"]["op"]["const"] == op)?;
    serde_json::from_value(step["properties"]["r"]["enum"].clone()).ok()
}

/// The field that comes before the steps.
fn thought(request: &Request) -> Option<String> {
    let schema: &Value = request.schema.as_ref()?;
    let mut keys = schema["properties"].as_object()?.keys();
    keys.find(|k| *k != "say" && *k != "steps").cloned()
}

fn requests(rig: &Rig) -> Vec<Request> {
    rig.model.requests.lock().unwrap().clone()
}

fn ask(question: &str) -> String {
    steps(&[op("ask", "question", question)])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_batch_goes_on_when_the_window_changes_as_expected() {
    let mut rig = rig(|m| {
        let keys = ["1", "2", "8"].map(|k| el("button", k));
        m.open("App", "Sum", [vec![el("text", "0")], keys.into()].concat());
    });
    rig.mac.on(|input, m| {
        let Input::Click { target, .. } = input else {
            return None;
        };
        let shown = &mut m.window().elements[0].name;
        *shown = format!("{}{}", shown.trim_start_matches('0'), target.name);
        // The display is somewhere else than the key, so the executor cannot tell that one caused the other.
        Some(Ok(Effect::Unknown))
    });
    rig.turn(|v| steps(&["1", "2", "8"].map(|k| click(&v.r(k)))));
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 3/3 ok"), "{}", v.last);
        assert!(v.last.contains("text \"128\""), "{}", v.last);
        ask("What now?")
    });
    rig.say("enter 128");
    rig.phase(Phase::Asking).await;
    assert_eq!((rig.mac.inputs(), rig.model.turn_count()), (3, 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_click_on_what_is_selected_is_true_and_not_offered_again() {
    let mut rig = rig(|m| {
        m.open("App", "List", vec![el("row", "Lunch"), el("row", "Dinner")]);
        m.named("Lunch").states.selected = true;
    });
    rig.turn(|v| steps(&[click(&v.r("Lunch"))]));
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 1/1 ok"), "{}", v.last);
        assert!(v.last.contains("was selected already"), "{}", v.last);
        let way = format!("double_click {} opens it", v.r("Lunch"));
        assert!(v.last.contains(&way), "{}", v.last);
        ask("What now?")
    });
    rig.say("open lunch");
    rig.phase(Phase::Asking).await;
    let all = requests(&rig);
    assert_eq!(offered(&all[0], "click"), None, "nothing is limited yet");
    // r0 stands for what a step before brings up.
    assert_eq!(offered(&all[1], "click").unwrap(), ["r2", "r0"]);
    assert_eq!(
        offered(&all[1], "double_click").unwrap(),
        ["r1", "r2", "r0"]
    );
    assert_eq!(
        offered(&all[1], "type").unwrap(),
        ["r0"],
        "there is no field"
    );
    assert_eq!(thought(&all[1]).as_deref(), Some("think"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_is_not_asked_about_twice() {
    let mut rig = rig(draft);
    rig.turn(|v| steps(&[click(&v.r("Send"))]));
    rig.turn(|v| steps(&[click(&v.r("Send"))]));
    rig.turn(|v| {
        assert!(v.last.contains("the answer to exactly this was no"));
        ask("Shall I leave it?")
    });
    rig.say("look over this draft");
    let card = rig.card().await;
    rig.decline(&card.id);
    rig.until("the question", |e| {
        assert!(!matches!(e, UiEvent::ApprovalNeeded { .. }), "asked twice");
        matches!(e, UiEvent::Question { .. }).then_some(())
    })
    .await;
    assert!(rig.mac.mac().sent.is_empty());
    let send = &requests(&rig)[1];
    assert!(!offered(send, "click").unwrap().contains(&"r1".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_longer_requests_begin_with_a_plan() {
    let typed = |v: &View| steps(&[typing(&v.r("Note"), "a")]);
    let mut rig = rig(note);
    rig.turn(typed).turn(|_| ask("More?"));
    rig.say("write a letter");
    rig.phase(Phase::Asking).await;
    let forms: Vec<_> = requests(&rig).iter().map(thought).collect();
    assert_eq!(forms, [None, None], "a short request stays fast");

    let mut rig = self::rig(note);
    rig.turn(typed).turn(|_| ask("More?"));
    rig.say("write a letter to my aunt, then one to my uncle, and put both in the note");
    rig.phase(Phase::Asking).await;
    let forms: Vec<_> = requests(&rig).iter().map(thought).collect();
    assert_eq!(forms, [Some("plan".into()), Some("rest".into())]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_model_thought_stays_in_the_conversation() {
    let mut rig = rig(note);
    rig.turn(|v| {
        let step = typing(&v.r("Note"), "a");
        format!(r#"{{"say":"","plan":["write a {{letter}}","write [another]"],"steps":[{step}]}}"#)
    });
    rig.turn(|v| {
        assert!(v.all.contains("write [another]"), "{}", v.all);
        ask("More?")
    });
    rig.say("write two letters");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_look_says_what_there_is_and_gives_each_thing_a_ref() {
    let mut rig = rig(|m| {
        m.open("App", "Canvas", vec![]);
    });
    rig.model.look.lock().unwrap().push_back(
        r#"{"found":true,"x":250,"y":500,"shows":"A drawing with two shapes","others":[{"name":"green box","x":100,"y":100},{"name":" ","x":1,"y":1}]}"#
            .into(),
    );
    rig.turn(|_| steps(&[op("look", "what", "the blue square")]));
    rig.turn(|v| {
        assert!(
            v.last
                .contains("the picture shows \"A drawing with two shapes\"")
        );
        let line = v.last.lines().find(|l| l.ends_with("is \"green box\""));
        let r = line
            .and_then(|l| l.trim().split(' ').next())
            .expect("a ref");
        steps(&[click(r)])
    });
    rig.turn(|_| ask("Right?"));
    rig.say("click the green box");
    rig.phase(Phase::Asking).await;
    let mac = rig.mac.mac();
    let Some(Input::Click { target, .. }) = mac.inputs.first() else {
        panic!("{:?}", mac.inputs)
    };
    assert_eq!(target.point, Some(Point { x: 100.0, y: 80.0 }));
    drop(mac);
    assert_eq!(thought(&requests(&rig)[1]), None, "it found what it wanted");
}

fn login(m: &mut Mac) {
    let password = Element {
        secure: true,
        ..el("field", "Password")
    };
    m.open("Safari", "Loans", vec![password, el("button", "Sign in")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_in_is_left_to_the_person_however_the_model_goes_about_it() {
    type Way = fn(&View) -> String;
    let ways: [Way; 3] = [
        |v| steps(&[click(&v.r("Sign in"))]),
        |_| ask("Please enter your password, so that I can go on."),
        |_| {
            r#"{"say":"","steps":[{"op":"done","status":"blocked","evidence":"You need to sign in"}]}"#
                .into()
        },
    ];
    for way in ways {
        let mut rig = rig(login);
        rig.turn(way);
        rig.turn(|v| {
            assert!(v.last.contains("signing in was left to the person"));
            ask("Which book?")
        });
        rig.say("renew my book");
        rig.phase(Phase::Yielded).await;
        rig.quiet().await;
        assert_eq!((rig.mac.inputs(), rig.model.turn_count()), (0, 1));
        rig.handle.command(UiCommand::Resume);
        rig.phase(Phase::Asking).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_handed_over_once_and_then_the_button_is_just_pressed() {
    let mut rig = rig(login);
    rig.turn(|v| steps(&[click(&v.r("Sign in"))]));
    rig.turn(|v| steps(&[click(&v.r("Sign in"))]));
    rig.turn(|_| ask("Which book?"));
    rig.say("renew my book");
    rig.phase(Phase::Yielded).await;
    rig.handle.command(UiCommand::Resume);
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1, "signing in is an ordinary click");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_correction_comes_with_what_was_done_before_it() {
    let mut rig = rig(note);
    rig.turn(|v| steps(&[typing(&v.r("Note"), "blue")]));
    rig.turn(|_| ask("Is that right?"));
    rig.turn(|v| {
        let told = v.last.lines().find(|l| l.starts_with("RESULT done before"));
        let told = told.unwrap_or_else(|| panic!("{}", v.last));
        assert!(told.contains("Type 4 characters into") && told.contains("take back"));
        ask("Better?")
    });
    rig.say("write blue in the note");
    rig.phase(Phase::Asking).await;
    rig.hear("no, the other one", true);
    rig.when("the answer", |r| r.model.turn_count() == 3).await;
    rig.phase(Phase::Asking).await;
    assert_eq!(thought(&requests(&rig)[2]).as_deref(), Some("think"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_person_is_asked_once_and_then_told_what_is_in_the_way() {
    let mut rig = rig(|m| {
        m.open("App", "Panel", vec![el("button", "Refresh")]);
    });
    rig.always(|v| steps(&[click(&v.r("Refresh"))]));
    rig.say("refresh the panel");
    let (id, text) = rig
        .until("a question", |e| match e {
            UiEvent::Question { id, text } => Some((id.clone(), text.clone())),
            _ => None,
        })
        .await;
    assert!(text.contains("Click \"Refresh\""), "it says what: {text}");
    let answer = "Do just what I asked.".into();
    rig.handle.command(UiCommand::Answer { id, text: answer });
    let (summary, verified) = rig.finished().await;
    assert!(
        !verified && summary.contains("Click \"Refresh\""),
        "{summary}"
    );
    assert_eq!(
        rig.mac.inputs(),
        2,
        "the answer did not make the button work"
    );
    let told = requests(&rig).iter().any(|r| {
        r.messages
            .iter()
            .any(|m| m.text.contains("These lead nowhere here: \"click r1\""))
    });
    assert!(told);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_is_reported_with_the_name_of_its_target() {
    let mut rig = rig(|m| {
        m.open("App", "Sum", vec![el("button", "7"), el("button", "8")]);
    });
    rig.turn(|v| steps(&[click(&v.r("7"))]));
    rig.turn(|v| {
        assert!(v.last.contains("click r1 button \"7\""), "{}", v.last);
        steps(&[op("key", "keys", "shift+click")])
    });
    rig.turn(|v| {
        assert!(v.last.contains("this is not a key"), "{}", v.last);
        ask("What now?")
    });
    rig.say("press eight");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1, "no card and no input for it");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_question_is_asked_once() {
    let mut rig = rig(note);
    rig.turn(|_| ask("What is Sam's address?"));
    rig.turn(|_| ask("what is Sam's address"));
    rig.turn(|v| {
        assert!(v.last.contains("you asked that before"), "{}", v.last);
        r#"{"say":"","steps":[{"op":"done","status":"partial","evidence":"No address"}]}"#.into()
    });
    rig.say("write to sam");
    let id = rig
        .until("the question", |e| match e {
            UiEvent::Question { id, .. } => Some(id.clone()),
            _ => None,
        })
        .await;
    let text = "I do not know.".into();
    rig.handle.command(UiCommand::Answer { id, text });
    rig.until("the end", |e| {
        assert!(!matches!(e, UiEvent::Question { .. }), "asked again");
        matches!(e, UiEvent::Finished { .. }).then_some(())
    })
    .await;
}

/// A window with a list, whose button opens a form with a field that has the keyboard.
fn list_with_form(m: &mut Mac) {
    m.open("App", "People", vec![el("button", "Add")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_can_go_on_in_what_its_own_steps_open() {
    let mut rig = rig(list_with_form);
    rig.mac.on(|input, m| match input {
        Input::Click { target, .. } if target.name == "Add" => {
            let form = m.open(
                "App",
                "New person",
                vec![field("Name", ""), field("Phone", "")],
            );
            m.front = form;
            m.window().focus = m.window().elements.first().map(|e| e.r);
            Some(Ok(Effect::Unknown))
        }
        _ => None,
    });
    let ahead = |on: &str, text: &str| {
        format!(r#"{{"op":"type","on":"{on}","r":"r0","text":"{text}","mode":"insert"}}"#)
    };
    let add = steps(&[
        r#"{"op":"click","on":"Add","r":"r1"}"#.into(),
        ahead("focused", "Lee Wong"),
        // A number that was made up, with the right name.
        ahead("Phone field", "555 0134").replace("r0", "r77"),
    ]);
    rig.turn(move |_| add.clone());
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 3/3 ok"), "{}", v.last);
        steps(&[op("ask", "question", "Anything else?")])
    });
    rig.say("add Lee Wong");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.model.turn_count(), 2);
    let value = |name: &str| rig.mac.mac().named(name).value.clone();
    assert_eq!(value("Name").as_deref(), Some("Lee Wong"));
    assert_eq!(value("Phone").as_deref(), Some("555 0134"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reference_instead_of_a_name_is_not_followed_blindly() {
    let mut rig = rig(list_with_form);
    rig.turn(|_| steps(&[r#"{"op":"click","on":"r1","r":"r1"}"#.into()]));
    rig.turn(|v| {
        assert!(v.last.contains("has to be the name"), "{}", v.last);
        ask("Which one?")
    });
    rig.say("add Lee Wong");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_one_part_is_not_the_end_of_the_task() {
    let mut rig = rig(note);
    let first = |v: &View| {
        let write = typing(&v.r("Note"), "milk");
        format!(
            r#"{{"say":"","plan":["milk","bread"],"rest":"add bread","steps":[{write},{}]}}"#,
            r#"{"op":"done","status":"complete","evidence":"milk is there"}"#
        )
    };
    rig.turn(first);
    rig.turn(|v| {
        assert!(v.last.contains("still left: \"add bread\""), "{}", v.last);
        ask("Which bread?")
    });
    rig.say("write milk in the note and then also add the bread that we always buy");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.model.turn_count(), 2, "and nothing was checked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_does_not_start_all_over_again() {
    let mut rig = rig(|m| {
        note(m);
        m.open("Mail", "Inbox", vec![el("button", "Archive")]);
    });
    let all_over = || {
        let open = |app| op("open", "app", app);
        steps(&[open("Notes"), open("Mail"), op("wait_for", "text", "x")])
    };
    rig.turn(move |_| all_over());
    rig.turn(move |_| all_over());
    rig.turn(|v| {
        assert!(v.last.contains("not from the beginning"), "{}", v.last);
        ask("What now?")
    });
    rig.say("compare the two");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 3, "the second round ends at once");
    assert_eq!(thought(&requests(&rig)[2]).as_deref(), Some("think"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_fits_two_things_is_not_guessed_at() {
    let mut rig = rig(|m| {
        m.open(
            "App",
            "Shop",
            vec![el("button", "Buy"), el("button", "Buy")],
        );
    });
    rig.turn(|_| steps(&[r#"{"op":"click","on":"Buy","r":"r0"}"#.into()]));
    rig.turn(|v| {
        assert!(v.last.contains("there is no single \"Buy\""), "{}", v.last);
        steps(&[op("ask", "question", "Which one?")])
    });
    rig.say("press the button");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_a_request_names_opens_before_the_model_is_asked() {
    let mut rig = rig(|m| {
        note(m);
        m.open("Mail", "Inbox", vec![el("button", "Archive")]);
    });
    rig.turn(|v| {
        assert!(v.last.contains("app=\"Mail\""), "{}", v.last);
        steps(&[op("ask", "question", "Which one?")])
    });
    rig.say("in Mail, archive the newest message");
    rig.phase(Phase::Asking).await;
    assert_eq!((rig.mac.inputs(), rig.model.turn_count()), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_without_a_window_is_still_an_app() {
    let mut rig = rig(|m| {
        m.open("App", "Doc", vec![el("button", "Go")]);
    });
    rig.mac.on(|input, m| match input {
        Input::Click { .. } => {
            m.is_bare = true;
            Some(Ok(Effect::Unknown))
        }
        Input::Key { .. } => {
            m.is_bare = false;
            Some(Ok(Effect::Unknown))
        }
        _ => None,
    });
    rig.turn(|v| steps(&[click(&v.r("Go"))]));
    rig.turn(|v| {
        assert!(v.last.contains("no window is open"), "{}", v.last);
        steps(&[op("key", "keys", "cmd+n")])
    });
    rig.turn(|v| {
        assert!(v.last.contains("button \"Go\""), "{}", v.last);
        steps(&[op("ask", "question", "And now?")])
    });
    rig.say("close it and start again");
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_opened_on_the_way_is_not_lost() {
    let mut rig = rig(|m| {
        m.open("Notes", "Notes", vec![el("row", "Party")]);
        m.open("Mail", "Inbox", vec![el("button", "Archive")]);
        m.front = 0;
    });
    rig.mac.on(|input, m| match input {
        Input::Click { .. } => {
            m.window().elements.push(field("Text", "bring candles"));
            Some(Ok(Effect::Unknown))
        }
        _ => None,
    });
    rig.turn(|v| steps(&[click(&v.r("Party")), op("open", "app", "Mail")]));
    rig.turn(|v| {
        assert!(v.last.contains("bring candles"), "{}", v.last);
        assert!(v.last.contains("button \"Archive\""), "{}", v.last);
        ask("Whom shall I tell?")
    });
    rig.say("tell them what is in the party note");
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_reply_is_not_possible_a_third_time() {
    let mut rig = rig(|m| {
        m.open("App", "List", vec![el("row", "Lunch")]);
    });
    let again = || steps(&[op("key", "keys", "cmd+click")]);
    rig.turn(move |_| again()).turn(move |_| again());
    rig.turn(|_| ask("How?"));
    rig.say("select them all");
    rig.phase(Phase::Asking).await;
    let ops = |r: &Request| {
        let schema = r.schema.as_ref().unwrap();
        let steps = &schema["properties"]["steps"]["items"]["anyOf"];
        steps
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["properties"]["op"]["const"] == "key")
    };
    let all: Vec<bool> = requests(&rig).iter().map(ops).collect();
    assert_eq!(all, [true, true, false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thing_that_was_left_behind_is_remembered_with_its_place() {
    let mut rig = rig(|m| {
        m.open("App", "Plans", vec![el("row", "Garden")]);
        m.open("Mail", "Inbox", vec![el("row", "Lee")]);
    });
    rig.turn(|_| steps(&[op("open", "app", "Mail"), op("find", "query", "Garden")]));
    rig.turn(|v| {
        assert!(
            v.last
                .contains("\"Garden\" was seen in the window \"Plans\" before"),
            "{}",
            v.last
        );
        ask("Shall I go back?")
    });
    rig.say("tell Lee about the garden");
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_form_is_not_filled_blindly() {
    let mut rig = rig(list_with_form);
    rig.mac.on(|input, m| match input {
        Input::Click { .. } => {
            let fields = ["Name", "Company", "Phone"].map(|n| field(n, ""));
            m.front = m.open("App", "New person", fields.into());
            m.window().focus = m.window().elements.first().map(|e| e.r);
            Some(Ok(Effect::Unknown))
        }
        _ => None,
    });
    let next = |text: &str| {
        format!(r#"{{"op":"type","on":"focused","r":"r0","text":"{text}","mode":"insert"}}"#)
    };
    let add = steps(&[
        r#"{"op":"click","on":"Add","r":"r1"}"#.into(),
        next("Lee Wong"),
        next("555 0134"),
    ]);
    rig.turn(move |_| add.clone());
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 2/3 ok"), "{}", v.last);
        assert!(v.last.contains("\"Company\", r4 \"Phone\""), "{}", v.last);
        ask("Which field?")
    });
    rig.say("add Lee Wong");
    rig.phase(Phase::Asking).await;
    assert_eq!(
        rig.mac.mac().named("Name").value.as_deref(),
        Some("Lee Wong")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_button_is_not_pressed_without_end() {
    let mut rig = rig(|m| {
        m.open("App", "Shop", vec![el("button", "Add"), el("text", "")]);
    });
    rig.mac.on(|_, m| {
        // Every press changes the window, so nothing looks like a dead end.
        m.window().elements[1].name.push('x');
        Some(Ok(Effect::Unknown))
    });
    rig.always(|v| {
        if v.last.contains("10 times in a row") {
            ask("Is that enough?")
        } else {
            steps(&vec![click(&v.r("Add")); 8])
        }
    });
    rig.say("add some");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 10);
    let told = requests(&rig)[1].messages.last().unwrap().text.clone();
    assert!(told.contains("That was 5 times in a row"), "{told}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_to_be_moved_is_not_thrown_away() {
    let mut rig = rig(|m| {
        m.open(
            "Finder",
            "Papers",
            vec![el("menuitem", "Move to Bin"), el("row", "a.pdf")],
        );
    });
    rig.always(|v| {
        if v.last.contains("asked to move it") {
            ask("Where to?")
        } else {
            steps(&[click(&v.r("Move to Bin"))])
        }
    });
    rig.say("move a.pdf to the folder Taxes");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);
}
