//! Acting on a page that draws itself. It has no element for its text, so a click goes to the middle of the free part of
//! the page, and typing goes to wherever its caret is.

use super::{
    Env, Seen, app_route, click_with_events, failed, observe, place, refuse_prompts_at,
    refuse_secret_focus,
};
use crate::{
    ax::{
        element::Element,
        session::{Resolved, Session},
    },
    coords,
    hand::{Chord, Hand, LineBreak, Route},
    text,
};
use contract::{Button, ControlError, Direction, Effect, Rect, TypeMode};
use std::time::Duration;

const NO_CARET: &str = "the page did not take the caret, so nothing was typed. Look where its text is, click there, and type then";

fn area_of(live: &Resolved) -> Result<Rect, ControlError> {
    live.item.frame.ok_or(ControlError::WindowChanged)
}

/// Give the page the keyboard, and return what takes the keys.
fn enter(s: &Session, hand: &Hand, live: &Resolved) -> Result<Element, ControlError> {
    let area = area_of(live)?;
    // Before the click as well, because a password may be what has the keyboard.
    refuse_secret_focus(s.focused().as_ref())?;
    if let Some(caret) = s.caret_in(area) {
        return Ok(caret);
    }
    click_with_events(s, hand, live, None, Button::Left, 1)?;
    wait_for_caret(s, area).ok_or_else(|| failed(NO_CARET))
}

fn mark_all(hand: &Hand, env: &Env, route: Route) -> Result<(), ControlError> {
    let (code, mods) = Chord::parse("cmd+a")?.resolve(&env.keys)?;
    hand.key(code, mods, route)
}

/// Select everything in the page. It draws the marks itself, so nothing is claimed.
pub(super) fn select_all(
    s: &Session,
    hand: &Hand,
    env: &Env,
    live: &Resolved,
) -> Result<Effect, ControlError> {
    let caret = enter(s, hand, live)?;
    if s.focused().as_ref() != Some(&caret) {
        return Err(failed("the keyboard focus moved to something else"));
    }
    mark_all(hand, env, app_route(s, None))?;
    Ok(Effect::Unknown)
}

fn wait_for_caret(s: &Session, area: Rect) -> Option<Element> {
    (0..12).find_map(|_| {
        std::thread::sleep(Duration::from_millis(30));
        s.caret_in(area)
    })
}

pub(crate) fn click(
    s: &mut Session,
    hand: &Hand,
    live: &Resolved,
    button: Button,
    count: u8,
) -> Result<Effect, ControlError> {
    let before = Seen::now(s, None, hand.deadline());
    click_with_events(s, hand, live, None, button, count)?;
    if button == Button::Left && wait_for_caret(s, area_of(live)?).is_some() {
        return Ok(Effect::Confirmed {
            detail: format!("the caret is in {}", live.item.name),
        });
    }
    Ok(observe(s, hand, &before, None))
}

/// Type where the caret is. If the page has none, click into it first. What it shows afterwards can mostly not be read,
/// and then nothing is claimed.
pub(crate) fn type_text(
    s: &mut Session,
    hand: &Hand,
    env: &Env,
    live: &Resolved,
    text: &str,
    mode: TypeMode,
) -> Result<Effect, ControlError> {
    let caret = enter(s, hand, live)?;
    let still_there = || {
        refuse_secret_focus(None)?;
        if s.focused().as_ref() == Some(&caret) {
            Ok(())
        } else {
            Err(failed(
                "the caret left the page while typing, so the end of the text is missing",
            ))
        }
    };
    let route = app_route(s, None);
    if mode == TypeMode::Replace {
        still_there()?;
        mark_all(hand, env, route)?;
        std::thread::sleep(Duration::from_millis(60));
        if text.is_empty() {
            still_there()?;
            let (code, mods) = Chord::parse("delete")?.resolve(&env.keys)?;
            hand.key(code, mods, route)?;
            return Ok(Effect::Unknown);
        }
    }
    let before = caret.text("AXValue").unwrap_or_default();
    hand.type_text(text, route, LineBreak::Return, &still_there)?;
    std::thread::sleep(Duration::from_millis(60));
    let after = caret.text("AXValue").unwrap_or_default();
    Ok(if shows_the_end(&before, &after, text) {
        Effect::Confirmed {
            detail: format!(
                "the caret stands behind \"{}\"",
                text::line(last_line(text), 80)
            ),
        }
    } else {
        Effect::Unknown
    })
}

fn last_line(text: &str) -> &str {
    let mut lines = text.lines().rev();
    lines.find(|l| !l.trim().is_empty()).unwrap_or_default()
}

/// With their support for screen readers switched on, such pages keep the paragraph around the caret in the element
/// that takes the keys. Only then can be read what has arrived.
fn shows_the_end(before: &str, after: &str, typed: &str) -> bool {
    /// A few letters may be there by chance.
    const SHORTEST: usize = 3;
    const ENOUGH: usize = 40;
    let plain = |s: &str| s.replace('\u{A0}', " ").trim().to_owned();
    let line = plain(last_line(typed));
    let length = line.chars().count();
    let end: String = line.chars().skip(length.saturating_sub(ENOUGH)).collect();
    length >= SHORTEST && before != after && plain(after).ends_with(&end)
}

pub(crate) fn scroll(
    s: &mut Session,
    hand: &Hand,
    live: &Resolved,
    dir: Direction,
) -> Result<Effect, ControlError> {
    let area = area_of(live)?;
    let there = place(s, live.window)?;
    let (_, frame) = there.window.ok_or(ControlError::WindowChanged)?;
    let at =
        coords::click_point(area, frame, &coords::displays()).ok_or(ControlError::WindowChanged)?;
    refuse_prompts_at(&there.windows, at)?;
    let (dx, dy) = super::scroll::wheel(dir);
    let route = app_route(s, there.window);
    hand.scroll(at, dx, dy, super::scroll::TICKS, route)?;
    std::thread::sleep(Duration::from_millis(200));
    // The page is a picture, so its text cannot tell that it moved.
    Ok(match super::unexplained(s) {
        Effect::NoVisibleChange => Effect::Unknown,
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_text_that_can_be_read_again_is_confirmed() {
        let story = "The keeper counted ships.\n\nOne night, a ship counted him back.\n";
        assert!(shows_the_end(
            "",
            "One night, a ship counted\u{A0}him back.",
            story
        ));
        assert!(!shows_the_end("", "", story), "nothing can be read");
        assert!(
            !shows_the_end("", "One night, a ship", story),
            "the end is missing"
        );
        let same = "One night, a ship counted him back.";
        assert!(!shows_the_end(same, same, story), "it was there before");
        assert!(!shows_the_end("", "a", "a"), "too little to tell");
    }
}
