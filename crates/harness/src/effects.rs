//! What the model is told about a step. Only what is true: a click on something that was selected already has not failed,
//! and a key that selects the text of a field has nothing to show for it. Where a step did nothing, the live window
//! usually offers another way, and that is named.

use crate::days::today;
use crate::forms::{is_same, order, why_not};
use crate::grammar::takes_text;
use crate::snapshot::{
    cut_words, fingerprint, is_entry, is_renaming, is_static, is_undecided, is_unreadable, line,
    prune, quote,
};
use crate::witness::{in_sidebar, letters};
use crate::words::{asks_to_move, same, spoken_digits, telling};
use contract::{Effect, Element, Ref, Snapshot, Step, TypeMode};
use policy::{clean, normalise};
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
    /// Another window or a menu came up as part of what was planned. Steps that are meant for it can follow.
    pub opened: bool,
    /// Something is different now.
    pub moved: bool,
    pub text: String,
}

fn told(ok: bool, goes_on: bool, moved: bool, text: impl Into<String>) -> Told {
    Told {
        ok,
        goes_on,
        opened: false,
        moved,
        text: text.into(),
    }
}

/// `before` is the window that the step was judged on, and `now` the window after it, if somebody looked. `picked` is the
/// entry that an earlier click selected.
pub fn tell(
    step: &Step,
    effect: &Effect,
    silence: Option<Silence>,
    before: &Snapshot,
    now: Option<&Snapshot>,
    picked: Option<Ref>,
) -> Told {
    let r = step.target();
    match (silence, effect) {
        (Some(Silence::Already(already)), _) => {
            told(true, true, false, so_already(already, r, before))
        }
        (Some(Silence::Quiet), _) => told(true, true, false, quiet(step, before)),
        // The model saw all of it in one picture, and chose its places there.
        (Some(Silence::OutOfSight), _) => told(
            true,
            true,
            true,
            if crate::snapshot::editor(before).is_some() {
                "sent. This page draws its text, so SIGHT and PICTURE show what came of it, and SCREEN does not"
            } else {
                "sent, but its effect cannot be seen as text here. Use look to check"
            },
        ),
        (None, Effect::Confirmed { detail }) => {
            let text = format!("confirmed {}{}", quote(detail, 160), added(step, before));
            // Something to choose from has come up, and nobody has seen it yet.
            if now.is_some_and(|n| is_undecided(n) && !is_undecided(before)) {
                return Told {
                    opened: true,
                    ..told(true, false, true, text + ". Choose from it next")
                };
            }
            // Several clicks in a row are often meant to select several things.
            if let Some(lost) = now
                .and_then(|n| lost_selection(step, before, n))
                .filter(|lost| picked == Some(*lost))
            {
                let text = format!(
                    "{text}. It is the only one now, {lost} is not selected any more. To select several, click the first and press shift+down for each one below it. Otherwise finish with one before the next"
                );
                return told(true, false, true, text);
            }
            told(true, true, true, text)
        }
        (None, Effect::NoVisibleChange) if is_open(step, before) => told(
            true,
            true,
            false,
            "is open already, as the title of the window says. Go on in it",
        ),
        (None, Effect::NoVisibleChange) => {
            let text = format!("no visible change{}", other_way(step, before));
            told(false, false, false, text)
        }
        (None, Effect::Unknown) if now.is_some_and(|n| is_turned_down(step, before, n)) => {
            let still = r.and_then(|r| value_of(before, r)).unwrap_or_default();
            let why = now.and_then(|n| refused_moment(step, n));
            let text = why.unwrap_or_else(|| {
                format!(
                    "the field did not take that and still reads {}. Write it in the same form",
                    quote(still, 60)
                )
            });
            told(false, false, false, text)
        }
        (None, Effect::Unknown) => match now.and_then(|now| seen_after(step, before, now)) {
            Some((goes_on, text)) => Told {
                opened: !goes_on,
                ..told(true, goes_on, true, text)
            },
            None => told(
                true,
                false,
                false,
                "sent, effect unknown. Check before repeating",
            ),
        },
    }
}

/// Whether the window shows the inside of the very thing that is to be opened, as when a folder in the sidebar was
/// clicked before.
fn is_open(step: &Step, s: &Snapshot) -> bool {
    let (Step::Click { r } | Step::DoubleClick { r }) = step else {
        return false;
    };
    let shown = prune(s.elements.iter());
    let entry = shown
        .iter()
        .find(|x| x.element.r == *r && is_entry(&x.element.role));
    let title = letters(&s.window.title);
    !title.is_empty() && entry.is_some_and(|x| letters(x.label.unwrap_or(&x.element.name)) == title)
}

/// Whether a field reads what it read before, although something else was typed. Dates in a form that a field does not
/// know are dropped without a word.
fn is_turned_down(step: &Step, before: &Snapshot, now: &Snapshot) -> bool {
    let Step::Type { r, text, .. } = step else {
        return false;
    };
    let (was, is) = (value_of(before, *r), value_of(now, *r));
    is.is_some_and(|v| !v.is_empty() && v != text) && was == is
}

/// Why a field keeps its day or time, if it was given another one.
fn refused_moment(step: &Step, s: &Snapshot) -> Option<String> {
    let Step::Type { r, text, .. } = step else {
        return None;
    };
    why_not(*r, text, s, today())
}

/// Whether a button brings a file from somewhere, which shows in a folder and not in the window with the button.
pub fn brings_a_file(name: &str) -> bool {
    const BRINGS: &str = "download downloads export herunterladen exportieren descargar descargas exportar telecharger exporter \
scarica scaricare esporta baixar transferir";
    const WITHIN: &[&str] = &[
        "ダウンロード",
        "書き出",
        "下载",
        "下載",
        "导出",
        "匯出",
        "הורד",
        "ייצא",
        "تنزيل",
        "تصدير",
    ];
    let normal = normalise(name);
    let is_said = normal.split(' ').any(|w| BRINGS.split(' ').any(|b| b == w));
    is_said || normal.starts_with("save to ") || WITHIN.iter().any(|w| name.contains(w))
}

/// What a key did that shows nothing. For copying, that is what was selected.
fn quiet(step: &Step, before: &Snapshot) -> String {
    match step {
        Step::Select { .. } => {
            return "sent. What is selected cannot be read back here, so go on".into();
        }
        Step::Hover { .. } => return "the pointer is there, and nothing came up".into(),
        Step::Click { .. } => {
            return "sent. What this brings goes into a folder, mostly Downloads, and shows nothing here. Do not press it again, and look for the file there".into();
        }
        _ => {}
    }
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
        // A menu that has gone is no obstacle, and one that has come up is.
        let same_place = now.window.window == before.window.window
            && (is_undecided(before) || !is_undecided(now));
        let text = match (step, r.and_then(|r| value_of(now, r))) {
            (Step::Type { text, .. }, Some(value)) => {
                let is_same = is_same(text, value, order(now, today()));
                let value = quote(value, 80);
                if is_same {
                    format!(
                        "done. The field now reads {value}, which is the same in its own way of writing it"
                    )
                } else {
                    format!("done. The field now reads {value}{}", added(step, before))
                }
            }
            _ => came_or_went(before, now)
                .or_else(|| picked_now(before, now))
                .unwrap_or("done, the window changed".into()),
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
                true,
                "done, the page was drawn again. Use the refs below".into(),
            )
        })
}

/// Which entries a list has gained or lost while the window went on showing the same place, and where that is. Files go
/// into the folder that is open, which is easily taken for the one that is selected.
fn came_or_went(before: &Snapshot, now: &Snapshot) -> Option<String> {
    const MOST: usize = 5;
    if now.window.title != before.window.title {
        return None;
    }
    let entries = |s: &Snapshot| -> Vec<String> {
        let shown = prune(s.elements.iter());
        let entries = shown.iter().filter(|x| is_entry(&x.element.role));
        entries
            .map(|x| clean(x.label.unwrap_or(&x.element.name)))
            .filter(|name| !name.is_empty())
            .collect()
    };
    let (was, is) = (entries(before), entries(now));
    let only_in = |a: &[String], b: &[String]| -> Vec<String> {
        let only = a.iter().filter(|x| !b.contains(x));
        only.map(|x| quote(x, 60)).collect()
    };
    let (new, gone) = (only_in(&is, &was), only_in(&was, &is));
    if new.is_empty() && gone.is_empty() || new.len() + gone.len() > MOST {
        return None;
    }
    let mut out = format!("done. In {}", quote(&now.window.title, 60));
    for (what, names) in [("new", new), ("gone", gone)] {
        if !names.is_empty() {
            out.push_str(&format!(" {what}: {}", names.join(", ")));
        }
    }
    Some(out)
}

/// Which entries of a list are selected, if that is different now. Several can only be acted on together if it is known
/// which ones they are.
fn picked_now(before: &Snapshot, now: &Snapshot) -> Option<String> {
    const MOST: usize = 8;
    let picked = |s: &Snapshot| -> Vec<(Ref, Option<String>, String)> {
        let shown = prune(s.elements.iter());
        let entries = shown
            .iter()
            .filter(|x| is_entry(&x.element.role) && x.element.states.selected);
        entries
            .map(|x| {
                let name = quote(x.label.unwrap_or(&x.element.name), 50);
                (x.element.r, x.element.group.clone(), name)
            })
            .collect()
    };
    let (was, is) = (picked(before), picked(now));
    let differs = |a: &[(Ref, Option<String>, String)], r: Ref| a.iter().all(|(o, ..)| *o != r);
    let group = is
        .iter()
        .find(|(r, ..)| differs(&was, *r))
        .or_else(|| was.iter().find(|(r, ..)| differs(&is, *r)))
        .map(|(_, group, _)| group.clone())?;
    let mut names: Vec<String> = is
        .into_iter()
        .filter(|(_, g, _)| *g == group)
        .map(|(.., name)| name)
        .collect();
    let more = names.len().saturating_sub(MOST);
    names.truncate(MOST);
    Some(match (names.len(), more) {
        (0, _) => "done, nothing is selected now".into(),
        (1, 0) => format!("done. Selected now: {}", names.join(", ")),
        (_, 0) => format!(
            "done. Selected now: {}. A key or menu acts on all of them",
            names.join(", ")
        ),
        _ => format!("done. Selected now: {} and {more} more", names.join(", ")),
    })
}

/// Where an element is after its page was drawn again, with a new reference. Only if there is no doubt: the same role
/// and name, and the same words beside it wherever several look alike.
pub fn drawn_again(r: Ref, before: &Snapshot, now: &Snapshot) -> Option<Ref> {
    let old = find(before, r).filter(|e| !letters(&e.name).is_empty())?;
    let is_twin = |e: &&Element| e.role == old.role && clean(&e.name) == clean(&old.name);
    let place = |s: &Snapshot, r: Ref| policy::place_of(&s.elements, r).map(|p| telling(&p.words));
    let was_alone = before.elements.iter().filter(is_twin).count() == 1;
    let found: Vec<Ref> = now.elements.iter().filter(is_twin).map(|e| e.r).collect();
    if let [one] = found.as_slice()
        && was_alone
    {
        return Some(*one);
    }
    let around = place(before, r)?;
    let mut fits = found
        .into_iter()
        .filter(|n| place(now, *n).is_some_and(|p| p == around));
    let first = fits.next()?;
    fits.next().is_none().then_some(first)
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
        // What came of it shows at both ends, and a question such as "Replace?" may have come up.
        (Effect::Unknown, _) | (Effect::Confirmed { .. }, Step::Drag { .. }) => true,
        (Effect::Confirmed { .. }, Step::Click { r }) => opens_menus(*r),
        (Effect::Confirmed { .. }, Step::RightClick { .. }) => true,
        _ => false,
    }
}

fn find(s: &Snapshot, r: Ref) -> Option<&Element> {
    s.elements.iter().find(|e| e.r == r)
}

/// A folder was clicked and only selected, and what comes next goes into the folder that is open. Whoever plans both
/// means the one that was clicked. Says which one is open instead.
pub fn is_only_selected(clicked: Ref, next: &Step, s: &Snapshot) -> Option<String> {
    const FINDER: &str = "com.apple.finder";
    const PUT_IN: &[&str] = &["cmd+shift+n", "cmd+v", "cmd+opt+v"];
    let puts_in =
        matches!(next, Step::Key { keys } if PUT_IN.contains(&keys.to_lowercase().as_str()));
    if s.app.bundle_id != FINDER || !puts_in {
        return None;
    }
    let shown = prune(s.elements.iter());
    let entry = shown.iter().find(|x| x.element.r == clicked)?;
    let name = entry.label.unwrap_or(&entry.element.name);
    let is_inside = letters(name) == letters(&s.window.title);
    (is_entry(&entry.element.role) && entry.element.states.selected && !is_inside).then(|| {
        format!(
            "{} is only selected, and this would go into {}, which is open. double_click {clicked} opens it",
            quote(name, 60),
            quote(&s.window.title, 60)
        )
    })
}

/// The key that adds an entry to the selection, if it stands right beside the one that was clicked last. Two clicks in a
/// row on the same list, with nothing in between, are meant to select both.
pub fn also_selects(last: Ref, r: Ref, s: &Snapshot) -> Option<&'static str> {
    let clicked = find(s, last).filter(|e| is_entry(&e.role) && e.states.selected)?;
    let wanted = find(s, r).filter(|e| is_entry(&e.role) && !e.states.selected)?;
    // A row that was clicked and opened leads somewhere, as in a sidebar. The next click there goes to the next place.
    let (name, title) = (normalise(&clicked.name), normalise(&s.window.title));
    let rest = title.strip_prefix(&name).filter(|_| !name.is_empty());
    let has_opened = rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
    if clicked.group != wanted.group || has_opened {
        return None;
    }
    let mut list = s.elements.iter();
    let list = list
        .by_ref()
        .filter(|e| e.role == clicked.role && e.group == clicked.group);
    let list: Vec<Ref> = list.map(|e| e.r).collect();
    let at = |r| list.iter().position(|x| *x == r);
    match (at(last)?, at(r)?) {
        (a, b) if b == a + 1 => Some("shift+down"),
        (a, b) if a == b + 1 => Some("shift+up"),
        _ => None,
    }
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
            "was selected already, and a click does no more than that. double_click {r} opens it, right_click {r} shows what can be done with it, and keys and menus act on it{}",
            in_reach(before, r)
        ),
    }
}

/// The field in which the text of this entry stands, as beside a list of notes. Both begin with the same words.
fn text_of(s: &Snapshot, entry: &str) -> Option<Ref> {
    const SHORTEST: usize = 3;
    let entry = letters(entry);
    let begins = |e: &&Element| {
        let first = e
            .value
            .as_deref()
            .and_then(|v| v.lines().next())
            .map(letters);
        let is_long = |t: &String| t.chars().count() >= SHORTEST;
        e.multiline
            && takes_text(e)
            && !e.secure
            && first.filter(is_long).is_some_and(|t| entry.starts_with(&t))
    };
    s.elements.iter().find(begins).map(|e| e.r)
}

/// A click on a list only shows it. Somebody who has picked something to be moved there hears that, unless they have gone
/// there to paste it.
pub fn only_shows(step: &Step, request: &str, before: &Snapshot) -> Option<String> {
    const FINDER: &str = "com.apple.finder";
    let Step::Click { r } = step else {
        return None;
    };
    let goal = find(before, *r).filter(|e| in_sidebar(e) && is_entry(&e.role))?;
    let asked = telling(request);
    let is_named = |e: &Element| telling(&e.name).iter().any(|w| asked.contains(w));
    let mut all = before.elements.iter();
    let picked =
        all.find(|e| e.states.selected && is_entry(&e.role) && !in_sidebar(e) && is_named(e))?;
    let is_move = asks_to_move(request) && is_named(goal) && before.app.bundle_id != FINDER;
    is_move.then(|| {
        format!(
            ". That only shows this list, and {} is still where it was. To move it, go back, open its details and choose the list there, or drag it onto {r}",
            quote(&picked.name, 60)
        )
    })
}

/// The controls that belong to an entry of a list, such as the box that ticks it off, or that stand right behind anything
/// else. Whoever presses the words mostly means one of them.
fn in_reach(s: &Snapshot, r: Ref) -> String {
    const MOST: usize = 3;
    const NEAR: usize = 4;
    let shown = prune(s.elements.iter());
    let Some(at) = shown.iter().position(|x| x.element.r == r) else {
        return String::new();
    };
    let own = shown[at].element;
    let is_list = is_entry(&own.role);
    if let Some(text) = text_of(s, shown[at].label.unwrap_or(&own.name)).filter(|_| is_list) {
        return format!(
            ". It is open already, and what it says is in {text}. To write into it, type there"
        );
    }
    let is_control = |e: &Element| {
        let role = e.role.as_str();
        matches!(role, "button" | "checkbox" | "switch" | "popup" | "link") && !e.states.disabled
    };
    if is_control(own) {
        return String::new();
    }
    let behind = shown[at + 1..]
        .iter()
        .take_while(|x| !is_entry(&x.element.role) && x.element.group == own.group);
    let near = if is_list { usize::MAX } else { NEAR };
    let found: Vec<String> = behind
        .take(near)
        .take_while(|x| !is_list || x.element.depth > own.depth)
        .filter(|x| is_control(x.element))
        .take(MOST)
        .map(|x| cut_words(&line(x.element, x.label), 70))
        .collect();
    match (found.is_empty(), is_list) {
        (true, _) => String::new(),
        (false, true) => format!(
            ". Part of it, to be clicked by themselves: {}",
            found.join(", ")
        ),
        (false, false) => format!(". Right beside it: {}", found.join(", ")),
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
        Step::Scroll { .. } => format!(
            ": there is nothing more in this direction{}",
            search_field(before)
        ),
        Step::Type { r, mode, .. } => {
            if let Some(why) = refused_moment(step, before).filter(|_| *mode == TypeMode::Replace) {
                return format!(". {why}");
            }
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
        Step::DoubleClick { r } => in_reach(before, *r),
        Step::Click { r } => {
            let is_item = find(before, *r).is_some_and(|e| is_entry(&e.role));
            let reach = in_reach(before, *r);
            match picked(before).filter(|p| p.r != *r) {
                _ if is_item => {
                    format!(
                        ". double_click {r} may open it, and right_click {r} shows what can be done with it{reach}"
                    )
                }
                _ if !reach.is_empty() => format!(". This does nothing when it is clicked{reach}"),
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
        Step::Drag { .. } => {
            ". It was not taken. cmd+c here and cmd+v there may do the same".into()
        }
        _ => String::new(),
    }
}

/// The search field of the window, for somebody who looks for a thing where it is not. Empty if there is none.
pub fn search_field(s: &Snapshot) -> String {
    let mut fields = s
        .elements
        .iter()
        .filter(|e| takes_text(e) && !e.states.disabled);
    let field = fields.find(|e| policy::searches(e));
    field.map_or(String::new(), |e| {
        format!(
            ". It may be in another part of this app. Type its name into {} {}, or open the row on the side that fits better",
            e.r,
            named(s, e)
        )
    })
}

/// What is selected in the window. The last one, because lists of places come before their contents.
pub fn picked(s: &Snapshot) -> Option<&Element> {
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

/// Whether a word only says what kind of control something is, as in "the Bluetooth toggle", and is no part of its name.
fn is_kind(word: &str) -> bool {
    const KINDS: &str = "toggle switch button field checkbox box icon row tab link popup dropdown menu slider option setting entry \
item schalter knopf taste feld kastchen boton interruptor campo casilla bouton champ interrupteur pulsante interruttore botao";
    KINDS.split_whitespace().any(|k| k == word)
}

/// Whether the words with which the model names a target fit the element behind its reference. A model that is unsure of
/// a number mostly still knows the name. Something without a name can be called anything.
pub fn is_meant(on: &str, s: &Snapshot, e: &Element) -> bool {
    let own = clean(&e.name);
    if e.role == "editor" {
        // There is one, and people call it the document, the page, the sheet, the body or the text.
        return true;
    }
    // "Move to" is no name for "Move to Bin".
    if policy::takes_away(&own) && !on.trim().is_empty() && !policy::takes_away(on) {
        return false;
    }
    let printed = letters(&named_in_full(s, e));
    let on_letters = letters(on);
    // What a field holds is not what it is called, unless it is the name of a file in its row.
    let has_value = e.value.as_deref().is_some_and(|v| !v.is_empty());
    let is_entry_name = || !e.states.focused && row_around(s, e.r).is_some();
    let has_name = !letters(&own).is_empty() || (has_value && (!takes_text(e) || is_entry_name()));
    // Whoever calls a button without a name by one has taken the wrong number.
    if !has_name && e.role == "button" {
        let there = telling(&printed_words(s, e));
        let place = policy::place_of(&s.elements, e.r).map(|p| telling(&p.words));
        let place = place.unwrap_or_default();
        let said = telling(on);
        return said.is_empty() || said.iter().any(|w| there.contains(w) || place.contains(w));
    }
    if on_letters.is_empty() || !has_name || printed.contains(&on_letters) {
        return true;
    }
    if !letters(&own).is_empty() && on_letters.contains(&letters(&own)) {
        // "18" is not meant for "8". "Renew for Emma" is meant for a button that says "Renew", unless it stands beside
        // other words that do not mention Emma.
        let place = policy::place_of(&s.elements, e.r).map(|p| telling(&p.words));
        let printed = telling(&printed_words(s, e));
        let mut more = telling(on);
        more.retain(|w| !printed.contains(w) && !is_kind(w));
        let is_there = |place: &HashSet<String>| more.iter().any(|w| place.contains(w));
        return telling(on).len() > 1 && (more.is_empty() || place.as_ref().is_none_or(is_there));
    }
    let (mut asked, there) = (telling(on), telling(&printed_words(s, e)));
    // Every switch is one, so that says nothing about which.
    if asked.iter().any(|w| !is_kind(w)) {
        asked.retain(|w| !is_kind(w));
    }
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
    let mut wanted: Vec<String> = Vec::new();
    // "Note" and "notes" are one hint and not two.
    let mut all: Vec<String> = telling(request).into_iter().collect();
    all.sort_unstable();
    for w in all {
        if !wanted.iter().any(|o| same(o, &w)) {
            wanted.push(w);
        }
    }
    // The name of the app or of the place is on many lines and says nothing about any.
    let here = telling(&format!("{} {}", s.app.name, s.window.title));
    wanted.retain(|w| !here.iter().any(|h| same(w, h)));
    let mut scores = vec![(0usize, 0f64); lines.len()];
    if let Some(code) = spoken_digits(request) {
        for (score, (_, words)) in scores.iter_mut().zip(&lines) {
            // Nothing else is likely to have the same digits in the same order.
            if words.iter().any(|w| w.contains(&code)) {
                *score = (2, 2.0);
            }
        }
    }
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

/// A button that leads to the page before this one.
pub fn goes_back(e: &Element) -> bool {
    const BACK: &[&str] = &[
        "back", "go back", "zuruck", "atras", "retour", "indietro", "voltar", "戻る", "返回",
        "חזרה",
    ];
    e.role == "button" && BACK.contains(&normalise(&e.name).as_str())
}

/// Where to go on from here to something that this window does not show: back, a search field, and what is at least
/// about the same thing.
pub fn ways_on(what: &str, s: &Snapshot) -> Vec<String> {
    const MOST: usize = 5;
    let wanted = telling(what);
    let shown = prune(s.elements.iter());
    let fits = |e: &Element| {
        let own = normalise(&e.name);
        let is_way = matches!(e.role.as_str(), "link" | "tab");
        let is_about = || {
            telling(&own)
                .iter()
                .any(|w| wanted.iter().any(|o| same(w, o)))
        };
        goes_back(e) || policy::finds(e) || (is_way && is_about())
    };
    let ways = shown
        .iter()
        .filter(|x| !x.element.states.disabled && fits(x.element));
    ways.take(MOST)
        .map(|x| cut_words(&line(x.element, x.label), 70))
        .collect()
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
    let shown: Vec<_> = shown
        .into_iter()
        .filter(|x| is_meant(on, s, x.element))
        .collect();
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

/// The one thing of this name that a step can be aimed at. `None` if there are several.
pub fn named_exactly(on: &str, takes_words: bool, s: &Snapshot) -> Option<Ref> {
    match all_named(on, takes_words, s).as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// "Start time field" is how a model calls the field "Start time".
fn without_kind(on: &str) -> &str {
    const KINDS: &[&str] = &[
        "field", "button", "slider", "checkbox", "switch", "popup", "menu", "link", "tab", "row",
        "icon", "option",
    ];
    let on = on.trim();
    match on.rsplit_once(' ') {
        Some((name, kind)) if KINDS.contains(&kind.to_lowercase().as_str()) => name,
        _ => on,
    }
}

/// Everything of this name that a step can be aimed at.
pub fn all_named(on: &str, takes_words: bool, s: &Snapshot) -> Vec<Ref> {
    let wanted = letters(on);
    let bare = letters(without_kind(on));
    if wanted.is_empty() {
        return Vec::new();
    }
    let shown = prune(s.elements.iter());
    let fits = shown.iter().filter(|x| {
        let e = x.element;
        let is_usable = !e.states.disabled && !e.secure && !is_static(e);
        // The name of a file stands beside its row.
        let names = [Some(e.name.as_str()), x.label];
        let mut names = names.into_iter().flatten().map(letters);
        let is_it = names.any(|own| own == wanted || own == bare);
        is_usable && is_it && (!takes_words || takes_text(e))
    });
    fits.map(|x| x.element.r).collect()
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
    if screen.is_some_and(is_unreadable) {
        return "RESULT note: what these steps did cannot be read here, so they may well have worked. Before you do any of them again, use look for the very thing that should be different now, and finish if it is\n".into();
    }
    let mut out = String::from("RESULT no progress. ");
    if !useless.is_empty() {
        let shown: Vec<String> = useless.iter().take(6).map(|a| quote(a, 60)).collect();
        out.push_str(&format!("These lead nowhere here: {}. ", shown.join(", ")));
    }
    if let Some(p) = screen.and_then(|s| picked(s).map(|p| (s, p))) {
        let (s, p) = p;
        out.push_str(&format!(
            "Selected now: {} {}. double_click, right_click, a key or a menu may act on it{}. ",
            p.r,
            named(s, p),
            in_reach(s, p.r)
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
            None,
        );
        assert!(
            t.ok && t.text.contains("Mode replace leaves only your text"),
            "{t:?}"
        );
        for (mode, old) in [(TypeMode::Insert, ""), (TypeMode::Replace, "12:00")] {
            let t = tell(&typing(mode), &done, None, &field(old), None, None);
            assert!(!t.text.contains("replace"), "{t:?}");
        }
        let mut note = field("Milk");
        note.elements[0].multiline = true;
        let t = tell(&typing(TypeMode::Insert), &done, None, &note, None, None);
        assert!(
            !t.text.contains("replace"),
            "adding to a longer text is normal"
        );
    }

    #[test]
    fn a_folder_that_a_click_has_opened_need_not_be_opened_again() {
        let s = snapshot(
            "App",
            "Taxes",
            vec![el(1, "row", "Taxes"), el(2, "row", "Old")],
        );
        let double = |r| {
            let step = Step::DoubleClick { r: Ref(r) };
            tell(&step, &Effect::NoVisibleChange, None, &s, None, None)
        };
        assert!(double(1).goes_on && double(1).text.contains("is open already"));
        assert!(!double(2).ok);
    }

    #[test]
    fn a_date_that_was_not_understood_is_not_taken_for_done() {
        let field = || {
            snapshot(
                "App",
                "Event",
                vec![valued(1, "field", "Day", "29/12/2026")],
            )
        };
        let mut now = field();
        now.focus = Some(Ref(1));
        let typed = Step::Type {
            r: Ref(1),
            text: "12/30/2026".into(),
            mode: TypeMode::Replace,
        };
        let t = tell(&typed, &Effect::Unknown, None, &field(), Some(&now), None);
        assert!(
            !t.ok && t.text.contains("still reads \"29/12/2026\""),
            "{t:?}"
        );
    }

    #[test]
    fn a_change_that_nobody_can_attribute_lets_the_batch_go_on_in_the_same_window() {
        let shows = |v: &str| snapshot("App", "Sum", vec![el(1, "button", "1"), el(2, "text", v)]);
        let click = Step::Click { r: Ref(1) };
        let after =
            |now: &Snapshot| tell(&click, &Effect::Unknown, None, &shows("0"), Some(now), None);
        assert!(after(&shows("1")).goes_on);
        let same = after(&shows("0"));
        assert!(!same.goes_on && same.text.contains("Check before repeating"));
        let mut asks = shows("1");
        asks.window.modal = true;
        assert!(!after(&asks).goes_on, "a dialog came up");
        let mut asked = shows("0");
        asked.window.modal = true;
        let escape = Step::Key {
            keys: "escape".into(),
        };
        let closed = tell(
            &escape,
            &Effect::Unknown,
            None,
            &asked,
            Some(&shows("0")),
            None,
        );
        assert!(closed.goes_on, "and then it was gone");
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
        let t = tell(&click, &opened, None, &closed, Some(&open), None);
        assert!(
            t.ok && !t.goes_on && t.text.contains("Choose from it"),
            "{t:?}"
        );
        assert!(tell(&click, &opened, None, &closed, Some(&closed), None).goes_on);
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
            None,
        );
        assert!(
            t.ok && !t.moved && t.text.contains("double_click r5"),
            "{t:?}"
        );
    }

    #[test]
    fn a_word_for_the_kind_of_control_is_no_part_of_its_name() {
        let all = vec![
            el(1, "row", "Bluetooth"),
            el(2, "switch", "Bluetooth"),
            el(3, "button", "Renew"),
        ];
        let s = snapshot("App", "Bluetooth", all);
        let meant = |on: &str, r: usize| is_meant(on, &s, &s.elements[r - 1]);
        assert!(meant("Bluetooth toggle", 2));
        assert!(meant("Bluetooth toggle switch", 2));
        assert!(meant("Renew button", 3));
        assert!(!meant("Bluetooth toggle", 3));
        assert!(!meant("Location switch", 2));
    }

    #[test]
    fn a_note_that_is_open_needs_no_opening() {
        let mut row = el(1, "row", "Dinner Yesterday fish 64");
        row.states.selected = true;
        let mut text = valued(2, "field", "", "Dinner\nfish 64\nwine 27");
        text.multiline = true;
        let s = snapshot("App", "Notes", vec![row, el(3, "row", "Packing"), text]);
        let open = |r| {
            let step = Step::DoubleClick { r: Ref(r) };
            tell(&step, &Effect::NoVisibleChange, None, &s, None, None).text
        };
        assert!(open(1).contains("is in r2"), "{}", open(1));
        assert!(!open(3).contains("r2"));
    }

    #[test]
    fn showing_a_list_moves_nothing_to_it() {
        let side = |r, name: &str| Element {
            group: Some("outline \"Sidebar\"".into()),
            ..el(r, "row", name)
        };
        let mut picked = el(3, "row", "Book the ferry");
        picked.states.selected = true;
        let s = snapshot(
            "App",
            "Errands",
            vec![side(1, "Errands 7"), side(2, "Holiday 3"), picked],
        );
        let click = |r| Step::Click { r: Ref(r) };
        let request = "move the ferry to my holiday list";
        assert!(only_shows(&click(2), request, &s).is_some());
        assert_eq!(only_shows(&click(1), request, &s), None);
        assert_eq!(only_shows(&click(2), "show me my holiday list", &s), None);
    }

    #[test]
    fn at_the_end_of_a_page_the_search_is_the_way_on() {
        let end = |all| {
            let s = snapshot("System Settings", "Sound", all);
            let step = Step::Scroll {
                r: Ref(1),
                dir: contract::Direction::Down,
            };
            tell(&step, &Effect::NoVisibleChange, None, &s, None, None).text
        };
        let heading = || el(1, "heading", "Sound");
        assert!(
            end(vec![heading(), el(2, "field", "Search")]).contains("into r2 field \"Search\"")
        );
        assert!(!end(vec![heading(), el(2, "field", "Name")]).contains("r2"));
    }

    #[test]
    fn whoever_clicks_the_words_hears_of_the_box_beside_them() {
        let inside = |r, role: &str, name: &str| Element {
            depth: 2,
            ..el(r, role, name)
        };
        let mut row = el(1, "row", "Water the plants");
        row.states.selected = true;
        let all = vec![
            row,
            inside(2, "checkbox", "Completed"),
            el(3, "row", "Sweep"),
            inside(4, "checkbox", "Completed"),
            el(5, "text", "Bill.pdf"),
            el(6, "button", "Save"),
        ];
        let s = snapshot("App", "List", all);
        let click = |r, silence| {
            let step = Step::Click { r: Ref(r) };
            tell(&step, &Effect::NoVisibleChange, silence, &s, None, None).text
        };
        let already = Some(Silence::Already(Already::Selected));
        for text in [click(1, already), click(1, None), way_out(&[], Some(&s))] {
            assert!(text.contains("r2 checkbox"), "{text}");
            assert!(!text.contains("r4"), "that belongs to another one: {text}");
        }
        let text = click(5, None);
        assert!(text.contains("Right beside it: r6 button"), "{text}");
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
            None,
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
            None,
        );
        assert!(!t.moved, "{t:?}");
    }

    #[test]
    fn a_page_that_was_drawn_again_is_not_the_same_page() {
        let page = |r| snapshot("App", "", vec![el(r, "button", "Add")]);
        let click = Step::Click { r: Ref(1) };
        let t = tell(
            &click,
            &Effect::Unknown,
            None,
            &page(1),
            Some(&page(7)),
            None,
        );
        assert!(
            t.moved && t.goes_on && t.text.contains("drawn again"),
            "{t:?}"
        );
    }

    #[test]
    fn a_control_is_found_again_only_if_there_is_no_doubt() {
        let shop = |first: u32, names: &[&str]| {
            let line = |r: u32, role: &str, name: &str, line: usize| Element {
                frame: Some(contract::Rect {
                    x: f64::from(r % 2) * 100.0,
                    y: line as f64 * 30.0,
                    w: 90.0,
                    h: 20.0,
                }),
                ..el(r, role, name)
            };
            let mut all = vec![el(first, "field", "Search")];
            for (i, name) in names.iter().enumerate() {
                let r = first + 1 + 2 * i as u32;
                all.push(line(r, "link", name, i));
                all.push(line(r + 1, "button", "Add", i));
            }
            snapshot("App", "Shop", all)
        };
        let old = shop(1, &["Candle", "Oak board"]);
        let again = |r: u32, names: &[&str]| drawn_again(Ref(r), &old, &shop(50, names));
        assert_eq!(
            again(1, &["Candle"]),
            Some(Ref(50)),
            "the only one of its name"
        );
        assert_eq!(again(5, &["Candle", "Oak board"]), Some(Ref(54)));
        assert_eq!(
            again(5, &["Oak board", "Candle"]),
            Some(Ref(52)),
            "it moved up"
        );
        assert_eq!(again(5, &["Candle"]), None, "another button of that name");
        assert_eq!(again(5, &["Oak board", "Oak board"]), None);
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
        let after = |was, own| tell(&click, &selected, None, &list(was), Some(&list(2)), own);
        assert!(after(1, None).goes_on, "it was selected before the task");
        let t = after(1, Some(Ref(1)));
        assert!(
            !t.goes_on && t.text.contains("r1 is not selected any more"),
            "{t:?}"
        );
        let t = after(0, Some(Ref(1)));
        assert!(t.goes_on && !t.text.contains("any more"), "the first one");
    }

    #[test]
    fn a_folder_has_to_be_open_before_something_goes_into_it() {
        let mut taxes = el(1, "row", "Taxes");
        taxes.states.selected = true;
        let mut s = snapshot("Finder", "Papers", vec![taxes]);
        s.app.bundle_id = "com.apple.finder".into();
        let key = |k: &str| Step::Key { keys: k.into() };
        let why = is_only_selected(Ref(1), &key("cmd+shift+n"), &s).unwrap();
        assert!(
            why.contains("go into \"Papers\"") && why.contains("double_click r1"),
            "{why}"
        );
        assert_eq!(is_only_selected(Ref(1), &key("cmd+c"), &s), None);
        s.window.title = "Taxes".into();
        assert_eq!(
            is_only_selected(Ref(1), &key("cmd+v"), &s),
            None,
            "a click in the sidebar opens"
        );
    }

    #[test]
    fn two_clicks_in_a_row_on_neighbours_select_both() {
        let mut rows: Vec<Element> = (1..=4).map(|r| el(r, "row", "File")).collect();
        rows[1].states.selected = true;
        rows[3].group = Some("sidebar".into());
        let s = snapshot("App", "Files", rows);
        let key = |last, r| also_selects(Ref(last), Ref(r), &s);
        assert_eq!(
            (key(2, 3), key(2, 1)),
            (Some("shift+down"), Some("shift+up"))
        );
        assert_eq!(key(2, 4), None, "another list");
        assert_eq!(key(1, 2), None, "the first one is not selected");
        let mut places = s.clone();
        places.elements[1].name = "Desktop".into();
        for title in ["Desktop", "Desktop, 4 items"] {
            places.window.title = title.into();
            assert_eq!(
                also_selects(Ref(2), Ref(3), &places),
                None,
                "that opened it"
            );
        }
    }

    #[test]
    fn a_key_that_selects_more_says_what_is_selected() {
        let list = |picked: &[u32]| {
            let rows = (1..=4).map(|r| {
                let mut e = el(r, "row", &format!("File {r}"));
                e.states.selected = picked.contains(&r);
                e
            });
            snapshot("App", "Files", rows.collect())
        };
        let down = Step::Key {
            keys: "shift+down".into(),
        };
        let told = |a: &[u32], b: &[u32]| {
            tell(
                &down,
                &Effect::Unknown,
                None,
                &list(a),
                Some(&list(b)),
                None,
            )
            .text
        };
        assert_eq!(
            told(&[2], &[2, 3]),
            "done. Selected now: \"File 2\", \"File 3\". A key or menu acts on all of them"
        );
        assert_eq!(told(&[2], &[]), "done, nothing is selected now");
    }

    #[test]
    fn a_list_says_where_something_came_in() {
        let folder = |names: &[&str]| {
            let rows = names.iter().enumerate();
            let rows = rows.map(|(i, n)| el(i as u32 + 1, "row", n)).collect();
            snapshot("App", "Invoices", rows)
        };
        let paste = Step::Key {
            keys: "cmd+v".into(),
        };
        let (was, is) = (
            folder(&["May", "Plans"]),
            folder(&["May", "Plans", "a.pdf"]),
        );
        let told = |a, b| tell(&paste, &Effect::Unknown, None, a, Some(b), None).text;
        assert_eq!(told(&was, &is), "done. In \"Invoices\" new: \"a.pdf\"");
        assert_eq!(told(&is, &was), "done. In \"Invoices\" gone: \"a.pdf\"");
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
        let t = tell(&copy, &Effect::NoVisibleChange, quiet, &s, None, None);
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
        rows[30].name = "scan0042.pdf".into();
        let s = snapshot("Mail", "Inbox", rows.clone());
        let spelled = "open the scan, zero zero four two";
        assert_eq!(likely(spelled, &s), ["r31 row \"scan0042.pdf\""]);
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
            el(8, "menuitem", "Move to Bin"),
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
            (5, "(no label)"),
            (5, "button"),
            (6, "Country"),
            (6, "Choose"),
            (7, "the text of the note"),
            (1, ""),
            (8, "Move to Bin"),
            (8, "bin it, Move to Bin"),
        ] {
            assert!(fits(r, on), "{r} {on}");
        }
        for (r, on) in [
            (1, "8"),
            (2, "128"),
            (3, "Return"),
            (5, "the heart"),
            (4, "Q3 numbers"),
            (6, "City"),
            (8, "Move to"),
        ] {
            assert!(!fits(r, on), "{r} {on}");
        }
        assert_eq!(called("8", &s), [Ref(2)]);
        assert_eq!(called("lunch on thursday", &s), [Ref(4)]);
        assert!(called("Send", &s).is_empty() && called("Move to", &s).is_empty());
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
        // Whoever means another file has taken the wrong number.
        let mut files = s;
        files.elements[1].value = Some("boat.jpg".into());
        assert!(is_meant("boat.jpg", &files, &files.elements[1]));
        assert!(!is_meant("letter.pdf", &files, &files.elements[1]));
        files.elements[1].states.focused = true;
        assert!(is_meant("the new name", &files, &files.elements[1]));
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
