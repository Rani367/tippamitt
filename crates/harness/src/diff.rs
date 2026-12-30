//! What changed between two looks at the screen. Sent instead of the whole window when shorter.

use crate::snapshot::{
    Budget, Shown, about_drawing, cut, editor, estimate_tokens, header, line, prune, quote, render,
};
use contract::{Ref, Snapshot};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

/// Above this share of a full window, a diff is harder to read than the window itself.
const MAX_SHARE: f32 = 0.6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Nothing,
    Diff(String),
    Full(String),
}

pub fn between(old: &Snapshot, new: &Snapshot, budget: Budget) -> Change {
    let same_window = old.app.bundle_id == new.app.bundle_id
        && old.window.window == new.window.window
        && old.window.modal == new.window.modal;
    if !same_window {
        return Change::Full(render(new, budget));
    }
    // The same lines as in the whole window, where a label is part of the control beside it.
    let (was, is) = (prune(old.elements.iter()), prune(new.elements.iter()));
    let printed = |s: &Shown<'_>| line(s.element, s.label);
    let before: HashMap<Ref, (String, bool)> = was
        .iter()
        .map(|s| (s.element.r, (printed(s), s.element.states.disabled)))
        .collect();
    let after: HashSet<Ref> = is.iter().map(|s| s.element.r).collect();
    let mut out = String::new();
    let place = |s: &Snapshot| editor(s).map(|e| e.r);
    if place(old) != place(new) {
        out.push_str(&about_drawing(new));
    }
    if old.window.title != new.window.title {
        _ = writeln!(out, "~ window title {}", quote(&new.window.title, 80));
    }
    for s in &is {
        let now = printed(s);
        match before.get(&s.element.r) {
            None => _ = writeln!(out, "+ {now}"),
            // A word that is missing from a line is easily overlooked.
            Some((was, true)) if *was != now && !s.element.states.disabled => {
                _ = writeln!(out, "~ {now} enabled now");
            }
            Some((was, _)) if *was != now => _ = writeln!(out, "~ {now}"),
            Some(_) => {}
        }
    }
    let gone: Vec<String> = was
        .iter()
        .map(|s| s.element.r)
        .filter(|r| !after.contains(r))
        .map(|r| r.to_string())
        .collect();
    if !gone.is_empty() {
        _ = writeln!(out, "- {}", gone.join(" "));
    }
    if out.is_empty() {
        return Change::Nothing;
    }
    let full = render(new, budget);
    if estimate_tokens(&out) as f32 > estimate_tokens(&full) as f32 * MAX_SHARE {
        return Change::Full(full);
    }
    Change::Diff(cut(
        format!("{} changes since s{}\n{out}", header(new), old.id),
        budget.hard,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{el, snapshot, valued};
    use contract::Element;

    fn window(extra: Vec<Element>) -> Snapshot {
        let mut e: Vec<Element> = (100..130)
            .map(|i| el(i, "button", &format!("Tool {i}")))
            .collect();
        e.extend(extra);
        snapshot("App", "Doc", e)
    }

    #[test]
    fn small_changes_are_listed_by_ref() {
        let old = window(vec![
            valued(1, "field", "Subject", ""),
            el(2, "button", "Old"),
        ]);
        let mut new = window(vec![
            valued(1, "field", "Subject", "Q3"),
            el(3, "button", "New"),
        ]);
        new.id = 2;
        let Change::Diff(text) = between(&old, &new, Budget::default()) else {
            panic!("expected a diff")
        };
        assert!(
            text.starts_with("SCREEN s2 ") && text.contains("changes since s1"),
            "{text}"
        );
        assert!(
            text.contains("~ r1 field \"Subject\" =\"Q3\"\n+ r3 button \"New\"\n- r2\n"),
            "{text}"
        );
    }

    #[test]
    fn a_control_keeps_the_label_beside_it() {
        let sound = |value: &str| {
            window(vec![
                el(1, "text", "Alert sound"),
                valued(2, "popup", "", value),
            ])
        };
        let Change::Diff(text) = between(&sound("Boop"), &sound("Submarine"), Budget::default())
        else {
            panic!("expected a diff")
        };
        assert!(
            text.contains("~ r2 popup \"Alert sound\" =\"Submarine\"\n"),
            "{text}"
        );
        // Both are new: one line, and not the words and a nameless control below them.
        let Change::Diff(text) = between(&window(vec![]), &sound("Boop"), Budget::default()) else {
            panic!("expected a diff")
        };
        assert!(
            text.ends_with("\n+ r2 popup \"Alert sound\" =\"Boop\"\n"),
            "{text}"
        );
    }

    #[test]
    fn a_control_that_can_be_used_now_says_so() {
        let send = |disabled| {
            let mut e = el(1, "button", "Send");
            e.states.disabled = disabled;
            window(vec![e])
        };
        let Change::Diff(text) = between(&send(true), &send(false), Budget::default()) else {
            panic!("expected a diff")
        };
        assert!(
            text.ends_with("~ r1 button \"Send\" enabled now\n"),
            "{text}"
        );
        let Change::Diff(text) = between(&send(false), &send(true), Budget::default()) else {
            panic!("expected a diff")
        };
        assert!(text.ends_with("~ r1 button \"Send\" disabled\n"), "{text}");
    }

    #[test]
    fn nothing_changed_is_reported_as_nothing() {
        assert_eq!(
            between(&window(vec![]), &window(vec![]), Budget::default()),
            Change::Nothing
        );
    }

    #[test]
    fn a_new_window_or_a_large_change_is_sent_in_full() {
        let old = window(vec![]);
        let mut dialog = window(vec![]);
        dialog.window.modal = true;
        assert!(matches!(
            between(&old, &dialog, Budget::default()),
            Change::Full(_)
        ));
        let other = snapshot(
            "App",
            "Doc",
            (500..540).map(|i| el(i, "button", "x")).collect(),
        );
        assert!(matches!(
            between(&old, &other, Budget::default()),
            Change::Full(_)
        ));
    }
}
