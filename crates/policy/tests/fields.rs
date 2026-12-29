//! What a form asks for is not an action. The name of a field, a list or a box to tick says what goes in there, and
//! only the button at the end sends anything.

mod common;
use common::*;
use contract::*;

const WORDS: &str = "fill in the form that is open";
const NAMES: &[&str] = &[
    "Email",
    "Order",
    "Share with",
    "Delete after",
    "Print name",
    "Zahlung",
    "送信先",
];

fn forms() -> [AppInfo; 2] {
    [safari(), app("com.example.forms", "Forms")]
}

#[test]
fn a_click_into_a_field_only_puts_the_keyboard_there() {
    for app in forms() {
        for name in NAMES {
            for role in ["field", "combobox", "searchfield"] {
                let fields = vec![el(1, role, name), el(2, "button", "Send request")];
                let w = window(&app, "Booking", fields);
                let into = way_of(WORDS, &w, click(&w.elements[0]));
                assert_eq!(into, Runs, "{role} {name}");
                let sends = way_of(WORDS, &w, click(&w.elements[1]));
                assert_eq!(sends, Asks, "the button still asks");
            }
        }
    }
}

#[test]
fn a_button_or_a_line_of_text_with_the_same_name_still_asks() {
    for app in forms() {
        for role in ["button", "link", "menuitem", "text"] {
            let w = window(&app, "Booking", vec![el(1, role, "Email")]);
            let risk = way_of(WORDS, &w, click(&w.elements[0]));
            assert_eq!(risk, Asks, "{role}");
        }
    }
}

#[test]
fn a_field_found_by_sight_is_judged_by_its_words() {
    let w = window(&safari(), "Booking", vec![]);
    let mut seen = target(&el(1, "field", "Send"));
    (seen.point, seen.confirmed_name) = (Some(Point { x: 9.0, y: 9.0 }), false);
    let input = Input::Click {
        target: seen,
        button: Button::Left,
        count: 1,
    };
    assert_eq!(way_of(WORDS, &w, input), Asks);
}

#[test]
fn a_secret_field_is_still_left_to_the_person() {
    for name in ["Email password", "Card number", "Verification code"] {
        let w = window(&safari(), "Booking", vec![el(1, "field", name)]);
        let risk = way_of(WORDS, &w, click(&w.elements[0]));
        assert_eq!(risk, HandOff, "{name}");
    }
}

#[test]
fn a_choice_between_ways_to_be_reached_reaches_nobody() {
    let mut tick = el(1, "checkbox", "Email");
    tick.states.checked = Some(false);
    for e in [tick, valued(1, "popup", "Email", "Work")] {
        let w = window(&safari(), "Contact", vec![e]);
        let risk = way_of(WORDS, &w, click(&w.elements[0]));
        assert_eq!(risk, Runs, "{:?}", w.elements[0]);
    }
    // Without a value it opens a menu of actions, and each of them is judged on its own.
    let w = window(&safari(), "Contact", vec![el(1, "popup", "Email")]);
    assert_eq!(way_of(WORDS, &w, click(&w.elements[0])), Runs);
    let mut tick = el(1, "checkbox", "Share my location");
    tick.states.checked = Some(false);
    let w = window(&safari(), "Contact", vec![tick]);
    assert_eq!(way_of(WORDS, &w, click(&w.elements[0])), Runs);
}

#[test]
fn a_page_of_the_settings_is_only_opened() {
    let rows = |name| vec![el(1, "row", name), el(2, "button", name)];
    let w = window(&settings(), "General", rows("AirDrop"));
    assert_eq!(way_of(WORDS, &w, click(&w.elements[0])), Runs);
    assert_eq!(way_of(WORDS, &w, click(&w.elements[1])), Runs);
    // In a dialog a row may be the choice itself, and elsewhere it is one more place to look at.
    let w = dialog(&settings(), "General", rows("AirDrop"));
    assert_eq!(way_of(WORDS, &w, click(&w.elements[0])), Asks);
    let w = window(&finder(), "Send to", rows("AirDrop"));
    assert_eq!(way_of(WORDS, &w, click(&w.elements[0])), Runs);
    // The private pages stay closed.
    let w = window(&settings(), "General", rows("Privacy & Security"));
    assert_eq!(way_of(WORDS, &w, click(&w.elements[0])), Refuses);
}

#[test]
fn what_was_ruled_out_and_not_done_needs_no_proof() {
    let undone = |words: &str, deeds: &[&str], sent| {
        policy::was_left_undone(words, deeds.iter().copied(), sent)
    };
    let quiet = ["Click \"Add to basket\"", "Click \"Reject all\""];
    for words in [
        "Do not order",
        "don't buy them yet",
        "It was not sent",
        "Do not accept their cookies",
        "nicht senden",
    ] {
        assert!(undone(words, &quiet, false), "{words}");
    }
    assert!(!undone("Do not order", &["Click \"Place order\""], false));
    assert!(
        !undone("It was not sent", &quiet, true),
        "a card was agreed to"
    );
    assert!(!undone(
        "Do not accept their cookies",
        &["Click \"Accept all\""],
        false
    ));
    // Nothing is ruled out here, or it is not an action.
    assert!(!undone("Order two kettles", &quiet, false));
    assert!(!undone("Bluetooth is not on", &quiet, false));
}

#[test]
fn words_about_signing_in_are_known() {
    for yes in [
        "Sign in",
        "Please log in first",
        "Anmelden",
        "ログイン",
        "I need you to sign in",
    ] {
        assert!(policy::speaks_of_signing_in(yes), "{yes}");
    }
    for no in ["Sign up", "Renew", "Design", "Catalogue"] {
        assert!(!policy::speaks_of_signing_in(no), "{no}");
    }
}
