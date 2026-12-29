//! What a form asks for is not an action. The name of a field, a list or a box to tick says what goes in there, and
//! only the button at the end sends anything.

mod common;
use common::*;
use contract::{ui::Risk, *};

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
                let into = risk_of(WORDS, &w, click(&w.elements[0]));
                assert_eq!(into, Risk::Reversible, "{role} {name}");
                let sends = risk_of(WORDS, &w, click(&w.elements[1]));
                assert_eq!(sends, Risk::External, "the button still asks");
            }
        }
    }
}

#[test]
fn a_button_or_a_line_of_text_with_the_same_name_still_asks() {
    for app in forms() {
        for role in ["button", "link", "menuitem", "text"] {
            let w = window(&app, "Booking", vec![el(1, role, "Email")]);
            let risk = risk_of(WORDS, &w, click(&w.elements[0]));
            assert_eq!(risk, Risk::External, "{role}");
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
    assert_eq!(risk_of(WORDS, &w, input), Risk::External);
}

#[test]
fn a_secret_field_is_still_left_to_the_person() {
    for name in ["Email password", "Card number", "Verification code"] {
        let w = window(&safari(), "Booking", vec![el(1, "field", name)]);
        let risk = risk_of(WORDS, &w, click(&w.elements[0]));
        assert_eq!(risk, Risk::HandOff, "{name}");
    }
}

#[test]
fn a_choice_between_ways_to_be_reached_reaches_nobody() {
    let mut tick = el(1, "checkbox", "Email");
    tick.states.checked = Some(false);
    for e in [tick, valued(1, "popup", "Email", "Work")] {
        let w = window(&safari(), "Contact", vec![e]);
        let risk = risk_of(WORDS, &w, click(&w.elements[0]));
        assert_eq!(risk, Risk::Reversible, "{:?}", w.elements[0]);
    }
    // Without a value it is a button that opens a menu of actions.
    let w = window(&safari(), "Contact", vec![el(1, "popup", "Email")]);
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[0])), Risk::External);
    let mut tick = el(1, "checkbox", "Share my location");
    tick.states.checked = Some(false);
    let w = window(&safari(), "Contact", vec![tick]);
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[0])), Risk::External);
}

#[test]
fn a_page_of_the_settings_is_only_opened() {
    let rows = |name| vec![el(1, "row", name), el(2, "button", name)];
    let w = window(&settings(), "General", rows("AirDrop"));
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[0])), Risk::Reversible);
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[1])), Risk::External);
    // In a dialog a row may be the choice itself, and elsewhere it may be a person or a device.
    let w = dialog(&settings(), "General", rows("AirDrop"));
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[0])), Risk::External);
    let w = window(&finder(), "Send to", rows("AirDrop"));
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[0])), Risk::External);
    // The private pages stay closed.
    let w = window(&settings(), "General", rows("Privacy & Security"));
    assert_eq!(risk_of(WORDS, &w, click(&w.elements[0])), Risk::Refuse);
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
