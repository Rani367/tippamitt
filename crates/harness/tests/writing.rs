//! Writing in documents that draw themselves, as Google Docs does. Every test here failed on the first real run or would
//! have.

mod common;
use common::*;
use contract::{
    ui::{Phase, UiEvent},
    *,
};
use std::time::Duration;

/// What the model typed on the first real run, seven times.
const STUB: &str = "The old lighthouse stood tall against the crashing waves, guiding sailors home through the storm";

/// About 180 words in five paragraphs.
fn story() -> String {
    let part = "Ada counted the ships at nine, as she did every night, and wrote the number down in the book that smelled \
of paraffin and salt. There were eleven. There were always eleven.";
    let last = "She closed the book, lit the lamp, and for the first time in forty years left the door open.";
    [vec!["The Keeper"], vec![part; 5], vec![last]]
        .concat()
        .join("\n\n")
}

fn editor(name: &str) -> Element {
    let mut e = el("editor", name);
    e.multiline = true;
    e
}

/// Safari with a blank Google Doc, as accessibility describes it, and Brave behind it.
fn blank_document(m: &mut Mac) {
    let mut bar = field("smart search field", "docs.google.com");
    bar.identifier = Some("WEB_BROWSER_ADDRESS_AND_SEARCH_FIELD".into());
    let tools = ["Undo", "Redo", "Print", "Bold", "Italic", "Underline"].map(|n| el("button", n));
    let elements = [
        vec![el("button", "Close window"), bar],
        tools.into(),
        vec![editor("Document content")],
    ]
    .concat();
    m.open("Safari", "Untitled document", elements);
    let page = vec![
        el("button", "Close window"),
        field("Address and search bar", ""),
    ];
    m.open("Brave", "New Tab", page);
}

/// Puts whatever is typed into the document onto the page, where only the picture shows it.
fn draws(rig: &Rig) {
    rig.mac.on(|input, m| match input {
        Input::Type { target, text, .. } if target.role == "editor" => {
            let page = m.reads.join("\n") + text;
            m.reads = page.split('\n').map(str::to_string).collect();
            Some(Ok(Effect::Unknown))
        }
        Input::Click { target, .. } if target.role == "field" => Some(Ok(Effect::Confirmed {
            detail: "the field has the keyboard focus".into(),
        })),
        _ => None,
    });
}

fn typed(rig: &Rig) -> Vec<(String, String)> {
    let mac = rig.mac.mac();
    let texts = mac.inputs.iter().filter_map(|i| match i {
        Input::Type { target, text, .. } => Some((target.name.clone(), text.clone())),
        _ => None,
    });
    texts.collect()
}

fn write(r: &str, what: &str) -> String {
    serde_json::json!({"op": "write", "r": r, "what": what}).to_string()
}

fn page(rig: &Rig) -> String {
    rig.mac.mac().reads.join("\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_story_is_written_into_the_document_and_read_back() {
    let mut rig = rig(blank_document);
    draws(&rig);
    rig.model.stories.lock().unwrap().push_back(story());
    *rig.model.sees.lock().unwrap() = Some(true);
    rig.turn(|v| {
        assert!(
            v.last.contains("DRAWN this page draws itself"),
            "{}",
            v.last
        );
        let r = v.r("Document content");
        assert!(
            v.last
                .contains(&format!("{r} \"Document content\" is the document")),
            "{}",
            v.last
        );
        assert!(
            v.last.contains("SIGHT") && v.last.contains("PICTURE"),
            "{}",
            v.last
        );
        steps(&[
            write(&r, "a short story"),
            done("The document has a new story"),
        ])
    });
    rig.say("Write a short story in this document");
    let (summary, verified) = rig.finished().await;
    assert!(verified, "{summary}");
    assert_eq!(page(&rig), story());
    let pieces = typed(&rig);
    assert!(pieces.len() > 3, "it comes bit by bit");
    assert!(pieces.iter().all(|(place, _)| place == "Document content"));
    let request = &rig.model.requests.lock().unwrap()[0];
    let last = request.messages.last().unwrap();
    assert!(last.image_png.is_some(), "the model has to see it");
    // One step for whoever watches, and not one for each piece.
    let label = |e: &UiEvent| match e {
        UiEvent::Step { label, ok, .. } => Some((label.clone(), *ok)),
        _ => None,
    };
    let label_text = "Write into \"Untitled document\"".to_string();
    let mut shown: Vec<_> = rig.seen.iter().filter_map(label).collect();
    shown.dedup();
    assert_eq!(
        shown,
        [(label_text.clone(), None), (label_text, Some(true))]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sentence_is_no_story() {
    let mut rig = rig(blank_document);
    draws(&rig);
    rig.model.stories.lock().unwrap().push_back(story());
    *rig.model.sees.lock().unwrap() = Some(true);
    rig.turn(|v| {
        steps(&[
            typing(&v.r("Document content"), STUB),
            done("A story is there"),
        ])
    });
    rig.say("write a short story here");
    assert!(rig.finished().await.1);
    assert_eq!(page(&rig), story(), "all of it, and not the 92 letters");
    let asked = rig.model.writing.lock().unwrap()[0].messages[1]
        .text
        .clone();
    assert!(
        asked.contains("ASKED \"write a short story here\""),
        "{asked}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_dictated_is_typed_as_it_is() {
    let mut rig = rig(blank_document);
    draws(&rig);
    *rig.model.sees.lock().unwrap() = Some(true);
    rig.turn(|v| {
        steps(&[
            typing(&v.r("Document content"), "Once upon a time there was a fox"),
            done("It says so"),
        ])
    });
    rig.say("begin the story here with once upon a time there was a fox");
    assert!(rig.finished().await.1);
    assert_eq!(page(&rig), "Once upon a time there was a fox");
    assert!(rig.model.writing.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_cannot_be_seen_afterwards_is_not_claimed() {
    let mut rig = rig(blank_document);
    // It takes the keys, and nothing arrives.
    rig.mac
        .on(|input, _| matches!(input, Input::Type { .. }).then_some(Ok(Effect::Unknown)));
    rig.model.stories.lock().unwrap().push_back(story());
    *rig.model.sees.lock().unwrap() = Some(false);
    rig.turn(|v| {
        steps(&[
            write(&v.r("Document content"), "a story"),
            done("It is written"),
        ])
    });
    rig.always(|v| {
        assert!(
            v.all.contains("done refused. The picture shows"),
            "{}",
            v.last
        );
        steps(&[done("It is written")])
    });
    rig.say("write a short story here");
    let (summary, verified) = rig.finished().await;
    assert!(!verified, "{summary}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_real_run_does_not_happen_again() {
    let mut rig = rig(blank_document);
    draws(&rig);
    let to_the_bar = |v: &View| {
        let r = v.r("smart search field");
        steps(&[click(&r), typing(&r, STUB), op("key", "keys", "return")])
    };
    rig.turn(to_the_bar);
    rig.turn(move |v| {
        assert!(
            v.last.contains("takes web addresses and searches"),
            "{}",
            v.last
        );
        assert!(
            v.last.contains("The document is"),
            "where it belongs: {}",
            v.last
        );
        steps(&[op("open", "app", "Brave")])
    });
    rig.turn(|v| {
        assert!(
            v.last.contains("Nothing in it needs another app"),
            "{}",
            v.last
        );
        steps(&[click(&v.r("Close window"))])
    });
    rig.turn(|v| {
        assert!(v.last.contains("which the person had open"), "{}", v.last);
        assert!(
            v.last.contains("RESULT no progress"),
            "a new idea is due: {}",
            v.last
        );
        steps(&[op("key", "keys", "cmd+q")])
    });
    rig.turn(|_| steps(&[op("key", "keys", "cmd+tab")]));
    rig.say("Write a short story in this document");
    let question = rig
        .until("a question", |e| match e {
            UiEvent::Question { text, .. } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(
        question.contains("“Untitled document” in Safari"),
        "{question}"
    );
    assert_eq!(rig.model.turn_count(), 5);
    assert!(typed(&rig).is_empty(), "{:?}", typed(&rig));
    let mac = rig.mac.mac();
    let pressed: Vec<_> = mac.inputs.iter().map(|i| format!("{i:?}")).collect();
    assert_eq!(
        pressed.len(),
        1,
        "one click into a field, and nothing else: {pressed:?}"
    );
    assert_eq!(mac.front, 0);
}

/// A list of what is on this desktop alone would take these tabs for something that Tip has opened.
#[tokio::test(flavor = "multi_thread")]
async fn windows_on_another_desktop_are_the_persons_too() {
    let mut rig = rig(|m| {
        blank_document(m);
        m.away = vec![1];
    });
    rig.turn(|v| {
        assert!(!v.all.contains("WINDOWS"), "only one is seen: {}", v.all);
        steps(&[op("open", "app", "Brave")])
    });
    rig.turn(|v| steps(&[click(&v.r("Close window"))]));
    rig.turn(|v| {
        assert!(v.last.contains("which the person had open"), "{}", v.last);
        steps(&[op("key", "keys", "cmd+q")])
    });
    rig.turn(|v| {
        assert!(v.last.contains("this quits Brave"), "{}", v.last);
        steps(&[op("ask", "question", "What now?")])
    });
    rig.say("show me the news");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 1, "it was only opened");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_without_a_place_to_write_leads_to_a_question_about_that() {
    let mut rig = rig(|m| {
        m.open(
            "Safari",
            "Opening hours",
            vec![field("smart search field", "")],
        );
    });
    rig.always(|v| {
        assert!(!v.last.contains("The document is"), "{}", v.last);
        steps(&[write(
            &v.r("smart search field"),
            &format!("a story {}", v.all.len()),
        )])
    });
    rig.say("write a short story here");
    let question = rig
        .until("a question", |e| match e {
            UiEvent::Question { text, .. } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(
        question.contains("cannot find where to write"),
        "{question}"
    );
    assert!(question.contains("Please click where"), "{question}");
    assert!(
        rig.model.writing.lock().unwrap().is_empty(),
        "nothing is made up for nowhere"
    );
    assert_eq!((rig.model.turn_count(), rig.mac.inputs()), (5, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_words_are_there_before_the_last_are_written() {
    let mut rig = rig(blank_document);
    draws(&rig);
    rig.model.stories.lock().unwrap().push_back(story());
    rig.turn(|v| steps(&[write(&v.r("Document content"), "a story")]));
    rig.always(|_| steps(&[op("ask", "question", "What now?")]));
    *rig.model.pace.lock().unwrap() = Duration::from_millis(8);
    rig.say("write a short story here");
    rig.when("the first piece", |r| !typed(r).is_empty()).await;
    let first = page(&rig);
    assert!(first.len() < story().len() / 2, "{first}");
    rig.phase(Phase::Asking).await;
    assert_eq!(page(&rig), story());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_the_writing_at_once() {
    let mut rig = rig(blank_document);
    draws(&rig);
    rig.model.stories.lock().unwrap().push_back(story());
    rig.turn(|v| steps(&[write(&v.r("Document content"), "a story")]));
    *rig.model.pace.lock().unwrap() = Duration::from_millis(8);
    rig.say("write a short story here");
    rig.when("the first piece", |r| !typed(r).is_empty()).await;
    rig.handle.command(ui::UiCommand::Stop);
    rig.phase(Phase::Resting).await;
    rig.quiet().await;
    let now = page(&rig);
    rig.quiet().await;
    assert_eq!(page(&rig), now);
    assert!(now.len() < story().len());
}

/// The microphone is open while Tip writes, so a remark of the person ends up in the middle of a story.
#[tokio::test(flavor = "multi_thread")]
async fn a_story_goes_on_after_the_person_said_something() {
    let mut rig = rig(blank_document);
    draws(&rig);
    let whole = story();
    rig.model.stories.lock().unwrap().push_back(whole.clone());
    *rig.model.sees.lock().unwrap() = Some(true);
    rig.turn(|v| steps(&[write(&v.r("Document content"), "a story")]));
    *rig.model.pace.lock().unwrap() = Duration::from_millis(8);
    rig.say("write a short story here");
    rig.when("two pieces", |r| typed(r).len() > 1).await;
    let end = " and that was the end of it, because nobody ever came back to the lamp.";
    rig.model.stories.lock().unwrap().push_back(end.into());
    rig.always(|v| {
        assert!(v.all.contains("stopped in the middle"), "{}", v.all);
        assert!(v.all.contains("does not begin again"), "{}", v.all);
        steps(&[
            write(&v.r("Document content"), "the rest of the story"),
            done("The document has a story"),
        ])
    });
    rig.handle.voice(contract::voice::VoiceEvent::Final {
        text: "Oh, Tip, that is nice.".into(),
    });
    rig.finished().await;
    let page = page(&rig);
    let begun = page.strip_suffix(end).expect(&page);
    assert!(whole.starts_with(begun) && !begun.is_empty(), "{page}");
    let writing = rig.model.writing.lock().unwrap();
    let asked = &writing[1].messages[1].text;
    assert!(asked.contains("UNFINISHED"), "{asked}");
    assert!(asked.contains("BEFORE\n\"The Keeper\""), "{asked}");
}

/// "A poem instead" is no wish for the rest of the story.
#[tokio::test(flavor = "multi_thread")]
async fn another_text_does_not_go_on_from_the_one_before() {
    let mut rig = rig(blank_document);
    draws(&rig);
    rig.model.stories.lock().unwrap().push_back(story());
    rig.turn(|v| steps(&[write(&v.r("Document content"), "a story")]));
    *rig.model.pace.lock().unwrap() = Duration::from_millis(8);
    rig.say("write a short story here");
    rig.when("two pieces", |r| typed(r).len() > 1).await;
    let poem = "Eleven ships, and then one more, came slowly past the sleeping shore.";
    rig.model.stories.lock().unwrap().push_back(poem.into());
    rig.turn(|v| steps(&[write(&v.r("Document content"), "a poem")]));
    rig.always(|_| steps(&[op("ask", "question", "What now?")]));
    rig.handle.voice(contract::voice::VoiceEvent::Final {
        text: "no, write a poem instead".into(),
    });
    rig.phase(Phase::Asking).await;
    let writing = rig.model.writing.lock().unwrap();
    assert!(!writing[1].messages[1].text.contains("UNFINISHED"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_nobody_has_seen_is_not_replaced() {
    let mut rig = rig(blank_document);
    draws(&rig);
    let replace = |r: &str| {
        serde_json::json!({"op": "type", "r": r, "text": "Agenda", "mode": "replace"}).to_string()
    };
    rig.turn(move |v| steps(&[replace(&v.r("Document content"))]));
    rig.turn(|v| {
        assert!(v.last.contains("would take all of it away"), "{}", v.last);
        steps(&[op("ask", "question", "What now?")])
    });
    rig.say("put the word agenda here");
    rig.phase(Phase::Asking).await;
    assert_eq!(rig.mac.inputs(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_field_that_can_be_read_takes_a_letter_as_well() {
    let mut rig = rig(|m| {
        let mut body = field("Text", "Hi Sam,\n");
        body.multiline = true;
        m.open("Notes", "Letter", vec![field("Title", "Sam"), body]);
    });
    rig.model.stories.lock().unwrap().push_back(story());
    rig.turn(|v| {
        steps(&[
            write(&v.r("Title"), "the rest of the letter"),
            write(&v.r("Text"), "the rest of the letter"),
        ])
    });
    rig.turn(|v| {
        assert!(v.last.contains("takes one short line"), "{}", v.last);
        let body = v.r("Text");
        assert!(v.last.contains(&format!("goes into {body}")), "{}", v.last);
        steps(&[write(&body, "the rest of the letter")])
    });
    rig.turn(|v| {
        assert!(
            v.last.contains("confirmed, the text is there"),
            "{}",
            v.last
        );
        steps(&[op("ask", "question", "What now?")])
    });
    rig.say("continue the letter to Sam");
    rig.phase(Phase::Asking).await;
    let body = rig.mac.mac().named("Text").value.clone().unwrap();
    assert_eq!(body, format!("Hi Sam,\n{}", story()));
    let asked = rig.model.writing.lock().unwrap()[0].messages[1]
        .text
        .clone();
    assert!(asked.contains("BEFORE\n\"Hi Sam,\""), "{asked}");
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_without_a_field_goes_to_the_document() {
    let mut rig = rig(blank_document);
    draws(&rig);
    *rig.model.sees.lock().unwrap() = Some(true);
    rig.turn(|_| {
        let step = serde_json::json!({
            "op": "type", "on": "focused", "r": "r0", "text": "See you at six", "mode": "insert"
        });
        steps(&[step.to_string(), done("The words are there")])
    });
    rig.say("could you put see you at six in here");
    assert!(rig.finished().await.1);
    assert_eq!(page(&rig), "See you at six");
}

/// The developer tool shows what the model is shown, and leaves the Mac alone.
#[cfg(feature = "dev")]
#[tokio::test(flavor = "multi_thread")]
async fn the_developer_tool_prints_the_real_question() {
    let rig = rig(blank_document);
    let words = "write a short story here";
    let shelf = contract::keep::Drawer::default();
    let shown = harness::dev::look(rig.mac.clone(), &shelf, harness::Config::default(), words);
    let shown = shown.await.unwrap();
    assert!(shown.text.starts_with("SCREEN "), "{}", shown.text);
    assert!(shown.text.contains("DRAWN this page draws itself"));
    assert!(shown.text.contains("TASK \"write a short story here\""));
    assert_eq!(shown.png, Some(PICTURE.to_vec()));
    assert_eq!(rig.mac.inputs(), 0);
}

/// The caret is often still in the address bar when a new document has just opened.
#[tokio::test(flavor = "multi_thread")]
async fn dictation_goes_to_the_document_although_the_address_bar_has_the_keyboard() {
    let mut rig = rig(|m| {
        blank_document(m);
        let bar = m.named("smart search field").r;
        m.windows[0].focus = Some(bar);
    });
    draws(&rig);
    rig.say("type hello world");
    rig.finished().await;
    assert_eq!(page(&rig), "hello world");
    assert_eq!(rig.model.turn_count(), 0);
}

/// A document that was just opened has its caret in front of the first word.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_goes_on_behind_its_last_word() {
    for (words, wanted) in [
        ("continue this text", vec!["click", "cmd+down"]),
        ("write a short story here", vec![]),
    ] {
        let mut rig = rig(|m| {
            blank_document(m);
            m.reads = vec!["Ada counted the ships.".into()];
        });
        draws(&rig);
        rig.model.stories.lock().unwrap().push_back(story());
        rig.turn(|v| steps(&[write(&v.r("Document content"), "the rest")]));
        rig.always(|_| steps(&[op("ask", "question", "What now?")]));
        rig.say(words);
        rig.phase(Phase::Asking).await;
        let mac = rig.mac.mac();
        let before = mac.inputs.iter().map_while(|i| match i {
            Input::Click { .. } => Some("click"),
            Input::Key { keys, .. } => Some(keys.as_str()),
            _ => None,
        });
        assert_eq!(before.collect::<Vec<_>>(), wanted, "{words}");
    }
}

/// The page shows no text that could change, so the same key may be pressed again and again.
#[tokio::test(flavor = "multi_thread")]
async fn return_can_be_pressed_twice_in_a_document() {
    let mut rig = rig(|m| {
        blank_document(m);
        let document = m.windows[0].elements.last().map(|e| e.r);
        m.windows[0].focus = document;
    });
    rig.mac.on(|input, m| {
        m.reads.push(format!("{input:?}"));
        Some(Ok(Effect::Unknown))
    });
    rig.turn(|v| {
        let r = v.r("Document content");
        let next = || op("key", "keys", "return");
        steps(&[
            typing(&r, "tea"),
            next(),
            typing(&r, "milk"),
            next(),
            typing(&r, "bread"),
        ])
    });
    rig.turn(|v| {
        assert!(v.last.contains("RESULT 5/5 ok"), "{}", v.last);
        steps(&[op("ask", "question", "More?")])
    });
    rig.say("write tea, milk and bread here, each in a line");
    rig.phase(Phase::Asking).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_stays_as_it_was_is_said_to_and_is_no_progress() {
    let mut rig = rig(blank_document);
    rig.mac.change(|m| m.reads = vec!["Night".into()]);
    rig.mac.on(|_, _| Some(Ok(Effect::Unknown)));
    let press = |_: &View| steps(&[op("key", "keys", "cmd+shift+9")]);
    rig.turn(press);
    rig.turn(move |v| {
        assert!(v.last.contains("looks exactly as before"), "{}", v.last);
        assert!(!v.last.contains("\"Night\""), "{}", v.last);
        press(v)
    });
    rig.turn(|_| steps(&[op("ask", "question", "How?")]));
    rig.say("make this line bigger");
    rig.phase(Phase::Asking).await;
    let requests = rig.model.requests.lock().unwrap();
    let schema = requests[2].schema.as_ref().unwrap();
    assert!(schema["properties"]["think"].is_object(), "worth a thought");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_is_filled_in_one_step_and_the_last_cell_is_left() {
    let mut rig = rig(|m| {
        blank_document(m);
        m.add(0, field("Name box", "A1"));
    });
    draws(&rig);
    rig.turn(|v| {
        assert!(v.last.contains("It is a sheet"), "{}", v.last);
        let r = v.r("Document content");
        steps(&[
            typing(&r, "Tree\tHeight\nOak\t30"),
            op("ask", "question", "More?"),
        ])
    });
    rig.say("put the oak with its height of 30 into this sheet");
    rig.phase(Phase::Asking).await;
    assert_eq!(typed(&rig)[0].1, "Tree\tHeight\nOak\t30\n");
}

/// The text can be read again, and that says nothing about the mail.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_that_was_to_be_sent_as_well_is_not_done_when_it_is_written() {
    let mut rig = rig(blank_document);
    draws(&rig);
    rig.model.stories.lock().unwrap().push_back(story());
    *rig.model.sees.lock().unwrap() = Some(true);
    rig.turn(|v| {
        steps(&[
            write(&v.r("Document content"), "a story"),
            done("I wrote the story and sent it to Sam"),
        ])
    });
    rig.always(|v| {
        assert!(v.all.contains("Nothing was sent or paid for"), "{}", v.last);
        steps(&[done("I wrote the story and sent it to Sam")])
    });
    rig.say("write a short story in this document and email it to Sam");
    let end = rig.finished().await;
    assert_eq!(
        end,
        ("I could not finish this. Nothing was sent.".into(), false)
    );
}
