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

fn named(op: &str, on: &str, r: &str, text: &str) -> String {
    serde_json::json!({"op": op, "on": on, "r": r, "text": text, "mode": "insert"}).to_string()
}

fn key(keys: &str) -> String {
    op("key", "keys", keys)
}

/// A story that begins with its title goes into one field, with a line break in between that is pressed.
#[tokio::test(flavor = "multi_thread")]
async fn text_goes_on_in_the_field_where_these_steps_began_it() {
    let mut rig = rig(|m| {
        m.open("Finder", "Files", vec![el("button", "Back")]);
        let mut body = field("", "");
        body.multiline = true;
        m.open("Notes", "Notes", vec![field("Search", ""), body]);
        let body = m.windows[1].elements[1].r;
        m.windows[1].focus = Some(body);
        m.front = 0;
    });
    rig.mac.on(|input, m| match input {
        Input::Key { .. } => {
            m.add(1, el("row", "Plants"));
            Some(Ok(Effect::Unknown))
        }
        _ => None,
    });
    rig.turn(|_| {
        steps(&[
            op("open", "app", "Notes"),
            named("type", "focused", "r0", "Plants"),
            key("return"),
            named("type", "focused", "r0", "Water the fern"),
        ])
    });
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 4/4 ok"), "{}", v.last);
        ask("More?")
    });
    rig.say("jot it down");
    rig.phase(Phase::Asking).await;
}

/// A list to choose from does not take words, and the field that has the keyboard is not meant.
#[tokio::test(flavor = "multi_thread")]
async fn words_for_a_list_do_not_go_into_the_field_beside_it() {
    let mut rig = rig(|m| {
        let all = vec![field("Zip code", "10115"), el("popup", "Region")];
        m.open("Safari", "Order", all);
        let zip = m.windows[0].elements[0].r;
        m.windows[0].focus = Some(zip);
    });
    rig.turn(|_| steps(&[named("type", "Region", "r0", "North")]));
    rig.turn(|v| {
        assert!(v.last.contains("nothing can be typed there"), "{}", v.last);
        ask("Which one?")
    });
    rig.say("fill it in");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);
}

/// What a second look reads decides whether an answer counts as checked.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_is_compared_with_a_second_look() {
    let day = |m: &mut Mac| {
        let all = vec![
            el("heading", "Monday"),
            el("button", "Choir, 09:00 to 10:00"),
            el("button", "Dentist, 14:00 to 15:00"),
        ];
        m.open("Calendar", "Week", all);
    };
    let finds = r#"{"where":"Monday","seen":["r2"]}"#;
    let mut right = rig(day);
    right.model.again.lock().unwrap().push_back(finds.into());
    right.turn(|_| steps(&[done("Your first event is Choir at 9 am")]));
    right.say("what is my first event on Monday?");
    assert!(right.finished().await.1);

    let mut wrong = rig(day);
    wrong
        .model
        .again
        .lock()
        .unwrap()
        .extend([finds.into(), finds.into()]);
    wrong.turn(|_| steps(&[done("Your first event is Dentist at 14:00")]));
    wrong.turn(|v| {
        assert!(v.last.contains("Choir, 09:00 to 10:00"), "{}", v.last);
        steps(&[done("Your first event is Choir at 09:00")])
    });
    wrong.say("what is my first event on Monday?");
    let end = wrong.finished().await;
    assert_eq!(end, ("Your first event is Choir at 09:00".into(), true));

    // Whoever insists is heard, and not believed.
    let mut stubborn = rig(day);
    stubborn
        .model
        .again
        .lock()
        .unwrap()
        .extend([finds.into(), finds.into()]);
    stubborn.always(|_| steps(&[done("Your first event is Dentist at 14:00")]));
    stubborn.say("what is my first event on Monday?");
    assert!(!stubborn.finished().await.1);
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_gives_the_task_up_is_not_led_on() {
    let mut rig = rig(note);
    rig.turn(|_| ask("Which note do you mean?"));
    rig.say("open the note");
    let id = rig
        .until("the question", |e| match e {
            UiEvent::Question { id, .. } => Some(id.clone()),
            _ => None,
        })
        .await;
    rig.handle.command(UiCommand::Answer {
        id,
        text: "Leave it then.".into(),
    });
    let (summary, verified) = rig.finished().await;
    assert_eq!(summary, "You said no, so I left it.");
    assert!(!verified);
    assert_eq!(rig.model.turn_count(), 1);
}

/// A second letter would only make it worse.
#[tokio::test(flavor = "multi_thread")]
async fn what_went_out_without_a_proof_is_not_sent_once_more() {
    let mut rig = rig(draft);
    rig.turn(|v| steps(&[click(&v.r("Send")), done("Sent it to Sam")]));
    rig.verify(&[("send the mail to Sam with the plan", false, "")]);
    rig.say("send this mail to Sam");
    let (_, verified) = rig.finished().await;
    assert!(!verified);
    assert_eq!((rig.mac.mac().sent.len(), rig.model.turn_count()), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mail_is_signed_as_they_want_it_before_it_goes_out() {
    let mut rig = rig(draft);
    rig.shelf
        .set_memory(contract::keep::Memory {
            instructions: "Sign my mails with Cheers, Mo".into(),
            notes: Vec::new(),
        })
        .unwrap();
    rig.turn(|v| {
        assert!(v.last.contains("MEMORY \"Sign my mails"), "{}", v.last);
        let body = typing(&v.r("Message body"), ". Noon is fine.");
        steps(&[body, click(&v.r("Send"))])
    });
    rig.turn(|v| {
        assert!(v.last.contains("has no \"Cheers, Mo\""), "{}", v.last);
        let body = typing(&v.r("Message body"), "\nCheers, Mo");
        steps(&[body, click(&v.r("Send")), done("Sent it to Sam")])
    });
    rig.verify(&[("a mail to Sam", true, "message sent")]);
    rig.say("tell Sam that noon is fine and send it");
    rig.finished().await;
    let sent = rig.mac.mac().sent.clone();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].ends_with("Cheers, Mo"), "{sent:?}");
}

/// A model that wants to begin by opening the app has not seen that it is open, and what follows is right all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_click_on_the_name_of_the_app_in_front_is_skipped() {
    let mut rig = rig(|m| {
        m.open(
            "Radio",
            "Stations",
            vec![el("button", "Jazz"), el("button", "News")],
        );
    });
    rig.mac.on(|_, _| {
        Some(Ok(Effect::Confirmed {
            detail: "it plays".into(),
        }))
    });
    rig.turn(|v| {
        let app = serde_json::json!({"op": "click", "on": "Radio", "r": v.r("News")});
        steps(&[app.to_string(), click(&v.r("Jazz"))])
    });
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 2/2 ok"), "{}", v.last);
        ask("Louder?")
    });
    rig.say("play some jazz");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

/// Whoever reads something in a note on the way does not write over it.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_of_theirs_is_not_replaced_in_passing() {
    let list = "Paint\nHall: chalk\nDoor: sea green\nAsk for Ruth in the shop";
    let setup = |m: &mut Mac| {
        note(m);
        let body = m.named("Note");
        (body.multiline, body.value) = (true, Some(list.into()));
    };
    let replace = |v: &View, text: &str| {
        let r = v.r("Note");
        serde_json::json!({"op": "type", "r": r, "text": text, "mode": "replace"}).to_string()
    };
    let mut rig = rig(setup);
    for _ in 0..2 {
        rig.turn(move |v| steps(&[replace(v, "sea green")]));
    }
    rig.turn(|v| {
        assert!(
            v.last.contains("throw away all that is written"),
            "{}",
            v.last
        );
        ask("Which door?")
    });
    rig.say("which colour has the door, search for it");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);

    // A new version of the same text is another matter.
    let mut rig = self::rig(setup);
    rig.turn(move |v| steps(&[replace(v, &list.replace("chalk", "ivory"))]));
    rig.turn(|_| ask("Anything else?"));
    rig.say("change the hall to ivory");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slider_is_set_and_not_clicked() {
    let mut rig = rig(|m| {
        let all = vec![el("popup", "Click"), el("slider", "Brightness")];
        m.open("System Settings", "Display", all);
    });
    rig.turn(|v| {
        // The number belongs to its neighbour, and the name says what is meant.
        let wrong = v.r("Click");
        let click = serde_json::json!({"op": "click", "on": "Brightness slider", "r": wrong});
        let slide = serde_json::json!({"op": "slide", "on": "Brightness", "r": v.r("Brightness"), "to": 30});
        steps(&[click.to_string(), slide.to_string()])
    });
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 2/2 ok"), "{}", v.last);
        ask("Is that dark enough?")
    });
    rig.say("make it darker");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

/// A model that knows only half of a name hears what there is, instead of guessing on.
#[tokio::test(flavor = "multi_thread")]
async fn something_of_a_similar_name_is_pointed_out() {
    let mut rig = rig(|m| {
        let all = vec![el("row", "Lamps"), el("row", "Curtain")];
        m.open("Home", "Rooms", all);
    });
    rig.turn(|_| steps(&[r#"{"op":"click","on":"Curtain and shutters","r":"r0"}"#.into()]));
    rig.turn(|v| {
        let there = format!("Something like it is here: {}", v.r("Curtain"));
        assert!(v.last.contains(&there), "{}", v.last);
        ask("Up or down?")
    });
    rig.say("move the shutters");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);
}

/// Somebody who is spoken of in one script is mostly found under another.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_in_other_letters_is_questioned_once() {
    let mut rig = rig(|m| {
        m.open("Mail", "New Message", vec![el("field", "To:")]);
    });
    let to = |v: &View, name: &str| {
        let step =
            serde_json::json!({"op": "type", "r": v.r("To:"), "text": name, "mode": "insert"});
        steps(&[step.to_string()])
    };
    rig.turn(move |v| to(v, "Мария"));
    rig.turn(move |v| {
        assert!(
            v.last.contains("in the letters of the other names"),
            "{}",
            v.last
        );
        to(v, "Мария")
    });
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 1/1 ok"), "{}", v.last);
        ask("What shall I write?")
    });
    rig.say("write a mail to Мария");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

/// Searching for the same word again finds nothing again.
#[tokio::test(flavor = "multi_thread")]
async fn a_search_that_found_nothing_is_called_that() {
    let mut rig = rig(|m| {
        let mut search = el("field", "Search Lamp");
        search.value = Some("Lamp".into());
        m.open("Home", "Rooms", vec![search, el("row", "Curtain")]);
    });
    rig.turn(|_| steps(&[r#"{"op":"click","on":"Lamp","r":"r0"}"#.into()]));
    rig.turn(|v| {
        assert!(v.last.contains("nothing was found"), "{}", v.last);
        ask("Which light?")
    });
    rig.say("dim the lamp");
    rig.phase(Phase::Asking).await;
}

/// The name of something of theirs is not typed over by somebody who is to make something new. Whoever is to number their
/// photos hears of it once and goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_of_theirs_is_typed_over_only_if_nothing_new_was_wanted() {
    for (words, most) in [("number my photos", 1), ("add Beach to my albums", 0)] {
        let mut rig = rig(|m| {
            let mut name = field("", "IMG 2031");
            name.depth = 2;
            m.open("Albums", "All", vec![el("row", "IMG 2031"), name]);
            m.windows[0].focus = m.windows[0].elements.last().map(|e| e.r);
        });
        let over = r#"{"op":"type","r":"r2","text":"Beach","mode":"replace"}"#;
        rig.turn(move |_| steps(&[over.into()]));
        rig.turn(move |v| {
            assert!(v.last.contains("which was there before"), "{}", v.last);
            steps(&[over.into()])
        });
        rig.turn(|_| ask("Which one now?"));
        rig.say(words);
        rig.phase(Phase::Asking).await;
        assert_eq!(rig.mac.inputs(), most, "{words}");
    }
}

/// Whoever is to add up ten bills has to open ten of them, and whoever looks for one thing goes by the names.
#[tokio::test(flavor = "multi_thread")]
async fn each_of_many_may_be_opened_if_the_request_is_about_each() {
    const BILLS: u32 = 10;
    for (words, most) in [
        ("add up all my bills", 10),
        ("find the bill from the plumber", 8),
    ] {
        let mut rig = rig(|m| {
            let mut all: Vec<Element> = (0..BILLS)
                .map(|n| el("row", &format!("Bill {n}.pdf")))
                .collect();
            all.push(el("text", "nothing"));
            m.open("Finder", "Bills", all);
        });
        rig.mac.on(|input, m| {
            if let Input::Click { target, .. } = input {
                m.window().elements[BILLS as usize].name = format!("shows {}", target.name);
            }
            Some(Ok(Effect::Unknown))
        });
        for n in 0..BILLS {
            rig.turn(move |v| {
                let r = v.r(&format!("Bill {n}.pdf"));
                steps(&[op("double_click", "r", &r)])
            });
        }
        rig.turn(|_| ask("Shall I go on?"));
        rig.say(words);
        rig.phase(Phase::Asking).await;
        assert_eq!(rig.mac.inputs(), most, "{words}");
    }
}

/// "Lunch" and "12:00" in two steps are one quick entry and not one word.
#[tokio::test(flavor = "multi_thread")]
async fn two_parts_in_one_line_are_kept_apart() {
    let mut rig = rig(|m| {
        m.open("Calendar", "May", vec![field("Quick Event", "")]);
        let entry = m.windows[0].elements[0].r;
        m.windows[0].focus = Some(entry);
    });
    rig.turn(|_| {
        steps(&[
            named("type", "focused", "r0", "Lunch"),
            named("type", "Quick Event", "r1", "12:00"),
        ])
    });
    rig.turn(|v| {
        assert!(v.last.contains("Lunch 12:00"), "{}", v.last);
        ask("More?")
    });
    rig.say("lunch at noon");
    rig.phase(Phase::Asking).await;
}

/// "Tracking" brings up "Trackpad", which is where it is.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_search_has_brought_up_is_named() {
    let mut rig = rig(|m| {
        let mut all = vec![el("field", "Search Tracking"), el("row", "Trackpad")];
        all[0].value = Some("Tracking".into());
        for e in &mut all {
            e.group = Some("outline \"Sidebar\"".into());
        }
        m.open("Settings", "General", all);
    });
    rig.turn(|_| steps(&[r#"{"op":"click","on":"Tracking","r":"r0"}"#.into()]));
    rig.turn(|v| {
        assert!(
            v.last.contains("has brought up r2 row \"Trackpad\""),
            "{}",
            v.last
        );
        ask("Which one?")
    });
    rig.say("make the tracking faster");
    rig.phase(Phase::Asking).await;
}

/// Nobody wants to search for their words behind an old address.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_search_takes_the_place_of_what_the_bar_shows() {
    let mut rig = rig(|m| {
        let mut bar = el("field", "Smart Search Field");
        bar.value = Some("example.org".into());
        m.open("Safari", "Example", vec![bar]);
    });
    rig.turn(|v| {
        let r = v.r("Smart Search Field");
        let step =
            serde_json::json!({"op": "type", "r": r, "text": "tide tables", "mode": "insert"});
        steps(&[step.to_string()])
    });
    rig.turn(|_| ask("Which harbour?"));
    rig.say("search for tide tables");
    rig.phase(Phase::Asking).await;
    let bar = rig.mac.mac().named("Smart Search Field").value.clone();
    assert_eq!(bar.as_deref(), Some("tide tables"));
}

/// Whoever opens a note to use what it says has to read it before going on with a guess.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_entry_says_is_read_before_the_app_is_left() {
    let mut rig = rig(|m| {
        m.open(
            "Notes",
            "Notes",
            vec![el("row", "Paint"), el("field", "Text")],
        );
        m.open("Safari", "Search", vec![el("field", "Smart Search Field")]);
    });
    rig.mac.on(|plan, m| {
        let Input::Click { .. } = plan else {
            return None;
        };
        let body = m.named("Text");
        (body.multiline, body.value) = (true, Some("Paint\nHall: chalk".into()));
        Some(Ok(Effect::Unknown))
    });
    rig.turn(|v| {
        let open = r#"{"op":"open","app":"Safari"}"#.into();
        steps(&[click(&v.r("Paint")), open])
    });
    rig.turn(|v| {
        assert!(v.last.contains("you have not read what"), "{}", v.last);
        ask("Which shop?")
    });
    rig.say("search for the colour that my note about paint names");
    rig.phase(Phase::Asking).await;
}

/// One place that does not have it says little about the others.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_gives_up_after_one_try() {
    let mut rig = rig(|m| {
        m.open(
            "Home",
            "Rooms",
            vec![el("row", "Curtain"), el("field", "Search")],
        );
    });
    rig.turn(|_| {
        steps(&[r#"{"op":"done","status":"blocked","evidence":"there is no lamp here"}"#.into()])
    });
    rig.turn(|v| {
        assert!(v.last.contains("you have hardly tried"), "{}", v.last);
        steps(&[r#"{"op":"done","status":"blocked","evidence":"there is no lamp here"}"#.into()])
    });
    rig.say("dim the lamp");
    rig.phase(Phase::Resting).await;
}

/// "In Papers, in the Taxes folder" means the inner one.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_folder_goes_where_it_was_meant_to_go() {
    let mut rig = rig(|m| {
        m.open(
            "Finder",
            "Papers",
            vec![el("row", "Taxes"), el("row", "Letters")],
        );
    });
    let make = r#"{"op":"key","keys":"cmd+shift+n"}"#;
    rig.turn(move |_| steps(&[make.into()]));
    rig.turn(move |v| {
        assert!(v.last.contains("open \"Taxes\" first"), "{}", v.last);
        steps(&[make.into()])
    });
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 1/1 ok"), "{}", v.last);
        ask("What shall it be called?")
    });
    rig.say("make a new folder in papers, in the taxes folder");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

/// Dropping something on the folder around the right one is not close enough.
#[tokio::test(flavor = "multi_thread")]
async fn a_drag_ends_in_the_folder_that_was_named() {
    let mut rig = rig(|m| {
        m.open(
            "Finder",
            "Desk",
            vec![el("row", "plan.pdf"), el("row", "Papers")],
        );
    });
    let drag = |v: &View, onto: &str| {
        let (r, to) = (v.r("plan.pdf"), v.r("Papers"));
        let step =
            serde_json::json!({"op": "drag", "on": "plan.pdf", "r": r, "onto": onto, "to": to});
        steps(&[step.to_string()])
    };
    rig.turn(move |v| drag(v, "Taxes folder in Papers"));
    rig.turn(move |v| {
        assert!(
            v.last.contains("and you meant \"Taxes folder in Papers\""),
            "{}",
            v.last
        );
        drag(v, "Papers folder")
    });
    rig.turn(|_| ask("Anything else?"));
    rig.say("move the plan to the taxes folder in papers");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1);
}

/// "Partial" is no way to tell somebody that their mail went out.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_hears_that_something_was_sent_when_nothing_was() {
    let partial = r#"{"op":"done","status":"partial","evidence":"The mail was sent to Sam, but I could not see it arrive"}"#;
    let mut rig = rig(draft);
    rig.turn(move |_| steps(&[partial.into()]));
    rig.turn(move |v| {
        assert!(v.last.contains("Nothing was sent"), "{}", v.last);
        steps(&[partial.into()])
    });
    rig.say("send this mail to Sam");
    let (summary, verified) = rig.finished().await;
    assert_eq!(summary, "I could not finish this. Nothing was sent.");
    assert!(!verified);
}

/// The reasons are for the planner, and full of orders.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_proven_is_said_in_words_for_the_person() {
    let mut rig = rig(note);
    rig.always(|_| steps(&[done("The lamp is on")]));
    for _ in 0..4 {
        rig.verify(&[("the lamp on", true, "Notes")]);
    }
    rig.say("turn the lamp on");
    let (summary, verified) = rig.finished().await;
    assert!(!verified);
    assert!(!summary.contains(['(', ';']), "{summary}");
    assert!(!summary.contains("proof that"), "{summary}");
}

/// Whoever has their mails signed does not want their name in the search field of a shop.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_mail_is_signed() {
    let mut rig = rig(|m| {
        let all = vec![
            field("Note for the driver", ""),
            el("button", "Place order"),
        ];
        m.open("Safari", "Checkout", all);
    });
    rig.shelf
        .set_memory(contract::keep::Memory {
            instructions: "Sign my mails with Cheers, Mo".into(),
            notes: Vec::new(),
        })
        .unwrap();
    rig.turn(|v| {
        let note = typing(&v.r("Note for the driver"), "Ring twice");
        steps(&[note, click(&v.r("Place order"))])
    });
    rig.turn(|_| ask("Anything else?"));
    rig.say("place the order and tell the driver to ring twice");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 2, "nothing was in the way");
}

/// Finder keeps the name of a file in a field inside its row, and calls the row by everything else about it.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_called_by_its_name() {
    let mut rig = rig(|m| {
        let row = el("row", "Yesterday at 18:20 -- Folder");
        let mut name = field("", "Invoices");
        name.depth = 2;
        m.open("Finder", "Documents", vec![row, name]);
    });
    rig.turn(|v| {
        let r = v.r("Invoices");
        steps(&[format!(
            r#"{{"op":"double_click","on":"Invoices","r":"{r}"}}"#
        )])
    });
    rig.turn(|_| ask("Anything else?"));
    rig.say("open the invoices folder please");
    let label = rig
        .until("the step", |e| match e {
            UiEvent::Step { label, .. } => Some(label.clone()),
            _ => None,
        })
        .await;
    assert_eq!(label, "Double-click \"Invoices\"");
}
