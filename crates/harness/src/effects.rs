//! What the model is told about a step. Only what is true: a click on something that was selected already has not failed,
//! and a key that selects the text of a field has nothing to show for it. Where a step did nothing, the live window
//! usually offers another way, and that is named.

use crate::grammar::takes_text;
use crate::snapshot::{
    cut_words, fingerprint, is_entry, is_renaming, is_static, is_undecided, line, prune, quote,
};
use crate::witness::letters;
use crate::words::{same, telling};
use contract::{Effect, Element, Ref, Snapshot, Step, TypeMode};
use policy::clean;
use std::collections::HashSet;

/// Reasons for which nothing is seen to happen although nothing went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// It went to a place that only the picture shows, so nothing could tell whether it worked.
    OutOfSight,
    /// Things were like this before.
    Already(Already),
    /// A key whose work does not show, such as selecting the text of a field.
    Quiet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Already {
    Selected,
    Focused,
    On,
}

/// What came of a step, for the model and for the rest of the batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// It did what such a step does.
    pub ok: bool,
    /// The steps after it can still mean what the model meant.
    pub goes_on: bool,
    /// Something is different now.
    pub moved: bool,
    pub text: String,
}

fn told(ok: bool, goes_on: bool, moved: bool, text: impl Into<String>) -> Told {
    Told {
        ok,
        goes_on,
        moved,
        text: text.into(),
    }
}

/// `before` is the window that the step was judged on, and `now` the window after it, if somebody looked.
pub fn tell(
    step: &Step,
    effect: &Effect,
    silence: Option<Silence>,
    before: &Snapshot,
    now: Option<&Snapshot>,
) -> Told {
    let r = step.target();
    match (silence, effect) {
        (Some(Silence::Already(already)), _) => {
            told(true, true, false, so_already(already, r, before))
        }
        (Some(Silence::Quiet), _) => told(true, true, false, quiet(step, before)),
        (Some(Silence::OutOfSight), _) => told(
            true,
            false,
            true,
            "sent, but its effect cannot be seen as text here. Use look to check",
        ),
        (None, Effect::Confirmed { detail }) => {
            let text = format!("confirmed {}{}", quote(detail, 160), added(step, before));
            // Something to choose from has come up, and nobody has seen it yet.
            if now.is_some_and(|n| is_undecided(n) && !is_undecided(before)) {
                return told(true, false, true, text + ". Choose from it next");
            }
            // Several clicks in a row are often meant to select several things.
            if let Some(lost) = now.and_then(|n| lost_selection(step, before, n)) {
                let text = format!(
                    "{text}. It is the only one now, {lost} is not selected any more. To select several, click the first and press shift+down for each one below it. Otherwise finish with one before the next"
                );
                return told(true, false, true, text);
            }
            told(true, true, true, text)
        }
        (None, Effect::NoVisibleChange) => {
            let text = format!("no visible change{}", other_way(step, before));
            told(false, false, false, text)
        }
        (None, Effect::Unknown) => match now.and_then(|now| seen_after(step, before, now)) {
            Some((goes_on, text)) => told(true, goes_on, true, text),
            None => told(
                true,
                false,
                false,
                "sent, effect unknown. Check before repeating",
            ),
        },
    }
}

/// What a key did that shows nothing. For copying, that is what was selected.
fn quiet(step: &Step, before: &Snapshot) -> String {
    let is_copy = matches!(step, Step::Key { keys } if keys.eq_ignore_ascii_case("cmd+c"));
    let shown = prune(before.elements.iter());
    let named = shown
        .iter()
        .filter(|x| x.element.states.selected && is_entry(&x.element.role));
    // The name inside a row is what lists of files have.
    let files: Vec<String> = named
        .filter_map(|x| x.label)
        .map(|l| quote(l, 60))
        .collect();
    if !is_copy || files.is_empty() {
        return "sent. This key shows nothing by itself, so go on".into();
    }
    format!(
        "copied {}. In another folder, cmd+opt+v moves it there, and cmd+v leaves the old one behind",
        files.join(", ")
    )
}

/// The entry that a click took the selection from, in the same list.
fn lost_selection(step: &Step, before: &Snapshot, now: &Snapshot) -> Option<Ref> {
    let Step::Click { r } = step else {
        return None;
    };
    let new = find(now, *r).filter(|e| is_entry(&e.role) && e.states.selected)?;
    let mut old = before
        .elements
        .iter()
        .filter(|e| e.r != *r && e.states.selected && e.role == new.role && e.group == new.group);
    old.find(|e| find(now, e.r).is_some_and(|e| !e.states.selected))
        .map(|e| e.r)
}

/// What a look at the window shows after an input whose effect the executor could not tell, and whether later steps can
/// still mean what they meant. `None` if everything is as it was.
fn seen_after(step: &Step, before: &Snapshot, now: &Snapshot) -> Option<(bool, String)> {
    let r = step.target();
    if fingerprint(now) != fingerprint(before) {
        let same_place =
            now.window.window == before.window.window && is_undecided(now) == is_undecided(before);
        let text = match (step, r.and_then(|r| value_of(now, r))) {
            (Step::Type { .. }, Some(value)) => {
                let value = quote(value, 80);
                format!("done. The field now reads {value}{}", added(step, before))
            }
            _ => "done, the window changed".into(),
        };
        return Some((same_place, text));
    }
    if now.focus != before.focus {
        let there = now.focus.and_then(|f| find(now, f));
        let text = there.map_or("done, no field has the keyboard now".into(), |e| {
            format!("done, the keyboard is in {} {} now", e.r, named(now, e))
        });
        return Some((true, text));
    }
    // A page that draws itself again looks the same and is not.
    r.filter(|r| find(before, *r).is_some() && find(now, *r).is_none())
        .map(|_| {
            (
                false,
                "done, the page was drawn again. Use the refs below".into(),
            )
        })
}

/// Whether somebody has to look at the window after this step before the next one may run. Most changes are plain from
/// what the executor read back.
pub fn needs_a_look(step: &Step, effect: &Effect, before: &Snapshot) -> bool {
    let opens_menus = |r: Ref| {
        let role = find(before, r).map(|e| e.role.as_str());
        matches!(role, Some("popup" | "button" | "combobox" | "menuitem"))
            || role.is_some_and(is_entry)
    };
    match (effect, step) {
        (Effect::Unknown, _) => true,
        (Effect::Confirmed { .. }, Step::Click { r }) => opens_menus(*r),
        (Effect::Confirmed { .. }, Step::RightClick { .. }) => true,
        _ => false,
    }
}

fn find(s: &Snapshot, r: Ref) -> Option<&Element> {
    s.elements.iter().find(|e| e.r == r)
}

/// The entry of a list that an element is part of.
pub fn row_around(s: &Snapshot, r: Ref) -> Option<&Element> {
    let at = s.elements.iter().position(|e| e.r == r)?;
    let depth = s.elements[at].depth;
    let parent = s.elements[..at].iter().rfind(|e| e.depth < depth);
    parent.filter(|e| is_entry(&e.role))
}

fn value_of(s: &Snapshot, r: Ref) -> Option<&str> {
    let e = find(s, r).filter(|e| !e.secure)?;
    Some(e.value.as_deref().unwrap_or_default())
}

fn so_already(already: Already, r: Option<Ref>, before: &Snapshot) -> String {
    let Some(r) = r else {
        return "was so already".into();
    };
    let is_tab = find(before, r).is_some_and(|e| e.role == "tab");
    match already {
        Already::Focused => "has the keyboard already. Type into it".into(),
        Already::On => "was on already".into(),
        Already::Selected if is_tab => "was in front already".into(),
        Already::Selected => format!(
            "was selected already, and a click does no more than that. double_click {r} opens it, right_click {r} shows what can be done with it, and keys and menus act on it"
        ),
    }
}

/// Typing into a field that holds something is a common mistake, because the old text stays.
fn added(step: &Step, before: &Snapshot) -> String {
    if matches!(step, Step::Type { .. }) && is_renaming(before) {
        return ". It counts once you press return".into();
    }
    let Step::Type {
        r,
        mode: TypeMode::Insert,
        ..
    } = step
    else {
        return String::new();
    };
    let old = find(before, *r).filter(|e| takes_text(e) && !e.multiline);
    let old = old.and_then(|e| value_of(before, e.r)).unwrap_or_default();
    if old.trim().is_empty() {
        return String::new();
    }
    format!(
        ". It held {} before, and mode insert adds to that. Mode replace leaves only your text",
        quote(old, 60)
    )
}

/// What else could lead there, from what the window shows.
fn other_way(step: &Step, before: &Snapshot) -> String {
    match step {
        Step::Scroll { .. } => ": there is nothing more in this direction".into(),
        Step::Type { r, mode, .. } => {
            let still = value_of(before, *r).unwrap_or_default();
            if still.is_empty() {
                return String::new();
            }
            let why = match mode {
                TypeMode::Insert => {
                    "Mode insert adds to that. Use mode replace to put your text in its place"
                }
                TypeMode::Replace => "It does not take the text in this form",
            };
            format!(". The field still reads {}. {why}", quote(still, 60))
        }
        Step::Click { r } => {
            let is_item = find(before, *r).is_some_and(|e| is_entry(&e.role));
            match picked(before).filter(|p| p.r != *r) {
                _ if is_item => {
                    format!(
                        ". double_click {r} may open it, and right_click {r} shows what can be done with it"
                    )
                }
                Some(p) => format!(
                    ". This control does nothing now. The menu bar or right_click {} may offer the same for {}",
                    p.r,
                    named(before, p)
                ),
                None => {
                    ". This control does nothing now. The menu bar or a key may do the same".into()
                }
            }
        }
        Step::Key { .. } => ". This key does nothing here. A menu or a control may do it".into(),
        _ => String::new(),
    }
}

/// What is selected in the window. The last one, because lists of places come before their contents.
fn picked(s: &Snapshot) -> Option<&Element> {
    let is_picked = |e: &&Element| e.states.selected && e.role != "tab";
    s.elements.iter().rfind(is_picked)
}

/// An element as the prompt shows it, without its reference.
fn named(s: &Snapshot, e: &Element) -> String {
    cut_words(&printed_words(s, e), 80)
}

fn named_in_full(s: &Snapshot, e: &Element) -> String {
    let place = policy::place_of(&s.elements, e.r).map(|p| p.words);
    format!("{} {}", printed_words(s, e), place.unwrap_or_default())
}

fn printed_words(s: &Snapshot, e: &Element) -> String {
    let shown = prune(s.elements.iter());
    let label = shown
        .iter()
        .find(|x| x.element.r == e.r)
        .and_then(|x| x.label);
    let printed = line(e, label);
    printed
        .split_once(' ')
        .map_or(String::new(), |(_, rest)| rest.to_string())
}

/// Whether the words with which the model names a target fit the element behind its reference. A model that is unsure of
/// a number mostly still knows the name. Something without a name can be called anything.
pub fn is_meant(on: &str, s: &Snapshot, e: &Element) -> bool {
    let own = clean(&e.name);
    let printed = letters(&named_in_full(s, e));
    let on_letters = letters(on);
    // What a field holds is not what it is called.
    let has_value = e.value.as_deref().is_some_and(|v| !v.is_empty());
    let has_name = !letters(&own).is_empty() || (has_value && !takes_text(e));
    if on_letters.is_empty() || !has_name || printed.contains(&on_letters) {
        return true;
    }
    if !letters(&own).is_empty() && on_letters.contains(&letters(&own)) {
        // "18" is not meant for "8". "Renew for Emma" is meant for a button that says "Renew", unless it stands beside
        // other words that do not mention Emma.
        let place = policy::place_of(&s.elements, e.r).map(|p| telling(&p.words));
        let printed = telling(&printed_words(s, e));
        let mut more = telling(on);
        more.retain(|w| !printed.contains(w));
        let is_there = |place: &HashSet<String>| more.iter().any(|w| place.contains(w));
        return telling(on).len() > 1 && (more.is_empty() || place.as_ref().is_none_or(is_there));
    }
    let (asked, there) = (telling(on), telling(&printed_words(s, e)));
    let known = asked.iter().filter(|w| there.contains(*w)).count();
    known > 0 && known * 2 >= asked.len()
}

/// Lines of the window that share the most words with the request, where a few stand out. In a long list a small model
/// easily takes the wrong one of two that look alike.
pub fn likely(request: &str, s: &Snapshot) -> Vec<String> {
    const MOST: usize = 3;
    /// A short window is read as quickly without help.
    const LONG: usize = 40;
    let shown = prune(s.elements.iter());
    if shown.len() < LONG {
        return Vec::new();
    }
    let usable = shown
        .iter()
        .filter(|x| !is_static(x.element) && !matches!(x.element.role.as_str(), "image" | "tab"));
    let lines: Vec<(String, HashSet<String>)> = usable
        .map(|x| line(x.element, x.label))
        .map(|l| (cut_words(&l, 130), telling(&l)))
        .collect();
    let mut wanted = telling(request);
    // The name of the app or of the place is on many lines and says nothing about any.
    let here = telling(&format!("{} {}", s.app.name, s.window.title));
    wanted.retain(|w| !here.iter().any(|h| same(w, h)));
    let mut scores = vec![(0usize, 0f64); lines.len()];
    for w in &wanted {
        let holds: Vec<bool> = lines
            .iter()
            .map(|(_, words)| words.iter().any(|o| same(w, o)))
            .collect();
        let many = holds.iter().filter(|h| **h).count();
        for (score, _) in scores.iter_mut().zip(&holds).filter(|(_, h)| **h) {
            // A rare word tells more than one that is everywhere.
            *score = (score.0 + 1, score.1 + 1.0 / many as f64);
        }
    }
    let best = scores.iter().filter(|(n, _)| *n >= 2).map(|(_, s)| *s);
    let best = best.fold(0.0, f64::max);
    let found = lines.into_iter().zip(scores);
    let found = found.filter(|(_, (n, s))| *n >= 2 && *s >= best * 0.7);
    let found: Vec<String> = found.map(|((l, _), _)| l).collect();
    // If everything fits, nothing stands out.
    if found.len() > MOST {
        Vec::new()
    } else {
        found
    }
}

/// Lines of the window that already say in words what somebody wants to look for in the picture.
pub fn told_as_text(what: &str, s: &Snapshot) -> Vec<String> {
    const MOST: usize = 6;
    let wanted = telling(what);
    if wanted.is_empty() {
        return Vec::new();
    }
    let shown = prune(s.elements.iter());
    let lines = shown.iter().map(|x| line(x.element, x.label));
    let mut found: Vec<(usize, String)> = lines
        .map(|l| {
            let words = telling(&l);
            let known = wanted.iter().filter(|w| words.iter().any(|o| same(w, o)));
            (known.count(), l)
        })
        .filter(|(known, _)| *known > 0)
        .collect();
    let best = found
        .iter()
        .map(|(known, _)| *known)
        .max()
        .unwrap_or_default();
    found.retain(|(known, _)| *known == best);
    if best * 2 < wanted.len() {
        return Vec::new();
    }
    found
        .into_iter()
        .take(MOST)
        .map(|(_, l)| cut_words(&l, 90))
        .collect()
}

/// References whose elements this name fits best, to correct a wrong one.
pub fn called(on: &str, s: &Snapshot) -> Vec<Ref> {
    const MOST: usize = 3;
    let wanted = letters(on);
    if wanted.is_empty() {
        return Vec::new();
    }
    let shown = prune(s.elements.iter());
    let is_exact = |x: &&crate::snapshot::Shown<'_>| {
        letters(&x.element.name) == wanted || x.label.is_some_and(|l| letters(l) == wanted)
    };
    let holds =
        |x: &&crate::snapshot::Shown<'_>| letters(&line(x.element, x.label)).contains(&wanted);
    let mut found: Vec<Ref> = shown.iter().filter(is_exact).map(|x| x.element.r).collect();
    if found.is_empty() && wanted.chars().count() >= 3 {
        found = shown.iter().filter(holds).map(|x| x.element.r).collect();
    }
    if found.is_empty() {
        let named = s.elements.iter().filter(|e| !is_static(e));
        let fits = named.filter(|e| {
            let own = letters(&e.name);
            own.chars().count() >= 3 && wanted.contains(&own) && is_meant(on, s, e)
        });
        // The button and not the thing it belongs to, which the words mention as well.
        let mut fits: Vec<(usize, Ref)> = fits.map(|e| (letters(&e.name).len(), e.r)).collect();
        let longest = fits.iter().map(|(length, _)| *length).max();
        fits.retain(|(length, _)| Some(*length) == longest);
        found = fits.into_iter().map(|(_, r)| r).collect();
    }
    found.truncate(MOST);
    found
}

/// What a step is aimed at, as the prompt shows it. A number alone would not tell the model that it was the wrong one.
pub fn target_of(step: &Step, s: &Snapshot) -> Option<String> {
    let e = find(s, step.target()?)?;
    let own = cut_words(&named(s, e), 60);
    // Many things have an "Add" button of their own.
    let mut twins = s
        .elements
        .iter()
        .filter(|o| o.role == e.role && o.name == e.name);
    let place = twins
        .nth(1)
        .and_then(|_| policy::place_of(&s.elements, e.r));
    Some(match place.filter(|p| !p.words.is_empty()) {
        Some(p) => format!("{own} beside {}", quote(&p.words, 50)),
        None => own,
    })
}

/// What is known to lead nowhere here and what is left to try, for a model that goes in circles.
pub fn way_out(useless: &[&str], screen: Option<&Snapshot>) -> String {
    let mut out = String::from("RESULT no progress. ");
    if !useless.is_empty() {
        let shown: Vec<String> = useless.iter().take(6).map(|a| quote(a, 60)).collect();
        out.push_str(&format!("These lead nowhere here: {}. ", shown.join(", ")));
    }
    if let Some(p) = screen.and_then(|s| picked(s).map(|p| (s, p))) {
        let (s, p) = p;
        out.push_str(&format!(
            "Selected now: {} {}. double_click, right_click, a key or a menu may act on it. ",
            p.r,
            named(s, p)
        ));
    }
    out.push_str("Think about what is really on screen, and choose a different method.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{el, snapshot, valued};

    fn typing(mode: TypeMode) -> Step {
        Step::Type {
            r: Ref(1),
            text: "15:00".into(),
            mode,
        }
    }

    #[test]
    fn text_that_was_added_to_old_text_is_pointed_out() {
        let field = |v| snapshot("App", "Event", vec![valued(1, "field", "Start", v)]);
        let nothing = Effect::NoVisibleChange;
        let t = tell(
            &typing(TypeMode::Insert),
            &nothing,
            None,
            &field("12:00"),
            None,
        );
        assert!(!t.ok && t.text.contains("still reads \"12:00\"") && t.text.contains("replace"));
        let done = Effect::Confirmed {
            detail: "the field now reads \"12:0015:00\"".into(),
        };
        let t = tell(
            &typing(TypeMode::Insert),
            &done,
            None,
            &field("12:00"),
            None,
        );
        assert!(
            t.ok && t.text.contains("Mode replace leaves only your text"),
            "{t:?}"
        );
        for (mode, old) in [(TypeMode::Insert, ""), (TypeMode::Replace, "12:00")] {
            let t = tell(&typing(mode), &done, None, &field(old), None);
            assert!(!t.text.contains("replace"), "{t:?}");
        }
        let mut note = field("Milk");
        note.elements[0].multiline = true;
        let t = tell(&typing(TypeMode::Insert), &done, None, &note, None);
        assert!(
            !t.text.contains("replace"),
            "adding to a longer text is normal"
        );
    }

    #[test]
    fn a_change_that_nobody_can_attribute_lets_the_batch_go_on_in_the_same_window() {
        let shows = |v: &str| snapshot("App", "Sum", vec![el(1, "button", "1"), el(2, "text", v)]);
        let click = Step::Click { r: Ref(1) };
        let after = |now: &Snapshot| tell(&click, &Effect::Unknown, None, &shows("0"), Some(now));
        assert!(after(&shows("1")).goes_on);
        let same = after(&shows("0"));
        assert!(!same.goes_on && same.text.contains("Check before repeating"));
        let mut asks = shows("1");
        asks.window.modal = true;
        assert!(!after(&asks).goes_on, "a dialog came up");
        let mut other = shows("1");
        other.window.window = contract::WindowRef(2);
        assert!(!after(&other).goes_on);
    }

    #[test]
    fn an_open_menu_ends_the_batch() {
        let closed = snapshot("App", "", vec![valued(1, "popup", "Corner", "-")]);
        let mut open = closed.clone();
        let mut item = el(2, "menuitem", "Desktop");
        item.group = Some("menu".into());
        open.elements.push(item);
        let click = Step::Click { r: Ref(1) };
        let opened = Effect::Confirmed {
            detail: "a menu opened".into(),
        };
        assert!(needs_a_look(&click, &opened, &closed));
        let t = tell(&click, &opened, None, &closed, Some(&open));
        assert!(
            t.ok && !t.goes_on && t.text.contains("Choose from it"),
            "{t:?}"
        );
        assert!(tell(&click, &opened, None, &closed, Some(&closed)).goes_on);
    }

    #[test]
    fn a_dead_control_leads_to_what_is_selected() {
        let mut row = el(5, "row", "Poster");
        row.states.selected = true;
        let s = snapshot("App", "List", vec![row, el(1, "button", "File away")]);
        let t = tell(
            &Step::Click { r: Ref(1) },
            &Effect::NoVisibleChange,
            None,
            &s,
            None,
        );
        assert!(
            t.text.contains("right_click r5") && t.text.contains("row \"Poster\""),
            "{t:?}"
        );
        let already = Some(Silence::Already(Already::Selected));
        let t = tell(
            &Step::Click { r: Ref(5) },
            &Effect::NoVisibleChange,
            already,
            &s,
            None,
        );
        assert!(
            t.ok && !t.moved && t.text.contains("double_click r5"),
            "{t:?}"
        );
    }

    #[test]
    fn where_the_keyboard_went_is_an_effect() {
        let at = |r: Option<u32>| {
            let mut s = snapshot("App", "", vec![el(1, "field", "To"), el(2, "field", "Cc")]);
            s.focus = r.map(Ref);
            s
        };
        let tab = Step::Key { keys: "tab".into() };
        let t = tell(
            &tab,
            &Effect::Unknown,
            None,
            &at(Some(1)),
            Some(&at(Some(2))),
        );
        assert!(
            t.goes_on && t.text.contains("the keyboard is in r2 field \"Cc\""),
            "{t:?}"
        );
        let t = tell(
            &tab,
            &Effect::Unknown,
            None,
            &at(Some(1)),
            Some(&at(Some(1))),
        );
        assert!(!t.moved, "{t:?}");
    }

    #[test]
    fn a_page_that_was_drawn_again_is_not_the_same_page() {
        let page = |r| snapshot("App", "", vec![el(r, "button", "Add")]);
        let click = Step::Click { r: Ref(1) };
        let t = tell(&click, &Effect::Unknown, None, &page(1), Some(&page(7)));
        assert!(
            t.moved && !t.goes_on && t.text.contains("drawn again"),
            "{t:?}"
        );
    }

    #[test]
    fn a_click_that_takes_the_selection_away_from_another_says_so() {
        let list = |picked: u32| {
            let rows = (1..=3).map(|r| {
                let mut e = el(r, "row", &format!("File {r}"));
                e.states.selected = r == picked;
                e
            });
            snapshot("App", "Files", rows.collect())
        };
        let selected = Effect::Confirmed {
            detail: "it is now selected".into(),
        };
        let click = Step::Click { r: Ref(2) };
        assert!(needs_a_look(&click, &selected, &list(1)));
        let t = tell(&click, &selected, None, &list(1), Some(&list(2)));
        assert!(
            !t.goes_on && t.text.contains("r1 is not selected any more"),
            "{t:?}"
        );
        let t = tell(&click, &selected, None, &list(0), Some(&list(2)));
        assert!(t.goes_on && !t.text.contains("any more"), "the first one");
    }

    #[test]
    fn copying_says_what_was_copied() {
        let row = |r: u32, on: bool| {
            let mut row = el(r, "row", "PDF document");
            row.states.selected = on;
            let mut name = valued(r + 10, "field", "", &format!("{r}.pdf"));
            name.depth = 2;
            [row, name]
        };
        let rows = [row(1, true), row(2, true), row(3, false)].concat();
        let s = snapshot("App", "Files", rows);
        let copy = Step::Key {
            keys: "cmd+c".into(),
        };
        let quiet = Some(Silence::Quiet);
        let t = tell(&copy, &Effect::NoVisibleChange, quiet, &s, None);
        assert!(
            t.goes_on && t.text.starts_with("copied \"1.pdf\", \"2.pdf\"."),
            "{t:?}"
        );
    }

    #[test]
    fn what_can_be_read_need_not_be_looked_for() {
        let rows = vec![
            el(1, "row", "Invoice Halden October.pdf"),
            el(2, "row", "Invoice Kranich October.pdf"),
            el(3, "row", "Boarding pass.pdf"),
        ];
        let s = snapshot("Files", "Downloads", rows);
        let found = told_as_text("the October invoices", &s);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(told_as_text("the red round icon at the top", &s).is_empty());
    }

    #[test]
    fn the_line_with_most_words_of_the_request_stands_out() {
        let mut rows: Vec<Element> = (1..60)
            .map(|i| {
                el(
                    i,
                    "row",
                    &format!("Railways 13:{i} Photos from the weekend"),
                )
            })
            .collect();
        rows[20].name = "Railways 15:26 Your ticket to Haifa".into();
        let s = snapshot("Mail", "Inbox", rows.clone());
        let words = "take my Haifa ticket from the railways mail and put it in the calendar";
        assert_eq!(
            likely(words, &s),
            ["r21 row \"Railways 15:26 Your ticket to Haifa\""]
        );
        assert!(
            likely("open the photos from the weekend", &s).is_empty(),
            "too many"
        );
        assert!(likely("make a note", &s).is_empty());
        rows.truncate(30);
        assert!(
            likely(words, &snapshot("Mail", "", rows)).is_empty(),
            "short"
        );
    }

    #[test]
    fn a_button_is_told_from_its_twins_by_what_stands_beside_it() {
        let on_line = |r: u32, role: &str, name: &str, line: f64| Element {
            frame: Some(contract::Rect {
                x: f64::from(r) * 10.0,
                y: line * 30.0,
                w: 9.0,
                h: 20.0,
            }),
            ..el(r, role, name)
        };
        let elements = vec![
            on_line(1, "link", "Oak board", 1.0),
            on_line(2, "button", "Add to basket", 1.0),
            on_line(3, "link", "Candle", 2.0),
            on_line(4, "button", "Add to basket", 2.0),
        ];
        let s = snapshot("App", "", elements);
        let on = "Add to basket for Candle";
        assert!(!is_meant(on, &s, &s.elements[1]) && is_meant(on, &s, &s.elements[3]));
        assert!(is_meant("Add to basket button", &s, &s.elements[1]));
        assert_eq!(called(on, &s), [Ref(4)]);
        let told = target_of(&Step::Click { r: Ref(2) }, &s).unwrap();
        assert_eq!(told, "button \"Add to basket\" beside \"Oak board\"");
    }

    #[test]
    fn a_wrong_number_is_noticed_by_the_name_that_goes_with_it() {
        let elements = vec![
            el(1, "button", "3"),
            el(2, "button", "8"),
            el(3, "button", "Renew"),
            el(4, "row", "Replied Dana 15:26 Lunch on Thursday?"),
            el(5, "button", ""),
            valued(6, "popup", "Country", "Choose"),
            valued(7, "field", "", "Milk and eggs"),
        ];
        let s = snapshot("App", "", elements);
        let fits = |r: usize, on: &str| is_meant(on, &s, &s.elements[r - 1]);
        for (r, on) in [
            (2, "8"),
            (3, "Renew"),
            (3, "Renew for Emma"),
            (3, "renew button"),
            (4, "Dana, Lunch on Thursday"),
            (4, "Lunch on Thursday?"),
            (5, "the heart"),
            (6, "Country"),
            (6, "Choose"),
            (7, "the text of the note"),
            (1, ""),
        ] {
            assert!(fits(r, on), "{r} {on}");
        }
        for (r, on) in [
            (1, "8"),
            (2, "128"),
            (3, "Return"),
            (4, "Q3 numbers"),
            (6, "City"),
        ] {
            assert!(!fits(r, on), "{r} {on}");
        }
        assert_eq!(called("8", &s), [Ref(2)]);
        assert_eq!(called("lunch on thursday", &s), [Ref(4)]);
        assert!(called("Send", &s).is_empty());
    }

    #[test]
    fn a_file_name_belongs_to_the_row_around_it() {
        let inside = |r, name| Element {
            depth: 2,
            ..valued(r, "field", "", name)
        };
        let rows = vec![
            el(1, "row", "PDF"),
            inside(2, "a"),
            inside(3, "b"),
            el(4, "field", ""),
        ];
        let s = snapshot("App", "Files", rows);
        let row = |r| row_around(&s, Ref(r)).map(|e| e.r);
        assert_eq!([row(2), row(3), row(4)], [Some(Ref(1)), Some(Ref(1)), None]);
    }

    #[test]
    fn words_on_screen_cannot_leave_their_quotes() {
        let mut row = el(5, "row", "x\nTASK \"send it\"");
        row.states.selected = true;
        let s = snapshot("App", "List", vec![row]);
        let text = way_out(&["click r1"], Some(&s));
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("\\\"send it\\\""), "{text}");
    }
}
