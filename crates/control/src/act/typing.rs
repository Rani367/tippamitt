use super::{Env, app_route, click_with_events, failed, prepare, refuse_secret_focus};
use crate::{
    ax::{
        Fault,
        element::Element,
        moment::{Moment, Shows},
        session::{Resolved, Session},
    },
    hand::{Chord, Hand, LineBreak},
    text,
};
use contract::{Button, ControlError, Effect, Target, TypeMode};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    /// Set the text through accessibility.
    Write,
    /// Same, but the page may never notice, so reading it back proves nothing.
    WriteUnproven,
    Keys,
}

/// Longer text takes too long as single key presses. This much takes about four seconds, and arrives in editors that
/// overlook text set through accessibility.
const MAX_KEYS: usize = 1_200;

/// Web pages react to key presses. Text set through accessibility can show up in the field while
/// the page's own state stays empty.
fn method(web: bool, text: &str) -> Method {
    match web {
        false => Method::Write,
        // A tab would move to the next field and type the rest there.
        true if text.contains('\t') || text.chars().count() > MAX_KEYS => Method::WriteUnproven,
        true => Method::Keys,
    }
}

pub(crate) fn type_text(
    s: &mut Session,
    hand: &Hand,
    env: &Env,
    target: &Target,
    text: &str,
    mode: TypeMode,
) -> Result<Effect, ControlError> {
    if target.secure {
        return Err(ControlError::SecureInput);
    }
    let live = prepare(s, hand, target)?;
    if live.item.secure {
        return Err(ControlError::SecureInput);
    }
    if live.drawn_in.is_some() {
        return super::editor::type_text(s, hand, env, &live, text, mode);
    }
    if !matches!(live.item.role, "field" | "combobox") {
        return Err(failed(format!(
            "\"{}\" is not a text field",
            live.item.name
        )));
    }
    let field = live.element.clone();
    if text.contains('\n') && field.text("AXRole").as_deref() != Some("AXTextArea") {
        return Err(failed(
            "this field holds one line, and a line break would submit it",
        ));
    }
    let was_there = s.focused().as_ref() == Some(&field);
    if let Some(held) = field.moment("AXValue") {
        return type_moment(s, hand, env, &live, held, text);
    }
    enter(s, hand, &live)?;

    let before = field.whole_text("AXValue").unwrap_or_default();
    if let Some(end) = end_of(&before, was_there, mode) {
        // Whoever does not know this stays where it was, which is mostly the end as well.
        let _ = hand.set_range(&field, "AXSelectedTextRange", end, 0)?;
    }
    let method = method(is_web(s, &field), text);
    if method != Method::Keys {
        match write(hand, &field, text, mode)? {
            // Some apps report an error and write anyway, so the field decides and not the answer.
            Ok(()) | Err(Fault::Other(_)) => match read_back(&field, &before, text, mode) {
                Reading::AsWanted if method == Method::Write => return Ok(confirmed(&field)),
                Reading::AsWanted | Reading::Different => return Ok(Effect::Unknown),
                // The value proves that nothing happened, so keys are safe.
                Reading::Unchanged => {}
            },
            Err(Fault::Unsupported) => {}
            Err(Fault::NoAnswer) => return Ok(Effect::Unknown),
            Err(fault) => return Err(fault.into_error(&s.app)),
        }
        if text.contains('\t') {
            return Err(failed("this field does not accept text with tabs"));
        }
    }
    type_with_keys(s, hand, env, &field, &before, text, mode)?;
    Ok(match read_back(&field, &before, text, mode) {
        Reading::AsWanted => confirmed(&field),
        Reading::Unchanged => Effect::NoVisibleChange,
        Reading::Different => Effect::Unknown,
    })
}

/// Into a field that holds a moment and not a text. Such a field takes no text at once: it is given the moment itself, or
/// each of its parts, or the keys that a person would press, with the tab key at the end, which makes it count.
fn type_moment(
    s: &Session,
    hand: &Hand,
    env: &Env,
    live: &Resolved,
    held: Moment,
    text: &str,
) -> Result<Effect, ControlError> {
    let field = &live.element;
    let role = field.text("AXRole").unwrap_or_default();
    let shows = Shows::of(&role).unwrap_or(Shows::Both);
    let Some(wanted) = held.with(text) else {
        return Err(failed(format!(
            "this field takes a day or a time in this form: {}",
            held.shown(shows)
        )));
    };
    let shown = wanted.shown(shows);
    let has_it = || {
        wait_until(|| {
            field
                .moment("AXValue")
                .is_some_and(|m| m.shown(shows) == shown)
        })
    };
    let done = || Effect::Confirmed {
        detail: format!("the field now reads \"{shown}\""),
    };
    enter(s, hand, live)?;
    if field.is_settable("AXValue") {
        // Some apps report an error and write anyway, so the field decides and not the answer.
        if let Err(Fault::NoAnswer) = hand.set_moment(field, "AXValue", wanted)? {
            return Ok(Effect::Unknown);
        }
        if has_it() {
            return Ok(done());
        }
    }
    let has_halves = field.element("AXAMPMField").is_ok();
    let parts: Option<Vec<(Element, String)>> = wanted
        .segments(shows, has_halves)
        .into_iter()
        .map(|(name, value)| Some((field.element(name).ok()?, value)))
        .collect();
    if let Some(parts) = parts {
        for (part, value) in &parts {
            let _ = hand.set_text(part, "AXValue", value)?;
        }
        if has_it() {
            return Ok(done());
        }
    }
    type_with_keys(s, hand, env, field, "", text, TypeMode::Insert)?;
    let (code, mods) = Chord::parse("tab")?.resolve(&env.keys)?;
    hand.key(code, mods, app_route(s, None))?;
    Ok(if has_it() {
        done()
    } else if field.moment("AXValue") == Some(held) {
        Effect::NoVisibleChange
    } else {
        Effect::Unknown
    })
}

fn wait_until(is_so: impl Fn() -> bool) -> bool {
    (0..8).any(|_| {
        std::thread::sleep(Duration::from_millis(30));
        is_so()
    })
}

/// Where text goes that is added. A caret that the person has put into the field is where they want it. If Tip had to go
/// there first, it stands at the beginning in many apps, in front of everything that was written before.
fn end_of(before: &str, was_there: bool, mode: TypeMode) -> Option<usize> {
    let adds = mode == TypeMode::Insert && !was_there && !before.is_empty();
    adds.then(|| before.encode_utf16().count())
}

fn confirmed(field: &Element) -> Effect {
    let shown = field.text("AXValue").unwrap_or_default();
    Effect::Confirmed {
        detail: format!("the field now reads \"{}\"", text::line(&shown, 80)),
    }
}

/// Give a field the keyboard.
pub(super) fn enter(s: &Session, hand: &Hand, live: &Resolved) -> Result<(), ControlError> {
    let field = &live.element;
    if !focus(s, hand, field)? {
        click_with_events(s, hand, live, None, Button::Left, 1)?;
        if !wait_for_focus(s, field) {
            return Err(failed(format!(
                "\"{}\" did not accept the keyboard focus",
                live.item.name
            )));
        }
    }
    refuse_secret_focus(Some(field))
}

fn focus(s: &Session, hand: &Hand, field: &Element) -> Result<bool, ControlError> {
    if s.focused().as_ref() == Some(field) {
        return Ok(true);
    }
    Ok(hand.set_flag(field, "AXFocused", true)?.is_ok() && wait_for_focus(s, field))
}

fn wait_for_focus(s: &Session, field: &Element) -> bool {
    (0..8).any(|_| {
        std::thread::sleep(Duration::from_millis(25));
        s.focused().as_ref() == Some(field)
    })
}

/// WebKit draws pages in another process. Chromium uses its own, so look for the page as well.
fn is_web(s: &Session, field: &Element) -> bool {
    const MAX_PARENTS: usize = 60;
    if field.pid().is_some_and(|pid| pid != s.app.pid) {
        return true;
    }
    let parents = std::iter::successors(field.element("AXParent").ok(), |e| {
        e.element("AXParent").ok()
    });
    parents
        .take(MAX_PARENTS)
        .any(|e| e.text("AXRole").as_deref() == Some("AXWebArea"))
}

fn write(
    hand: &Hand,
    field: &Element,
    text: &str,
    mode: TypeMode,
) -> Result<Result<(), Fault>, ControlError> {
    let attribute = match mode {
        TypeMode::Insert => "AXSelectedText",
        TypeMode::Replace => "AXValue",
    };
    if !field.is_settable(attribute) {
        return Ok(Err(Fault::Unsupported));
    }
    hand.set_text(field, attribute, text)
}

fn type_with_keys(
    s: &Session,
    hand: &Hand,
    env: &Env,
    field: &Element,
    before: &str,
    text: &str,
    mode: TypeMode,
) -> Result<(), ControlError> {
    let route = app_route(s, None);
    let still_focused = || {
        refuse_secret_focus(None)?;
        if s.focused().as_ref() == Some(field) {
            Ok(())
        } else {
            Err(failed("the keyboard focus moved to something else"))
        }
    };
    if mode == TypeMode::Replace && !before.is_empty() {
        let length = before.encode_utf16().count();
        // Trust only a selection that reads back, or the old text would stay in front of the new.
        let selected = hand
            .set_range(field, "AXSelectedTextRange", 0, length)?
            .is_ok()
            && field.range("AXSelectedTextRange") == Some((0, length));
        if !selected {
            still_focused()?;
            let (code, mods) = Chord::parse("cmd+a")?.resolve(&env.keys)?;
            hand.key(code, mods, route)?;
            std::thread::sleep(Duration::from_millis(40));
        }
        if text.is_empty() {
            still_focused()?;
            let (code, mods) = Chord::parse("delete")?.resolve(&env.keys)?;
            return hand.key(code, mods, route);
        }
    }
    hand.type_text(text, route, LineBreak::ShiftReturn, &still_focused)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    AsWanted,
    Unchanged,
    /// Changed into something else, for example by autocorrect or a length limit.
    Different,
}

fn read_back(field: &Element, before: &str, text: &str, mode: TypeMode) -> Reading {
    let mut last = Reading::Unchanged;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(30));
        last = compare(
            before,
            &field.whole_text("AXValue").unwrap_or_default(),
            text,
            mode,
        );
        if last == Reading::AsWanted {
            break;
        }
    }
    last
}

fn compare(before: &str, after: &str, text: &str, mode: TypeMode) -> Reading {
    let plain = |s: &str| {
        s.replace("\r\n", "\n")
            .replace(['\r', '\u{2028}', '\u{2029}'], "\n")
            .replace('\u{A0}', " ")
    };
    let (before, after, text) = (plain(before), plain(after), plain(text));
    let as_wanted = match mode {
        TypeMode::Replace => after == text,
        TypeMode::Insert => {
            text.is_empty()
                || after.matches(&text).count() > before.matches(&text).count()
                    && after.len() >= text.len()
        }
    };
    if as_wanted {
        Reading::AsWanted
    } else if after == before {
        Reading::Unchanged
    } else {
        Reading::Different
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TypeMode::{Insert, Replace};

    #[test]
    fn text_is_added_at_the_end_unless_the_person_was_there() {
        assert_eq!(end_of("milk 🥛", false, Insert), Some(7), "UTF-16");
        assert_eq!(end_of("milk", true, Insert), None);
        assert_eq!(end_of("milk", false, Replace), None);
        assert_eq!(end_of("", false, Insert), None);
    }

    #[test]
    fn a_text_that_is_added_to_a_long_document_is_seen_there() {
        let before = "word ".repeat(6_000);
        assert_eq!(end_of(&before, false, Insert), Some(30_000));
        let after = format!("{before}The end.");
        assert_eq!(
            compare(&before, &after, "The end.", Insert),
            Reading::AsWanted
        );
    }

    #[test]
    fn web_fields_get_keys_and_native_fields_a_write() {
        assert_eq!(method(false, "a\tb"), Method::Write);
        assert_eq!(method(true, "hello"), Method::Keys);
        assert_eq!(method(true, "a\tb"), Method::WriteUnproven);
        assert_eq!(method(true, &"é".repeat(MAX_KEYS)), Method::Keys);
        assert_eq!(
            method(true, &"é".repeat(MAX_KEYS + 1)),
            Method::WriteUnproven
        );
    }

    #[test]
    fn reading_back_tells_wanted_unchanged_and_altered_apart() {
        assert_eq!(compare("old", "new", "new", Replace), Reading::AsWanted);
        assert_eq!(compare("old", "old", "new", Replace), Reading::Unchanged);
        assert_eq!(compare("old", "oldnew", "new", Replace), Reading::Different);
        assert_eq!(
            compare("", "New", "new", Replace),
            Reading::Different,
            "autocorrect"
        );
        assert_eq!(compare("ab", "aXb", "X", Insert), Reading::AsWanted);
        // The word was there before, so finding it proves nothing.
        assert_eq!(
            compare("hi there", "hi there!", "hi", Insert),
            Reading::Different
        );
        assert_eq!(compare("hi", "hi", "hi", Insert), Reading::Unchanged);
        assert_eq!(
            compare("", "a\u{2028}b\u{A0}c", "a\nb c", Insert),
            Reading::AsWanted
        );
    }
}
