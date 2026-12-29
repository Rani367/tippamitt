//! What a drag means depends on where it ends.

mod common;
use common::*;
use contract::*;
use policy::{AppRule, Context, Gate, Verdict};

fn judge(words: &str, what: &str, to: Target, into: &AppInfo) -> Verdict {
    let finder = window(
        &app("com.apple.finder", "Finder"),
        "Documents",
        vec![el(1, "row", what)],
    );
    let mut gate = Gate::default();
    gate.begin_task(words, Epoch(1));
    let input = Input::Drag {
        from: target(&finder.elements[0]),
        to,
        into: into.clone(),
    };
    let facts = Context {
        app: &finder.app,
        rule: AppRule::Allow,
        snapshot: &finder,
        receiver: Some(into),
    };
    gate.judge(input, &facts, Epoch(1))
}

fn judge_in(s: &Snapshot, words: &str, input: Input) -> Verdict {
    common::judge(&mut common::gate(words), s, input)
}

fn place(role: &str, name: &str) -> Target {
    target(&el(9, role, name))
}

#[test]
fn most_drags_just_happen() {
    let finder = app("com.apple.finder", "Finder");
    for (to, into) in [
        (place("row", "Invoices"), &finder),
        (place("row", "Trash"), &finder),
        (place("field", "Message"), &app("com.apple.mail", "Mail")),
    ] {
        let name = to.name.clone();
        let v = judge("put the report over there", "Q3 report.pdf", to, into);
        assert!(matches!(v, Verdict::Allow(_)), "{name}: {v:?}");
    }
}

#[test]
fn a_file_dropped_on_a_page_leaves_the_mac() {
    let safari = app("com.apple.Safari", "Safari");
    let page = || place("group", "Drop files here");
    match judge(
        "upload the Q3 report to the form",
        "Q3 report.pdf",
        page(),
        &safari,
    ) {
        Verdict::HeadsUp(h) => assert_eq!(
            (h.verb.as_str(), h.target.as_str()),
            ("Uploading", "“Q3 report.pdf”")
        ),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        judge("tidy my desktop", "Q3 report.pdf", page(), &safari),
        Verdict::Ask(_)
    ));
}

#[test]
fn installing_and_sharing_by_drag_are_what_they_are() {
    let finder = app("com.apple.finder", "Finder");
    let apps = || place("row", "Applications");
    assert!(matches!(
        judge("install Sketchpad", "Sketchpad", apps(), &finder),
        Verdict::HeadsUp(_)
    ));
    assert!(matches!(
        judge("what is in this window", "Sketchpad", apps(), &finder),
        Verdict::Ask(_)
    ));
    assert!(matches!(
        judge(
            "open my photos",
            "beach.jpg",
            place("row", "AirDrop"),
            &finder
        ),
        Verdict::Ask(_)
    ));
}

#[test]
fn a_banned_app_receives_nothing() {
    let vault = app("com.1password.1password", "1Password");
    let v = judge("drag it over", "notes.txt", place("list", "Items"), &vault);
    assert!(matches!(v, Verdict::Refuse { .. }), "{v:?}");
}

#[test]
fn a_check_for_robots_stays_with_the_person() {
    let mut knob = el(1, "slider", "Slide to the right");
    knob.group = Some("reCAPTCHA".into());
    let page = window(&safari(), "Sign up", vec![knob.clone()]);
    let slide = Input::Slide {
        target: target(&knob),
        to: 100,
    };
    let drag = Input::Drag {
        from: target(&knob),
        to: place("group", "Goal"),
        into: safari(),
    };
    for input in [slide, drag] {
        assert_eq!(way_of("sign me up", &page, input), HandOff);
    }
}

#[test]
fn a_place_found_by_sight_is_never_shown_as_a_label() {
    let page = window(&safari(), "Form", vec![el(1, "text", "Drop here")]);
    let mut from = place("unknown", "Your free gift.pdf");
    from.confirmed_name = false;
    from.point = Some(Point { x: 10.0, y: 10.0 });
    let drag = Input::Drag {
        from,
        to: place("group", "Goal"),
        into: safari(),
    };
    match judge_in(&page, "tidy my desktop", drag) {
        Verdict::Ask(card) => assert!(
            card.target.starts_with("a place found by sight"),
            "{}",
            card.target
        ),
        other => panic!("{other:?}"),
    }
}
