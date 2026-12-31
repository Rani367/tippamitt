use super::{Seen, failed, observe};
use crate::{
    ax::{Fault, element::Element, session::Session},
    hand::Hand,
    text,
};
use contract::{AppInfo, ControlError, Effect};
use std::time::Duration;

const MAX_ITEMS: usize = 400;

/// Choose a menu bar item by its path, without showing the menu when the app allows it.
pub(crate) fn choose(
    s: &mut Session,
    hand: &Hand,
    path: &[String],
) -> Result<Effect, ControlError> {
    let mut opened = None;
    let result = follow(s, hand, path, &mut opened);
    if let (Err(_), Some(menu)) = (&result, opened) {
        // Leave no menu hanging open. After a stop this is refused, and the person has control.
        let _ = hand.perform(&menu, "AXCancel");
    }
    result
}

/// `opened` becomes the outermost menu that had to be opened on the way. Closing it closes those inside it.
fn follow(
    s: &mut Session,
    hand: &Hand,
    path: &[String],
    opened: &mut Option<Element>,
) -> Result<Effect, ControlError> {
    let fail = |fault: Fault| fault.into_error(&s.app);
    let Some((leaf, menus)) = path.split_last().filter(|(_, menus)| !menus.is_empty()) else {
        return Err(failed("a menu path needs a menu and an item"));
    };
    let mut at = s.root.element("AXMenuBar").map_err(fail)?;
    for (depth, label) in menus.iter().enumerate() {
        let item = pick_child(&s.app, &at, label, &path[..depth])?;
        at = submenu(&item).ok_or_else(|| missing(&path[depth + 1], &path[..=depth]))?;
        if at.list("AXChildren", 1).map_err(fail)?.is_empty() {
            // Some apps fill a menu only when it opens.
            opened.get_or_insert_with(|| at.clone());
            match hand.perform(&item, "AXPress")? {
                // Whoever is busy filling the menu may answer late, and it opens all the same.
                Ok(()) | Err(Fault::NoAnswer) => {}
                Err(fault) => return Err(fail(fault)),
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    press(s, hand, &at, leaf, menus)
}

fn press(
    s: &mut Session,
    hand: &Hand,
    menu: &Element,
    leaf: &str,
    above: &[String],
) -> Result<Effect, ControlError> {
    let item = pick_child(&s.app, menu, leaf, above)?;
    if item.flag("AXEnabled") == Some(false) {
        return Err(failed(format!("the menu item \"{leaf}\" is disabled")));
    }
    if submenu(&item).is_some_and(|m| !m.list("AXChildren", 1).unwrap_or_default().is_empty()) {
        return Err(failed(format!(
            "\"{leaf}\" is a submenu, so name the item inside it"
        )));
    }
    let mark = item.text("AXMenuItemMarkChar");
    let before = Seen::now(s, None, hand.deadline());
    s.still_as_judged(false)?;
    match hand.perform(&item, "AXPress")? {
        Ok(()) | Err(Fault::NoAnswer) => {}
        Err(fault) => return Err(fault.into_error(&s.app)),
    }
    let seen = observe(s, hand, &before, None);
    let after = item.text("AXMenuItemMarkChar");
    if !matches!(seen, Effect::Confirmed { .. }) && mark != after {
        let detail = if after.is_some_and(|m| !m.is_empty()) {
            "the menu item is now ticked"
        } else {
            "the menu item is no longer ticked"
        };
        return Ok(Effect::Confirmed {
            detail: detail.into(),
        });
    }
    Ok(seen)
}

pub(crate) fn submenu(item: &Element) -> Option<Element> {
    item.list("AXChildren", 1).ok()?.into_iter().next()
}

fn missing(label: &str, above: &[String]) -> ControlError {
    let place = above
        .last()
        .map_or("the menu bar".into(), |m| format!("the {m} menu"));
    ControlError::NotFound {
        what: format!("\"{label}\" in {place}"),
    }
}

pub(crate) fn pick_child(
    app: &AppInfo,
    menu: &Element,
    label: &str,
    above: &[String],
) -> Result<Element, ControlError> {
    let mut items = menu
        .list("AXChildren", MAX_ITEMS)
        .map_err(|f| f.into_error(app))?;
    let titles: Vec<String> = items
        .iter()
        .map(|i| i.text("AXTitle").unwrap_or_default())
        .collect();
    match pick(&titles, label) {
        Pick::One(index) => Ok(items.swap_remove(index)),
        Pick::None => Err(missing(label, above)),
        Pick::Several => Err(failed(format!(
            "more than one menu item is called \"{label}\""
        ))),
    }
}

#[derive(Debug, PartialEq)]
enum Pick {
    One(usize),
    None,
    Several,
}

/// An exact title wins. Otherwise case and a trailing ellipsis may differ, but nothing else.
fn pick(titles: &[String], label: &str) -> Pick {
    let matching = |same: &dyn Fn(&str) -> bool| {
        titles
            .iter()
            .enumerate()
            .filter(|(_, t)| same(t))
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let wanted = text::fold(label);
    if wanted.is_empty() {
        return Pick::None;
    }
    let exact = matching(&|t| t == label);
    let found = if exact.is_empty() {
        matching(&|t| text::fold(t) == wanted)
    } else {
        exact
    };
    match found[..] {
        [one] => Pick::One(one),
        [] => Pick::None,
        _ => Pick::Several,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_match_by_title_and_never_by_guess() {
        let titles: Vec<String> = ["New", "Save", "Save As…", "save as...", "", "Delete"]
            .map(String::from)
            .to_vec();
        assert_eq!(pick(&titles, "Save"), Pick::One(1));
        assert_eq!(pick(&titles, "Save As…"), Pick::One(2));
        assert_eq!(pick(&titles, "SAVE AS"), Pick::Several);
        assert_eq!(pick(&titles, "delete"), Pick::One(5));
        assert_eq!(pick(&titles, "Del"), Pick::None);
        assert_eq!(pick(&titles, " "), Pick::None, "a separator has no title");
        assert_eq!(pick(&titles, ""), Pick::None);
    }
}
