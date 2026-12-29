//! Pointing at something and staying there, for what only comes up under the pointer.

use super::{Aim, Seen, aim, explain_change, is_uncovered, look_up, spot, unexplained};
use crate::{ax::session::Session, control::Control, hand::Hand, text, windows};
use contract::{ControlError, Effect, Ref, Target};
use std::time::Duration;

/// Help tags take their time.
const LOOKS: u32 = 16;
const EVERY: Duration = Duration::from_millis(100);

pub(crate) fn hover(control: &Control, hand: Hand, target: Target) -> Result<Effect, ControlError> {
    control.act_on(
        target,
        hand,
        |s, hand, _, target| {
            // Something greyed out may be exactly what they ask about.
            let live = look_up(s, target, hand.deadline())?;
            let Aim { at, route } = aim(s, hand, &live, target.point)?;
            let before = (Seen::now(s, Some(target.r), hand.deadline()), windows_of(s));
            hand.hover(at, route, &|| is_uncovered(s, &live, at))?;
            let help = live.element.text("AXHelp").unwrap_or_default();
            let help = text::line(&help, text::MAX_NAME);
            if !help.is_empty() {
                return Ok(Effect::Confirmed {
                    detail: format!("its help tag says \"{help}\""),
                });
            }
            wait(s, hand, &before, Some(target.r))
        },
        |s, hand, _, place| {
            let route = spot::route(s, place)?;
            let before = (Seen::now(s, None, hand.deadline()), windows_of(s));
            hand.hover(place.at, route, &|| spot::is_still_there(s, place))?;
            wait(s, hand, &before, None)
        },
    )
}

fn windows_of(s: &Session) -> Vec<u32> {
    let windows = windows::on_screen().into_iter();
    windows
        .filter(|w| w.pid == s.app.pid)
        .map(|w| w.id)
        .collect()
}

fn wait(
    s: &mut Session,
    hand: &Hand,
    (seen, windows): &(Seen, Vec<u32>),
    target: Option<Ref>,
) -> Result<Effect, ControlError> {
    for _ in 0..LOOKS {
        hand.rest(EVERY)?;
        let detail = if windows_of(s).iter().any(|w| !windows.contains(w)) {
            Some("something came up beside it".into())
        } else {
            explain_change(seen, &Seen::now(s, target, hand.deadline()))
        };
        if let Some(detail) = detail {
            return Ok(Effect::Confirmed { detail });
        }
    }
    Ok(unexplained(s))
}
