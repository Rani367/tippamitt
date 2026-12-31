//! Carrying out permitted actions, least intrusive route first: accessibility action,
//! accessibility text, events to the app, and system-wide events last. Each action reads the
//! result back and claims success only when the change itself was seen.

mod drag;
mod editor;
mod hover;
mod media;
pub(crate) mod menu;
mod open;
mod scroll;
mod select;
mod slide;
mod spot;
mod typing;
mod window;

pub(crate) use drag::drag;
pub(crate) use hover::hover;
pub(crate) use media::media;
pub(crate) use menu::choose as menu;
pub(crate) use open::{app as open_app, app_for_url, let_pass, shows_page, url as open_url};
pub(crate) use scroll::{scroll, scroll_area};
pub(crate) use select::select;
pub(crate) use slide::slide;
pub(crate) use spot::{click as click_spot, scroll as scroll_spot, type_text as type_at_spot};
pub(crate) use typing::type_text;
pub(crate) use window::focus as focus_window;

use crate::{
    ax::{
        Fault,
        element::Element,
        session::{Resolved, Session},
    },
    coords,
    hand::{Chord, Hand, KeyMap, Route},
    permissions::{self, ControlScope},
    pointer, protected, text,
    windows::{self, Listed},
};
use contract::{
    Button, ControlError, Effect, PermissionKind, Point, Rect, Ref, States, Target, WindowRef,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// What an action needs to know besides its target.
#[derive(Clone)]
pub(crate) struct Env {
    pub keys: Arc<KeyMap>,
}

fn failed(message: impl Into<String>) -> ControlError {
    ControlError::Failed {
        message: message.into(),
    }
}

/// Read the target again and insist that it is still what the person or policy approved.
fn look_up(s: &Session, target: &Target, deadline: Instant) -> Result<Resolved, ControlError> {
    let live = s.resolve(target.r, deadline)?;
    if !same_target(target, &live.target(target.r)) {
        return Err(ControlError::StaleRef { r: target.r });
    }
    // What another process draws into a window answers with that process's id. It may be a prompt of macOS.
    if let Some(pid) = live.element.pid().filter(|pid| *pid != s.app.pid) {
        protected::refuse_protected(pid)?;
    }
    Ok(live)
}

/// The same for something that has to be usable.
fn prepare(s: &Session, hand: &Hand, target: &Target) -> Result<Resolved, ControlError> {
    let live = look_up(s, target, hand.deadline())?;
    if live.item.states.disabled {
        return Err(failed(format!(
            "{} \"{}\" is disabled",
            live.item.role, live.item.name
        )));
    }
    Ok(live)
}

/// Position may change between approval and action. Identity may not.
pub(crate) fn same_target(a: &Target, b: &Target) -> bool {
    (a.r, &a.role, &a.name, &a.identifier, a.secure)
        == (b.r, &b.role, &b.name, &b.identifier, b.secure)
}

/// What can be compared before and after an action.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    window: Option<usize>,
    title: String,
    window_count: usize,
    menu_open: bool,
    target: Option<TargetState>,
}

#[derive(Clone, Debug, PartialEq)]
struct TargetState {
    value: Option<String>,
    states: States,
    editable: bool,
}

impl Seen {
    fn now(s: &Session, target: Option<Ref>, deadline: Instant) -> Self {
        let window = s.front_window().ok();
        let windows = windows::on_screen();
        Self {
            title: window
                .as_ref()
                .and_then(|w| w.text("AXTitle"))
                .map(|t| text::line(&t, 80))
                .unwrap_or_default(),
            window: window.map(|w| w.key()),
            window_count: windows
                .iter()
                .filter(|w| w.pid == s.app.pid && w.layer == 0)
                .count(),
            menu_open: windows
                .iter()
                .any(|w| w.pid == s.app.pid && w.layer == MENU_LAYER),
            target: target
                .and_then(|r| s.resolve(r, deadline).ok())
                .map(|live| TargetState {
                    editable: matches!(live.item.role, "field" | "combobox"),
                    value: live.item.value,
                    states: live.item.states,
                }),
        }
    }
}

/// Window level of pop-up menus.
pub(crate) const MENU_LAYER: i32 = 101;

/// A change that the action itself explains, in words, or `None`.
fn explain_change(before: &Seen, after: &Seen) -> Option<String> {
    if let (Some(a), Some(b)) = (&before.target, &after.target) {
        if a.states.checked != b.states.checked {
            return b.states.checked.map(|on| {
                if on {
                    "it is now checked"
                } else {
                    "it is now unchecked"
                }
                .into()
            });
        }
        if a.states.expanded != b.states.expanded {
            return b.states.expanded.map(|open| {
                if open {
                    "it is now expanded"
                } else {
                    "it is now collapsed"
                }
                .into()
            });
        }
        if !a.states.selected && b.states.selected {
            return Some("it is now selected".into());
        }
        if b.editable && b.states.focused {
            return Some("the field has the keyboard focus".into());
        }
        if a.value != b.value && !b.editable {
            return b
                .value
                .as_ref()
                .map(|v| format!("it now shows \"{}\"", text::line(v, 80)));
        }
    }
    if !before.menu_open && after.menu_open {
        return Some("a menu opened".into());
    }
    if before.window != after.window && after.window.is_some() {
        return Some(if after.title.is_empty() {
            "another window is in front".into()
        } else {
            format!("the window \"{}\" is in front", after.title)
        });
    }
    match after.window_count.cmp(&before.window_count) {
        std::cmp::Ordering::Greater => Some("a window opened".into()),
        std::cmp::Ordering::Less => Some("a window closed".into()),
        std::cmp::Ordering::Equal if before.title != after.title && !after.title.is_empty() => {
            Some(format!("the window title is now \"{}\"", after.title))
        }
        std::cmp::Ordering::Equal => None,
    }
}

/// Watch for the result of an action. Something else on screen changing is not proof, so that
/// ends as `Unknown`.
fn observe(s: &mut Session, hand: &Hand, before: &Seen, target: Option<Ref>) -> Effect {
    for pause in [40, 80, 160, 250] {
        std::thread::sleep(Duration::from_millis(pause));
        if hand.admit().is_err() {
            return Effect::Unknown;
        }
        if let Some(detail) = explain_change(before, &Seen::now(s, target, hand.deadline())) {
            return Effect::Confirmed { detail };
        }
    }
    unexplained(s)
}

/// Either nothing at all changed, or something did that we cannot attribute to the action.
fn unexplained(s: &mut Session) -> Effect {
    match s.has_changed(Instant::now() + Duration::from_millis(400)) {
        Some(false) => Effect::NoVisibleChange,
        _ => Effect::Unknown,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AxRoute {
    Perform(&'static str),
    Focus,
    Select,
}

/// The accessibility way to do what a click would do, if the element offers one.
fn ax_route(role: &str, button: Button, count: u8, actions: &[String]) -> Option<AxRoute> {
    let offered = |names: &[&'static str]| {
        names
            .iter()
            .find(|n| actions.iter().any(|a| a == *n))
            .map(|n| AxRoute::Perform(n))
    };
    match (button, count) {
        (Button::Right, _) => offered(&["AXShowMenu"]),
        (Button::Left, 1) => match role {
            "field" | "combobox" => Some(AxRoute::Focus),
            "row" => offered(&["AXPress"]).or(Some(AxRoute::Select)),
            _ => offered(&["AXPress", "AXPick"]),
        },
        (Button::Left, 2) => offered(&["AXOpen"]),
        _ => None,
    }
}

/// Whether the first press provably had no effect, so that pressing again another way cannot do it twice. A window that
/// looks the same proves nothing about a button: the message may be on its way.
fn did_nothing(route: AxRoute, before: &Seen, seen: &Effect) -> bool {
    let shows_its_effect = match route {
        // Doing these twice is the same as doing them once.
        AxRoute::Focus | AxRoute::Select | AxRoute::Perform("AXShowMenu") => true,
        AxRoute::Perform(_) => before
            .target
            .as_ref()
            .is_some_and(|t| t.states.checked.is_some()),
    };
    shows_its_effect && *seen == Effect::NoVisibleChange
}

/// With access to the whole Mac, clicks take the way of a real mouse, which every app understands. That is only safe
/// where nothing else can be hit. Otherwise they go straight to the app, which works for single apps as well.
fn event_route(app: Route, scope: ControlScope, on_top: bool) -> Route {
    match app {
        Route::App { in_front: true, .. } if scope == ControlScope::WholeMac && on_top => {
            Route::System
        }
        _ => app,
    }
}

pub(crate) fn click(
    s: &mut Session,
    hand: &Hand,
    target: &Target,
    button: Button,
    count: u8,
) -> Result<Effect, ControlError> {
    let live = prepare(s, hand, target)?;
    if live.drawn_in.is_some() {
        return editor::click(s, hand, &live, button, count);
    }
    if let Some(p) = target.point.filter(|p| !s.is_at(&live.element, *p)) {
        return Err(ControlError::NotFound {
            what: format!("\"{}\" at {:.0}, {:.0}", target.name, p.x, p.y),
        });
    }
    let before = Seen::now(s, Some(target.r), hand.deadline());
    let route = ax_route(live.item.role, button, count, &live.element.actions());
    if let Some(route) = route {
        let result = match route {
            AxRoute::Perform(action) => hand.perform(&live.element, action)?,
            AxRoute::Focus => hand.set_flag(&live.element, "AXFocused", true)?,
            AxRoute::Select => hand.set_flag(&live.element, "AXSelected", true)?,
        };
        match result {
            // No answer may only mean that the app is busy showing what we asked for.
            Ok(()) | Err(Fault::NoAnswer) => return Ok(observe(s, hand, &before, Some(target.r))),
            Err(Fault::Unsupported) => {}
            Err(Fault::Gone) => return Err(ControlError::StaleRef { r: target.r }),
            Err(fault @ Fault::Denied) => return Err(fault.into_error(&s.app)),
            // Some apps report an error and act anyway, perhaps without showing it.
            Err(Fault::Other(_)) => {
                let seen = observe(s, hand, &before, Some(target.r));
                if !did_nothing(route, &before, &seen) {
                    return Ok(seen);
                }
            }
        }
    }
    click_with_events(s, hand, &live, target.point, button, count)?;
    Ok(observe(s, hand, &before, Some(target.r)))
}

/// Where an element's window is, and the front-to-back list it was found in.
struct Place {
    windows: Vec<Listed>,
    window: Option<(u32, Rect)>,
}

fn place(s: &Session, window: WindowRef) -> Result<Place, ControlError> {
    let windows = windows::on_screen();
    let window = match s.window_id(window)? {
        Some(id) => Some(
            windows
                .iter()
                .find(|w| w.id == id)
                .map(|w| (id, w.frame))
                .ok_or(ControlError::WindowChanged)?,
        ),
        None => None,
    };
    Ok(Place { windows, window })
}

/// A system prompt anywhere above the point means hands off, whatever is on top of it.
fn refuse_prompts_at(windows: &[Listed], p: Point) -> Result<(), ControlError> {
    let mut owners: Vec<i32> = windows::owners_at(windows, p).collect();
    owners.sort_unstable();
    owners.dedup();
    owners.into_iter().try_for_each(protected::refuse_protected)
}

fn is_on_top(place: &Place, p: Point, own_pid: i32) -> bool {
    let ours = place
        .windows
        .iter()
        .any(|w| w.pid == own_pid && w.layer as isize != pointer::LEVEL && w.frame.contains(p));
    let top = windows::top_at(&place.windows, p, own_pid).map(|w| w.id);
    !ours && top.is_some() && top == place.window.map(|(id, _)| id)
}

/// The Dock or a notification would take a real click here.
fn is_under_system_ui(windows: &[Listed], p: Point, app: i32) -> bool {
    let own_pid = std::process::id() as i32;
    windows::is_under_other_layers(windows, p, app, own_pid, || Element::at(p).ok()?.pid())
}

/// Where the pointer goes for something, and which way events take to get there.
struct Aim {
    at: Point,
    route: Route,
}

/// Bring it into view if necessary, and find a part of it that can be seen.
fn aim(
    s: &Session,
    hand: &Hand,
    live: &Resolved,
    point: Option<Point>,
) -> Result<Aim, ControlError> {
    let unseen = || ControlError::NotFound {
        what: format!("a visible part of \"{}\"", live.item.name),
    };
    let mut frame = live.item.frame.ok_or_else(unseen)?;
    let place = place(s, live.window)?;
    let bounds = place.window.map_or(frame, |(_, frame)| frame);
    let displays = coords::displays();
    if coords::click_point(frame, bounds, &displays).is_none() {
        // Failure leaves the element out of view, which the next line notices.
        let _ = hand.perform(&live.element, "AXScrollToVisible")?;
        std::thread::sleep(Duration::from_millis(150));
        frame = live.element.frame().ok_or_else(unseen)?;
    }
    let at = match point {
        Some(p) => p,
        None => coords::click_point(frame, bounds, &displays).ok_or_else(unseen)?,
    };
    refuse_prompts_at(&place.windows, at)?;
    is_uncovered(s, live, at)?;
    let route = route_to(s, &place, at);
    Ok(Aim { at, route })
}

fn is_uncovered(s: &Session, live: &Resolved, at: Point) -> Result<(), ControlError> {
    if let Some(frame) = live.drawn_in {
        // What takes the keys of such a page lies elsewhere, so only its window can be told.
        let now = place(s, live.window)?.window;
        return match now {
            Some((_, now)) if coords::same_place(now, frame) => Ok(()),
            _ => Err(ControlError::WindowChanged),
        };
    }
    if s.is_at(&live.element, at) {
        Ok(())
    } else {
        Err(failed(format!(
            "something else is in front of \"{}\"",
            live.item.name
        )))
    }
}

fn route_to(s: &Session, place: &Place, at: Point) -> Route {
    let route = event_route(
        app_route(s, place.window),
        permissions::control_scope(),
        is_on_top(place, at, std::process::id() as i32),
    );
    if route == Route::System && is_under_system_ui(&place.windows, at, s.app.pid) {
        return app_route(s, place.window);
    }
    route
}

fn click_with_events(
    s: &Session,
    hand: &Hand,
    live: &Resolved,
    point: Option<Point>,
    button: Button,
    count: u8,
) -> Result<(), ControlError> {
    let Aim { at, route } = aim(s, hand, live, point)?;
    hand.click(at, button, count, route, &|| is_uncovered(s, live, at))
}

fn app_route(s: &Session, window: Option<(u32, Rect)>) -> Route {
    Route::App {
        pid: s.app.pid,
        window,
        in_front: s.root.flag("AXFrontmost") == Some(true),
    }
}

/// Press a shortcut in the app in front.
pub(crate) fn key(
    s: &mut Session,
    hand: &Hand,
    env: &Env,
    chord: Chord,
) -> Result<Effect, ControlError> {
    let focused = s.focused();
    refuse_secret_focus(focused.as_ref())?;
    // What another process draws into a window answers with that process's id. It may be a prompt of macOS.
    if let Some(pid) = focused.and_then(|e| e.pid()).filter(|p| *p != s.app.pid) {
        protected::refuse_protected(pid)?;
    }
    let route = if chord.is_system_wide() {
        if permissions::control_scope() != ControlScope::WholeMac {
            return Err(ControlError::PermissionDenied {
                kind: PermissionKind::Control,
                bundle_id: None,
                name: "shortcuts that belong to macOS".into(),
            });
        }
        if windows::on_screen()
            .iter()
            .any(|w| protected::is_protected(w.pid))
        {
            return Err(ControlError::SecureInput);
        }
        Route::System
    } else {
        app_route(s, None)
    };
    let (code, mods) = chord.resolve(&env.keys)?;
    let before = Seen::now(s, None, hand.deadline());
    s.still_as_judged(true)?;
    hand.key(code, mods, route)?;
    Ok(observe(s, hand, &before, None))
}

/// Never type or press keys while a password is being entered, here or in any other app. The two need different answers
/// from the person, and only one of them is about what is in front.
fn refuse_secret_focus(focused: Option<&Element>) -> Result<(), ControlError> {
    let secret = focused
        .and_then(|e| e.text("AXSubrole"))
        .is_some_and(|s| s == "AXSecureTextField");
    secret_entry(secret, protected::secure_input_active())
}

fn secret_entry(focused: bool, anywhere: bool) -> Result<(), ControlError> {
    match (focused, anywhere) {
        (true, _) => Err(ControlError::SecureInput),
        (false, true) => Err(ControlError::SecureEntryByOtherApp),
        (false, false) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen() -> Seen {
        let states = States {
            checked: Some(false),
            ..States::default()
        };
        Seen {
            window: Some(1),
            title: "Inbox".into(),
            window_count: 1,
            menu_open: false,
            target: Some(TargetState {
                value: None,
                states,
                editable: false,
            }),
        }
    }

    #[test]
    fn only_explained_changes_count_as_proof() {
        let before = seen();
        assert_eq!(explain_change(&before, &before), None);

        let mut after = seen();
        after.target.as_mut().unwrap().states.checked = Some(true);
        assert_eq!(
            explain_change(&before, &after).unwrap(),
            "it is now checked"
        );

        let after = Seen {
            window: Some(2),
            title: "Save".into(),
            ..seen()
        };
        assert_eq!(
            explain_change(&before, &after).unwrap(),
            "the window \"Save\" is in front"
        );
        let after = Seen {
            window_count: 0,
            ..seen()
        };
        assert_eq!(explain_change(&before, &after).unwrap(), "a window closed");
        let after = Seen {
            menu_open: true,
            ..seen()
        };
        assert_eq!(explain_change(&before, &after).unwrap(), "a menu opened");
        // The control vanished. A re-rendered page does that without anything having happened.
        assert_eq!(
            explain_change(
                &before,
                &Seen {
                    target: None,
                    ..seen()
                }
            ),
            None
        );
    }

    #[test]
    fn losing_a_selection_is_not_proof_of_selecting() {
        let mut before = seen();
        before.target.as_mut().unwrap().states.selected = true;
        assert_eq!(explain_change(&before, &seen()), None);
    }

    #[test]
    fn clicks_prefer_what_the_element_offers() {
        let actions = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let press = actions(&["AXShowMenu", "AXPress"]);
        assert_eq!(
            ax_route("button", Button::Left, 1, &press),
            Some(AxRoute::Perform("AXPress"))
        );
        assert_eq!(
            ax_route("button", Button::Right, 1, &press),
            Some(AxRoute::Perform("AXShowMenu"))
        );
        assert_eq!(
            ax_route("button", Button::Left, 2, &press),
            None,
            "a press is not a double click"
        );
        assert_eq!(
            ax_route("field", Button::Left, 1, &press),
            Some(AxRoute::Focus)
        );
        assert_eq!(ax_route("row", Button::Left, 1, &[]), Some(AxRoute::Select));
        assert_eq!(ax_route("text", Button::Left, 1, &[]), None);
    }

    #[test]
    fn a_failed_press_is_repeated_only_when_it_provably_did_nothing() {
        let with = |checked| {
            let mut s = seen();
            s.target.as_mut().unwrap().states.checked = checked;
            s
        };
        let (button, checkbox) = (with(None), with(Some(false)));
        let press = AxRoute::Perform("AXPress");
        assert!(
            !did_nothing(press, &button, &Effect::NoVisibleChange),
            "a Send button may be sending"
        );
        assert!(!did_nothing(
            AxRoute::Perform("AXOpen"),
            &button,
            &Effect::NoVisibleChange
        ));
        assert!(did_nothing(press, &checkbox, &Effect::NoVisibleChange));
        for route in [AxRoute::Focus, AxRoute::Select, press] {
            assert!(!did_nothing(route, &checkbox, &Effect::Unknown));
        }
        assert!(did_nothing(
            AxRoute::Select,
            &button,
            &Effect::NoVisibleChange
        ));
    }

    #[test]
    fn a_password_here_and_secure_entry_elsewhere_are_told_apart() {
        assert_eq!(secret_entry(true, true), Err(ControlError::SecureInput));
        assert_eq!(
            secret_entry(false, true),
            Err(ControlError::SecureEntryByOtherApp)
        );
        assert_eq!(secret_entry(false, false), Ok(()));
    }

    #[test]
    fn clicks_go_system_wide_only_where_nothing_else_can_be_hit() {
        let app = |in_front| Route::App {
            pid: 1,
            window: None,
            in_front,
        };
        let front = app(true);
        assert_eq!(
            event_route(front, ControlScope::WholeMac, true),
            Route::System
        );
        assert_eq!(event_route(front, ControlScope::ChosenApps, true), front);
        assert_eq!(event_route(front, ControlScope::WholeMac, false), front);
        assert_eq!(
            event_route(app(false), ControlScope::WholeMac, true),
            app(false)
        );
    }

    #[test]
    fn approval_covers_identity_and_not_position() {
        let target = Target {
            r: Ref(1),
            role: "button".into(),
            name: "Send".into(),
            confirmed_name: true,
            identifier: None,
            secure: false,
            multiline: false,
            frame: None,
            point: None,
        };
        assert!(same_target(
            &target,
            &Target {
                frame: Some(Rect::default()),
                ..target.clone()
            }
        ));
        assert!(!same_target(
            &target,
            &Target {
                name: "Send all".into(),
                ..target.clone()
            }
        ));
        assert!(!same_target(
            &target,
            &Target {
                secure: true,
                ..target.clone()
            }
        ));
    }
}
