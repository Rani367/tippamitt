//! Carrying something from one place to another, also between windows.
//!
//! Files, mail and rows are carried by the window server, which follows the real pointer. So with access to single apps
//! only, nothing is picked up that could end up hanging on the pointer of the person.

use super::{
    Seen, explain_change, failed, is_uncovered, is_under_system_ui, let_pass, look_up, prepare,
    refuse_prompts_at, same_target, slide,
};
use crate::{
    ax::{
        chromium,
        element::Element,
        session::{Resolved, Session},
    },
    control::{Control, spot_target},
    coords,
    hand::{Hand, Leg, Route, Way},
    permissions::{self, ControlScope},
    process,
    refs::Owner,
    text,
    windows::{self, Listed},
};
use contract::{AppInfo, ControlError, Effect, Point, Rect, Ref, Target, WindowRef};
use objc2::rc::autoreleasepool;
use std::{
    cell::Cell,
    collections::VecDeque,
    time::{Duration, Instant},
};

const LOOK_TIME: Duration = Duration::from_millis(1500);
/// While something is in the air there is no time to wait for a slow app.
const QUICK_LOOK: Duration = Duration::from_millis(400);
/// Time for another window to come to the front.
const RAISE_TIME: Duration = Duration::from_millis(600);
const GRIP: Duration = Duration::from_millis(120);
/// AppKit takes a shorter press on selected text for the start of a new selection.
const GRIP_TEXT: Duration = Duration::from_millis(350);
/// Finder opens a folder after about half a second, so stay well below that.
const DWELL: Duration = Duration::from_millis(120);
/// Shorter ways are no drag for most apps.
const SHORTEST: f64 = 8.0;
/// `kCGDraggingWindowLevel`: the picture of what is being carried.
const CARRIED: i32 = 500;

/// One end of the way, read just now.
#[derive(Clone, Debug)]
struct End {
    app: AppInfo,
    target: Target,
    window: WindowRef,
    /// Window server id and frame.
    place: (u32, Rect),
    at: Point,
    is_by_sight: bool,
}

/// `into` is the app that receives it.
pub(crate) fn drag(
    control: &Control,
    hand: Hand,
    from: Target,
    to: Target,
    into: AppInfo,
) -> Result<Effect, ControlError> {
    autoreleasepool(|_| {
        if from.secure || to.secure {
            return Err(ControlError::SecureInput);
        }
        let screen = windows::on_screen();
        let source = find(control, &from, true, &screen)?;
        let target = find(control, &to, false, &screen)?;
        if target.app.pid != into.pid {
            return Err(ControlError::WindowChanged);
        }
        if from.role == "slider" {
            let (at, app) = (target.at, source.app.clone());
            return control.act(&app, hand, move |s, hand| {
                let live = prepare(s, hand, &from)?;
                slide::set(s, hand, &live, slide::share_at(&live, at)?)
            });
        }
        let far = (target.at.x - source.at.x).hypot(target.at.y - source.at.y);
        if from.r == to.r || far < SHORTEST {
            return Err(failed("these are at the same place"));
        }
        let route = route(permissions::control_scope(), &source, &target)?;
        let_pass(&hand, &source.app, control.own_pid)?;
        carry(control, &hand, &source, &target, route, &screen)
    })
}

fn only_whole_mac() -> ControlError {
    failed(
        "macOS lets me carry things only with access to the whole Mac. Use cmd+c, then cmd+v or cmd+opt+v at the other place",
    )
}

/// Decided before anything is pressed.
fn route(scope: ControlScope, source: &End, target: &End) -> Result<Route, ControlError> {
    if scope == ControlScope::WholeMac {
        return Ok(Route::System);
    }
    // What an app draws itself follows the events. Anything with a name may be a file, a mail or a tab.
    let follows_events =
        source.is_by_sight && source.window == target.window && !shows_pages(&source.app);
    if !follows_events {
        return Err(only_whole_mac());
    }
    Ok(Route::App {
        pid: source.app.pid,
        window: Some(source.place),
        in_front: true,
    })
}

/// Pages can turn any press into a drag of the window server.
fn shows_pages(app: &AppInfo) -> bool {
    const OTHERS: [&str; 4] = [
        "com.apple.Safari",
        "org.mozilla.",
        "com.kagi.",
        "com.duckduckgo.",
    ];
    let executable = process::executable_path(app.pid);
    let bundle = executable.as_deref().and_then(chromium::bundle_of);
    OTHERS.iter().any(|o| app.bundle_id.starts_with(o))
        || chromium::is_chromium(&app.bundle_id, bundle)
}

/// Look one end up on the thread of its app.
fn find(
    control: &Control,
    target: &Target,
    is_source: bool,
    screen: &[Listed],
) -> Result<End, ControlError> {
    let displays = coords::displays();
    match control.owner(target.r)? {
        Owner::App(app, _) => {
            let app = control.reachable(app)?;
            let (wanted, screen) = (target.clone(), screen.to_vec());
            let (own_pid, name) = (control.own_pid, app.name.clone());
            let (window, place, at) = control.on_app(&app, LOOK_TIME, move |s, deadline| {
                let live = look_up(s, &wanted, deadline)?;
                let place = listed(s.window_id(live.window)?, &screen, &name)?;
                let frame = if is_source {
                    grip(&live)?
                } else {
                    live.item.frame
                };
                let hidden = || out_of_view(&wanted, is_source);
                let at = frame
                    .and_then(|f| coords::click_point(f, place.1, &displays))
                    .ok_or_else(hidden)?;
                // What lies behind another window comes to the front later. Everything else has to be there now.
                if on_top(&screen, place, at, own_pid) && is_uncovered(s, &live, at).is_err() {
                    return Err(hidden());
                }
                Ok((live.window, place, at))
            })?;
            Ok(End {
                app,
                target: target.clone(),
                window,
                place,
                at,
                is_by_sight: false,
            })
        }
        Owner::Spot(spot) => {
            let app = control.reachable(spot.app.clone())?;
            if !same_target(target, &spot_target(target.r, &spot)) {
                return Err(ControlError::StaleRef { r: target.r });
            }
            control.check_spot(target.r, &spot)?;
            let id = control.windows.lookup(spot.window)?.id;
            Ok(End {
                place: listed(id, screen, &app.name)?,
                app,
                target: target.clone(),
                window: spot.window,
                at: spot.at,
                is_by_sight: true,
            })
        }
    }
}

fn listed(id: Option<u32>, screen: &[Listed], app: &str) -> Result<(u32, Rect), ControlError> {
    let window = screen.iter().find(|w| Some(w.id) == id);
    window.map(|w| (w.id, w.frame)).ok_or_else(|| {
        failed(format!(
            "that window of {app} is on another desktop or minimized. Use cmd+c, focus and cmd+v"
        ))
    })
}

fn out_of_view(target: &Target, is_source: bool) -> ControlError {
    let name = text::line(&target.name, 80);
    let instead = if is_source {
        ""
    } else {
        ", or use cmd+c and cmd+v"
    };
    failed(format!(
        "\"{name}\" is out of view. Scroll to it first{instead}"
    ))
}

/// Our own windows let everything through at both ends, so what counts is what lies below them.
fn on_top(screen: &[Listed], place: (u32, Rect), at: Point, own_pid: i32) -> bool {
    windows::top_at(screen, at, own_pid).is_some_and(|w| w.id == place.0)
}

/// The part of something that it can be carried by. A press on the empty part of a row begins a new selection, and one
/// in a text does so unless it hits what is selected.
fn grip(live: &Resolved) -> Result<Option<Rect>, ControlError> {
    let element = &live.element;
    Ok(match live.item.role {
        "row" => label_of(element).or(live.item.frame),
        "editor" => {
            return Err(failed(
                "this page draws itself, so say with look which thing in it to carry",
            ));
        }
        "field" | "combobox" => {
            let selected = element
                .range("AXSelectedTextRange")
                .filter(|(_, length)| *length > 0)
                .ok_or_else(|| {
                    failed(format!(
                        "nothing is selected in \"{}\". Use select first",
                        live.item.name
                    ))
                })?;
            element.bounds_of(selected.0, selected.1.min(1))
        }
        _ => live.item.frame,
    })
}

/// The picture or the first letters in a row.
fn label_of(row: &Element) -> Option<Rect> {
    const MOST: usize = 40;
    const LETTERS: f64 = 24.0;
    let mut queue: VecDeque<_> = row.list("AXChildren", MOST).ok()?.into();
    for _ in 0..MOST {
        let next = queue.pop_front()?;
        let is_label = matches!(
            next.text("AXRole").as_deref(),
            Some("AXImage" | "AXStaticText" | "AXTextField")
        );
        match next.frame().filter(|f| is_label && f.w > 0.0 && f.h > 0.0) {
            Some(f) => {
                return Some(Rect {
                    w: f.w.min(LETTERS),
                    ..f
                });
            }
            None => queue.extend(next.list("AXChildren", MOST).unwrap_or_default()),
        }
    }
    None
}

/// A place in the menu bar, where nothing can be dropped, so that macOS lets it slide back.
fn menu_bar(displays: &[Rect]) -> Point {
    let main = displays.first().copied().unwrap_or_default();
    Point {
        x: main.x + main.w / 3.0,
        y: main.y + 4.0,
    }
}

fn carry(
    control: &Control,
    hand: &Hand,
    source: &End,
    target: &End,
    route: Route,
    screen: &[Listed],
) -> Result<Effect, ControlError> {
    let own_pid = control.own_pid;
    refuse_prompts_at(screen, source.at)?;
    refuse_prompts_at(screen, target.at)?;
    let is_same_window = source.place.0 == target.place.0;
    if !on_top(screen, source.place, source.at, own_pid) {
        bring_forward(hand, source, own_pid)?;
    }
    for end in [source, target] {
        if route == Route::System && is_under_system_ui(screen, end.at, end.app.pid) {
            return Err(failed(format!(
                "the Dock or a notification lies over \"{}\"",
                text::line(&end.target.name, 80)
            )));
        }
    }
    let before = state(control, source).ok();
    let way = Way {
        from: source.at,
        to: target.at,
        home: if is_same_window {
            source.at
        } else {
            menu_bar(&coords::displays())
        },
        grip: if matches!(source.target.role.as_str(), "field" | "combobox") {
            GRIP_TEXT
        } else {
            GRIP
        },
        dwell: DWELL,
    };
    let known = carried(screen);
    let was_carried = Cell::new(false);
    let still_there = || {
        is_there(control, source, LOOK_TIME)?;
        // In one window both ends can be asked about now, and not once its app is carrying something.
        if is_same_window {
            is_there(control, target, LOOK_TIME)?;
        }
        Ok(())
    };
    let on_way = |leg| {
        let screen = windows::on_screen();
        if carried(&screen).iter().any(|w| !known.contains(w)) {
            was_carried.set(true);
            if route != Route::System {
                return Err(only_whole_mac());
            }
        }
        if leg == Leg::Arrived {
            return Ok(());
        }
        if !on_top(&screen, target.place, target.at, own_pid) {
            bring_forward(hand, target, own_pid)?;
        }
        refuse_prompts_at(&windows::on_screen(), target.at)?;
        if source.app.pid == target.app.pid {
            // An app that is carrying something may not answer. Its window can be asked about without it.
            return window_is_there(target);
        }
        is_there(control, target, QUICK_LOOK)
    };
    hand.drag(way, route, &still_there, &on_way)?;

    // Something that is refused slides back, and its picture stays that long.
    std::thread::sleep(Duration::from_millis(200));
    let slides_back = carried(&windows::on_screen())
        .iter()
        .any(|w| !known.contains(w));
    if slides_back {
        return Ok(Effect::NoVisibleChange);
    }
    if was_carried.get() && !source.is_by_sight && is_gone(control, source) {
        return Ok(Effect::Confirmed {
            detail: format!(
                "\"{}\" is no longer where it was",
                text::line(&source.target.name, 80)
            ),
        });
    }
    // With two windows, one of them came to the front because of us, which says nothing about the drop.
    let change = before
        .filter(|_| is_same_window)
        .and_then(|before| explain_change(&before, &state(control, source).ok()?));
    Ok(change.map_or(Effect::Unknown, |detail| Effect::Confirmed { detail }))
}

fn carried(screen: &[Listed]) -> Vec<u32> {
    let windows = screen.iter().filter(|w| w.layer == CARRIED);
    windows.map(|w| w.id).collect()
}

fn state(control: &Control, end: &End) -> Result<Seen, ControlError> {
    let r: Option<Ref> = (!end.is_by_sight).then_some(end.target.r);
    control.on_app(&end.app, LOOK_TIME, move |s, deadline| {
        Ok(Seen::now(s, r, deadline))
    })
}

/// It moved to another place, and its app says so. Pages draw a list anew after every drop, so something new of the same
/// name at the same place is the old thing.
fn is_gone(control: &Control, end: &End) -> bool {
    let (r, at, window) = (end.target.r, end.at, end.window);
    let is_stale = || {
        control.on_app(&end.app, LOOK_TIME, move |s, deadline| {
            s.resolve(r, deadline).map(drop)
        }) == Err(ControlError::StaleRef { r })
    };
    let went = (0..4).any(|n| {
        std::thread::sleep(Duration::from_millis(if n == 0 { 0 } else { 100 }));
        is_stale()
    });
    if !went {
        return false;
    }
    let name = end.target.name.clone();
    let is_back = control.on_app(&end.app, LOOK_TIME, move |s, deadline| {
        let now = s.control_at(at, window, deadline)?;
        Ok(now.is_some_and(|(_, live)| live.item.name == name))
    });
    is_back == Ok(false)
}

fn window_is_there(end: &End) -> Result<(), ControlError> {
    let now = windows::by_id(end.place.0);
    if now.is_some_and(|w| coords::same_place(w.frame, end.place.1)) {
        Ok(())
    } else {
        Err(ControlError::WindowChanged)
    }
}

/// The same thing is still at this very place, and nothing of its own app covers it.
fn is_there(control: &Control, end: &End, time: Duration) -> Result<(), ControlError> {
    window_is_there(end)?;
    if end.is_by_sight {
        return Ok(());
    }
    let (target, at) = (end.target.clone(), end.at);
    control.on_app(&end.app, time, move |s: &mut Session, deadline| {
        is_uncovered(s, &look_up(s, &target, deadline)?, at)
    })
}

/// On this thread, with handles of its own, because the thread of the app may be busy.
fn bring_forward(hand: &Hand, end: &End, own_pid: i32) -> Result<(), ControlError> {
    let app = Element::app(end.app.pid);
    let windows = app
        .list("AXWindows", 200)
        .map_err(|f| f.into_error(&end.app))?;
    if let Some(window) = windows.iter().find(|w| w.window_id() == Some(end.place.0)) {
        let _ = hand.perform(window, "AXRaise")?;
    }
    // Apps differ in which of these they honour, and the look below decides.
    let _ = hand.set_flag(&app, "AXFrontmost", true)?;
    let end_of_wait = Instant::now() + RAISE_TIME;
    loop {
        if on_top(&windows::on_screen(), end.place, end.at, own_pid) {
            return Ok(());
        }
        if Instant::now() >= end_of_wait {
            return Err(failed(format!(
                "{} did not come to the front. Use cmd+c, focus and cmd+v",
                end.app.name
            )));
        }
        hand.rest(Duration::from_millis(16))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(role: &str, bundle_id: &str, window: u32, is_by_sight: bool) -> End {
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 300.0,
        };
        End {
            app: AppInfo {
                bundle_id: bundle_id.into(),
                name: "App".into(),
                pid: -7,
            },
            target: Target {
                r: Ref(1),
                role: role.into(),
                name: "Q3 report.pdf".into(),
                confirmed_name: true,
                identifier: None,
                secure: false,
                multiline: false,
                frame: Some(frame),
                point: None,
            },
            window: WindowRef(window),
            place: (window, frame),
            at: frame.center(),
            is_by_sight,
        }
    }

    #[test]
    fn with_the_whole_mac_everything_is_carried_as_by_a_hand() {
        let (file, folder) = (
            end("row", "com.apple.finder", 1, false),
            end("row", "com.apple.finder", 2, false),
        );
        assert_eq!(
            route(ControlScope::WholeMac, &file, &folder),
            Ok(Route::System)
        );
    }

    #[test]
    fn with_chosen_apps_a_file_is_refused_before_anything_is_pressed() {
        let refused = Err(only_whole_mac());
        let scope = ControlScope::ChosenApps;
        let file = end("row", "com.apple.finder", 1, false);
        assert_eq!(
            route(scope, &file, &end("row", "com.apple.finder", 1, false)),
            refused
        );
        // A place on a canvas follows the events, but not into another window, and not on a page.
        let spot = |window| end("spot", "com.example.draw", window, true);
        assert!(matches!(
            route(scope, &spot(1), &spot(1)),
            Ok(Route::App { pid: -7, .. })
        ));
        assert_eq!(route(scope, &spot(1), &spot(2)), refused);
        for browser in [
            "com.apple.Safari",
            "com.google.Chrome",
            "org.mozilla.firefox",
        ] {
            let place = end("spot", browser, 1, true);
            assert_eq!(route(scope, &place, &place), refused, "{browser}");
        }
    }

    #[test]
    fn a_window_that_is_not_here_is_said_in_words() {
        let window = Listed {
            id: 4,
            pid: 1,
            layer: 0,
            title: String::new(),
            frame: Rect::default(),
            alpha: 1.0,
        };
        let screen = [window];
        assert_eq!(listed(Some(4), &screen, "Mail"), Ok((4, Rect::default())));
        for id in [Some(5), None] {
            assert!(matches!(
                listed(id, &screen, "Mail"),
                Err(ControlError::Failed { message }) if message.contains("Mail")
            ));
        }
    }

    #[test]
    fn home_between_two_windows_is_the_menu_bar_of_the_main_display() {
        let displays = [
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1500.0,
                h: 980.0,
            },
            Rect {
                x: -1920.0,
                y: -200.0,
                w: 1920.0,
                h: 1080.0,
            },
        ];
        assert_eq!(menu_bar(&displays), Point { x: 500.0, y: 4.0 });
        assert!(menu_bar(&[]).x.is_finite());
    }
}
