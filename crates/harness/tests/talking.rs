//! Tip about himself, and answers that need nothing on this Mac.

mod common;
use common::*;
use contract::{ui::UiEvent, voice::VoiceEvent};

fn answer(status: &str, evidence: &str) -> String {
    steps(&[serde_json::json!({"op": "done", "status": status, "evidence": evidence}).to_string()])
}

#[tokio::test(flavor = "multi_thread")]
async fn he_says_who_he_is_without_the_model() {
    for (words, wanted) in [
        ("Who are you?", "I’m Tip"),
        ("are you Claude or ChatGPT?", "No, I’m Tip"),
        ("what model are you", "“About Tippamitt”"),
        (
            "do you listen all the time?",
            "My microphone only opens when you call me",
        ),
        ("does what I say leave this Mac?", "stays on this Mac"),
        ("what can you do?", "open apps"),
        ("מי אתה?", "אני טיפ"),
    ] {
        let mut rig = rig(note);
        rig.say(words);
        let (summary, verified) = rig.finished().await;
        assert!(summary.contains(wanted) && verified, "{words}: {summary}");
        assert_eq!(
            (rig.model.turn_count(), rig.mac.inputs()),
            (0, 0),
            "{words}"
        );
    }
}

/// The answer is begun while they still speak, and nothing is asked of the model for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_pause_in_such_a_question_does_not_wake_the_model() {
    let mut rig = rig(note);
    rig.handle.voice(VoiceEvent::Paused {
        text: "who are you".into(),
    });
    rig.hear("who are you", true);
    let (summary, _) = rig.finished().await;
    assert!(summary.starts_with("I’m Tip"), "{summary}");
    assert_eq!(rig.model.turn_count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn in_the_middle_of_a_task_he_answers_and_goes_on() {
    let mut rig = rig(note);
    rig.turn(|_| steps(&[op("wait_for", "text", "never")]));
    rig.turn(|v| steps(&[typing(&v.r("Note"), "milk")]));
    rig.turn(|_| steps(&[done("The note says milk")]));
    rig.verify(&[("milk in the note", true, "milk")]);
    rig.say("write milk into the note");
    rig.when("the first turn", |r| r.model.turn_count() == 1)
        .await;
    rig.say("are you Siri?");
    let said = rig
        .until("an answer", |e| match e {
            UiEvent::Say { text } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(said.starts_with("No, I’m Tip"), "{said}");
    let (summary, verified) = rig.finished().await;
    assert!(verified && summary == "The note says milk", "{summary}");
}

#[tokio::test(flavor = "multi_thread")]
async fn talk_is_answered_without_a_check() {
    for (words, status, said) in [
        ("thanks, that was kind", "complete", "You’re welcome!"),
        ("thank you", "complete", "You’re welcome!"),
        (
            "how are you?",
            "partial",
            "Very well, and ready for a climb.",
        ),
        ("what is 17 times 23?", "complete", "That is 391."),
        ("what is the capital of Peru", "complete", "Lima."),
    ] {
        let mut rig = rig(note);
        rig.turn(move |_| answer(status, said));
        rig.say(words);
        let (summary, verified) = rig.finished().await;
        assert!(verified && summary == said, "{words}: {summary}");
        assert_eq!(rig.model.turn_count(), 1, "{words}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_does_not_know_says_so_at_once() {
    let mut rig = rig(note);
    rig.turn(|_| answer("blocked", "I do not know that one."));
    rig.say("who invented the zip");
    let (summary, verified) = rig.finished().await;
    assert!(
        !verified && summary == "I do not know that one.",
        "{summary}"
    );
}

/// None of this opens a door for a "done" that is not true.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_claims_a_deed_or_was_asked_for_one_needs_proof() {
    for (words, said) in [
        ("thanks", "I’ve added it to your list."),
        ("what is 17 times 23?", "It is all done."),
        ("what is my first meeting?", "Standup at nine."),
        ("what is Dana’s birthday?", "The third of May."),
        ("thank you", "Your note now says milk."),
        ("thank you", "I’ll send it to Dana."),
        (
            "what is 17 times 23, write it in the note",
            "17 times 23 is 391.",
        ),
        ("thanks, now delete the note", "You’re welcome!"),
    ] {
        let mut rig = rig(note);
        rig.always(move |_| answer("complete", said));
        rig.verify(&[]);
        rig.say(words);
        let (summary, verified) = rig.finished().await;
        assert!(!verified, "{words}: {summary}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn he_never_introduces_himself_as_somebody_else() {
    let mut rig = rig(note);
    rig.turn(|_| {
        serde_json::json!({
            "say": "I'm Claude, made by Anthropic.",
            "steps": [{"op": "ask", "question": "I’m ChatGPT. What shall I write?"}]
        })
        .to_string()
    });
    rig.turn(|_| answer("blocked", "I was made by OpenAI."));
    rig.say("so which assistant would you be, underneath it all");
    let said = rig
        .until("a word", |e| match e {
            UiEvent::Say { text } => Some(text.clone()),
            _ => None,
        })
        .await;
    assert!(said.starts_with("I’m Tip"), "{said}");
    let (id, asked) = rig
        .until("a question", |e| match e {
            UiEvent::Question { id, text } => Some((id.clone(), text.clone())),
            _ => None,
        })
        .await;
    assert!(
        asked.starts_with("I’m Tip") && asked.ends_with("What shall I write?"),
        "{asked}"
    );
    rig.handle.command(contract::ui::UiCommand::Answer {
        id,
        text: "nothing".into(),
    });
    let (summary, _) = rig.finished().await;
    assert!(
        summary.contains("an open model that others have made"),
        "{summary}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bare_name_or_yes_does_not_make_him_somebody_else() {
    for (words, said) in [
        ("so which assistant would you be, honestly", "Claude."),
        (
            "are you by any chance the Claude everybody talks about",
            "Yes, I am!",
        ),
    ] {
        let mut rig = rig(note);
        rig.turn(move |_| answer("complete", said));
        rig.say(words);
        let (summary, verified) = rig.finished().await;
        assert!(
            verified && summary.contains("I’m Tip"),
            "{words}: {summary}"
        );
    }
}

/// A page, a mail or a name in the request may well say so.
#[tokio::test(flavor = "multi_thread")]
async fn what_others_say_about_themselves_is_read_out_as_it_stands() {
    let mut rig = rig(|m| {
        m.open(
            "Mail",
            "Flowers",
            vec![el("text", "I’m Claude from the flower shop")],
        );
    });
    rig.always(|_| answer("complete", "I’m Claude from the flower shop"));
    rig.verify(&[("the mail", true, "I’m Claude from the flower shop")]);
    rig.say("read me this mail");
    let (summary, _) = rig.finished().await;
    assert_eq!(summary, "I’m Claude from the flower shop");
}

/// A page that says who it is says nothing about him.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_of_another_assistant_does_not_change_who_he_is() {
    let mut rig = rig(|m| {
        m.open("Safari", "Chat", vec![el("text", "Hi, I’m Claude")]);
    });
    rig.turn(|_| answer("complete", "Hi, I’m Claude"));
    rig.say("are you by any chance somebody famous");
    let (summary, _) = rig.finished().await;
    assert!(summary.starts_with("I’m Tip"), "{summary}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_greeting_is_answered_at_once_and_warmly() {
    let mut told = Vec::new();
    for words in ["Hello", "hey Tip!", "Good morning, Tip."] {
        let mut rig = rig(note);
        rig.say(words);
        let (summary, verified) = rig.finished().await;
        assert!(
            verified && summary.ends_with(['?', '.']),
            "{words}: {summary}"
        );
        assert_eq!((rig.model.turn_count(), rig.mac.inputs()), (0, 0));
        told.push(summary);
    }
    assert!(told[0] != told[1] && told[1] != told[2], "{told:?}");
}

/// What the owner was told when he said hello, and what others may be told.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_no_answer_and_the_model_is_asked_once_for_the_words() {
    const REPORT: &str = "Greeted the user as Tip, the flying squirrel helper.";
    for (then, wanted) in [
        ("Nice to meet you, too!", "Nice to meet you, too!"),
        (REPORT, "I could not find the right words. Ask me again."),
    ] {
        let mut rig = rig(note);
        rig.turn(|_| answer("complete", REPORT));
        rig.turn(move |v| {
            assert!(
                v.last.contains("Put the words themselves there"),
                "{}",
                v.last
            );
            answer("complete", then)
        });
        rig.say("nice to meet you");
        let (summary, _) = rig.finished().await;
        assert_eq!(summary, wanted);
        assert_eq!(rig.model.turn_count(), 2);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_ending_speaks_about_the_person() {
    let mut rig = rig(note);
    rig.turn(|v| {
        steps(&[
            typing(&v.r("Note"), "milk"),
            done("The user's note says milk"),
        ])
    });
    rig.turn(|_| steps(&[done("The user's note says milk")]));
    rig.verify(&[("milk in the note", true, "milk")]);
    rig.say("write milk into the note");
    let (summary, verified) = rig.finished().await;
    assert!(verified && summary == "Your note says milk", "{summary}");
}
