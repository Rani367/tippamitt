use super::{app_route, failed, place, refuse_prompts_at};
use crate::{
    ax::{element::Element, session::Session},
    coords,
    hand::Hand,
};
use contract::{ControlError, Direction, Effect, Target};
use std::time::Duration;

/// Wheel steps for about most of a page, and lines per step.
pub(super) const TICKS: u32 = 6;
const LINES: i32 = 4;

/// Scroll the area that contains the target by about a page.
pub(crate) fn scroll(
    s: &mut Session,
    hand: &Hand,
    target: &Target,
    dir: Direction,
) -> Result<Effect, ControlError> {
    let live = s.resolve(target.r, hand.deadline())?;
    if !super::same_target(target, &live.target(target.r)) {
        return Err(ControlError::StaleRef { r: target.r });
    }
    if live.drawn_in.is_some() {
        return super::editor::scroll(s, hand, &live, dir);
    }
    let area = scroll_area(&live.element);
    let bar = area.as_ref().and_then(|a| {
        a.element(if is_vertical(dir) {
            "AXVerticalScrollBar"
        } else {
            "AXHorizontalScrollBar"
        })
        .ok()
    });
    let position = |bar: &Option<Element>| bar.as_ref().and_then(|b| b.number("AXValue"));
    let before = position(&bar);
    if before.is_some_and(|p| is_at_end(p, dir)) {
        return Ok(Effect::NoVisibleChange);
    }

    let page = page_action(dir);
    let by_action = match &area {
        Some(a) if a.actions().iter().any(|n| n == page) => hand.perform(a, page)?.is_ok(),
        _ => false,
    };
    if !by_action {
        let frame = area
            .as_ref()
            .and_then(Element::frame)
            .or(live.item.frame)
            .ok_or_else(|| failed("there is nothing to scroll here"))?;
        let place = place(s, live.window)?;
        let bounds = place.window.map_or(frame, |(_, f)| f);
        let at = coords::click_point(frame, bounds, &coords::displays()).ok_or_else(|| {
            ControlError::NotFound {
                what: "a visible part of the area to scroll".into(),
            }
        })?;
        refuse_prompts_at(&place.windows, at)?;
        let (dx, dy) = wheel(dir);
        hand.scroll(at, dx, dy, TICKS, app_route(s, place.window))?;
    }

    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(50));
        if let (Some(a), Some(b)) = (before, position(&bar))
            && (a - b).abs() > 1e-4
        {
            return Ok(Effect::Confirmed {
                detail: format!("scrolled from {:.0}% to {:.0}%", a * 100.0, b * 100.0),
            });
        }
    }
    Ok(super::unexplained(s))
}

/// The nearest area around something that scrolls.
pub(crate) fn scroll_area(element: &Element) -> Option<Element> {
    const MAX_PARENTS: usize = 60;
    let mut at = element.clone();
    for _ in 0..MAX_PARENTS {
        match at.text("AXRole")?.as_str() {
            "AXScrollArea" => return Some(at),
            "AXWindow" | "AXApplication" => return None,
            _ => at = at.element("AXParent").ok()?,
        }
    }
    None
}

fn is_vertical(dir: Direction) -> bool {
    matches!(dir, Direction::Up | Direction::Down)
}

fn is_at_end(position: f64, dir: Direction) -> bool {
    match dir {
        Direction::Down | Direction::Right => position >= 0.9999,
        Direction::Up | Direction::Left => position <= 0.0001,
    }
}

fn page_action(dir: Direction) -> &'static str {
    match dir {
        Direction::Up => "AXScrollUpByPage",
        Direction::Down => "AXScrollDownByPage",
        Direction::Left => "AXScrollLeftByPage",
        Direction::Right => "AXScrollRightByPage",
    }
}

pub(super) fn wheel(dir: Direction) -> (i32, i32) {
    match dir {
        Direction::Up => (0, LINES),
        Direction::Down => (0, -LINES),
        Direction::Left => (LINES, 0),
        Direction::Right => (-LINES, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_depends_on_the_direction() {
        assert!(is_at_end(1.0, Direction::Down) && !is_at_end(1.0, Direction::Up));
        assert!(is_at_end(0.0, Direction::Left) && !is_at_end(0.0, Direction::Right));
        assert!(!is_at_end(0.5, Direction::Down));
    }

    #[test]
    fn positive_wheel_deltas_go_up_and_left() {
        assert!(wheel(Direction::Up).1 > 0 && wheel(Direction::Down).1 < 0);
        assert!(wheel(Direction::Left).0 > 0 && wheel(Direction::Right).0 < 0);
    }
}
