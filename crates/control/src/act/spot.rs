//! Acting on something that was found by sight and that Accessibility does not describe.

use super::{
    Env, Seen, app_route, failed, observe, place, refuse_prompts_at, refuse_secret_focus, route_to,
};
use crate::{
    ax::session::Session,
    coords,
    hand::{Chord, Hand, LineBreak, Route},
    refs::Spot,
};
use contract::{Button, ControlError, Direction, Effect, TypeMode};
use std::time::Duration;

pub(super) fn route(s: &Session, spot: &Spot) -> Result<Route, ControlError> {
    let place = place(s, spot.window)?;
    refuse_prompts_at(&place.windows, spot.at)?;
    is_still_there(s, spot)?;
    Ok(route_to(s, &place, spot.at))
}

/// Its window has not moved. What it shows was compared before.
pub(super) fn is_still_there(s: &Session, spot: &Spot) -> Result<(), ControlError> {
    match place(s, spot.window)?.window {
        Some((_, frame)) if coords::same_place(frame, spot.window_frame) => Ok(()),
        _ => Err(ControlError::WindowChanged),
    }
}

pub(super) fn press(
    s: &Session,
    hand: &Hand,
    spot: &Spot,
    button: Button,
    count: u8,
) -> Result<(), ControlError> {
    let route = route(s, spot)?;
    hand.click(spot.at, button, count, route, &|| is_still_there(s, spot))
}

pub(crate) fn click(
    s: &mut Session,
    hand: &Hand,
    spot: &Spot,
    button: Button,
    count: u8,
) -> Result<Effect, ControlError> {
    let before = Seen::now(s, None, hand.deadline());
    press(s, hand, spot, button, count)?;
    Ok(observe(s, hand, &before, None))
}

/// Click, then type into whatever took the focus. The result cannot be read back.
pub(crate) fn type_text(
    s: &mut Session,
    hand: &Hand,
    env: &Env,
    spot: &Spot,
    text: &str,
    mode: TypeMode,
) -> Result<Effect, ControlError> {
    if text.contains('\t') {
        return Err(failed("tabs are not safe in a field that cannot be read"));
    }
    press(s, hand, spot, Button::Left, 1)?;
    std::thread::sleep(Duration::from_millis(120));
    let focused = s.focused();
    refuse_secret_focus(focused.as_ref())?;
    let still_focused = || {
        refuse_secret_focus(None)?;
        if s.focused() == focused {
            Ok(())
        } else {
            Err(failed("the keyboard focus moved to something else"))
        }
    };
    let route = app_route(s, None);
    if mode == TypeMode::Replace {
        still_focused()?;
        let (code, mods) = Chord::parse("cmd+a")?.resolve(&env.keys)?;
        hand.key(code, mods, route)?;
        std::thread::sleep(Duration::from_millis(40));
    }
    // In whatever this is, the plain key might send the first line alone.
    hand.type_text(text, route, LineBreak::ShiftReturn, &still_focused)?;
    Ok(Effect::Unknown)
}

pub(crate) fn scroll(
    s: &mut Session,
    hand: &Hand,
    spot: &Spot,
    dir: Direction,
) -> Result<Effect, ControlError> {
    let place = place(s, spot.window)?;
    refuse_prompts_at(&place.windows, spot.at)?;
    let (dx, dy) = super::scroll::wheel(dir);
    hand.scroll(
        spot.at,
        dx,
        dy,
        super::scroll::TICKS,
        app_route(s, place.window),
    )?;
    std::thread::sleep(Duration::from_millis(200));
    Ok(super::unexplained(s))
}
