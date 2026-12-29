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
