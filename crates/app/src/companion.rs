//! The hollow: a panel that hangs from the notch, takes the keyboard only when asked, and never activates the app.
//! Everything here runs on the main thread, except where it says otherwise.

use crate::{
    flight,
    gate::Gate,
    geometry::{self, Area, Display},
    shell::Shell,
    types::Notch,
    webkit,
};
use contract::Point;
use objc2_app_kit::{
    NSApplication, NSApplicationDidChangeScreenParametersNotification, NSEvent, NSResponder,
    NSScreen, NSWindow, NSWindowAnimationBehavior, NSWindowOrderingMode,
};
use objc2_foundation::{
    MainThreadMarker, NSNotificationCenter, NSNumber, NSPoint, NSRect, NSRunLoop,
    NSRunLoopCommonModes, NSSize, NSTimer, ns_string,
};
use std::{
    ptr::NonNull,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewUrl, utils::config::BackgroundThrottlingPolicy};
use tauri_nspanel::{
    CollectionBehavior, ManagerExt, PanelBuilder, PanelHandle, PanelLevel, StyleMask,
};

#[cfg(debug_assertions)]
mod motion;
#[cfg(debug_assertions)]
pub use motion::is_measured;

pub const LABEL: &str = "companion";

/// On its own, because the macro brings many imports with it.
mod hollow {
    tauri_nspanel::tauri_panel! {
        panel!(Hollow {
            config: {
                can_become_key_window: true,
                can_become_main_window: false,
                is_floating_panel: true
            }
        })
    }
}
use hollow::Hollow;

#[derive(Debug, Default)]
struct State {
    /// How big the hollow is, or is going to be in a moment. The page says so.
    hollow: Option<(f64, f64)>,
    display: Option<u32>,
    shown: bool,
    told: Option<Notch>,
    /// Tip is about to click something under the panel.
    stands_aside: bool,
    lets_clicks_through: bool,
    /// The person's pointer is over the hollow, as the page was told.
    pointed_at: bool,
    /// The timer that looks where the mouse is runs.
    watched: bool,
}

impl State {
    fn is_closed(&self) -> bool {
        self.hollow
            .is_none_or(|size| geometry::is_closed(size, self.told))
    }
}

#[derive(Default)]
struct Companion {
    state: Mutex<State>,
    gate: Gate,
}

/// How long the page's messages wait for it to become visible. Measured on an M5: 10 to 70 ms.
const PATIENCE: Duration = Duration::from_millis(150);

/// The level of the mitt on the desktop, `LEVEL` in `control::pointer`. Just above pop-up menus.
const MITT: i64 = 102;

/// How often the panel looks whether the mouse is over the hollow, while it is on screen. A person needs longer than
/// this between arriving at a button and pressing it.
const LOOK: f64 = 1.0 / 30.0;

/// Tells the shell that the page can draw now. See [`Gate`].
const REPORT_VISIBLE: &str = "document.addEventListener('visibilitychange', () => { if (!document.hidden) window.__TAURI_INTERNALS__.invoke('companion_visible'); });";

fn state(app: &AppHandle) -> MutexGuard<'_, State> {
    app.state::<Companion>()
        .inner()
        .state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn panel(app: &AppHandle) -> Option<PanelHandle<tauri::Wry>> {
    app.get_webview_panel(LABEL).ok()
}

/// Before anything else in this module.
pub fn prepare(app: &AppHandle) {
    app.manage(Companion::default());
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let main = MainThreadMarker::new().expect("setup runs on the main thread");
    let configuration = webkit::configuration(main);
    PanelBuilder::<_, Hollow>::new(app, LABEL)
        .url(WebviewUrl::App(
            crate::window::address("companion.html", None).into(),
        ))
        .title("Tippamitt")
        .level(PanelLevel::Status)
        .style_mask(StyleMask::empty().borderless().nonactivating_panel())
        .collection_behavior(
            CollectionBehavior::new()
                .can_join_all_spaces()
                .stationary()
                .full_screen_auxiliary()
                .ignores_cycle(),
        )
        .transparent(true)
        .opaque(false)
        .has_shadow(false)
        .hides_on_deactivate(false)
        .no_activate(true)
        .with_window(move |window| {
            window
                .visible(false)
                .focused(false)
                .decorations(false)
                .transparent(true)
                .resizable(false)
                .skip_taskbar(true)
                .accept_first_mouse(true)
                .allow_link_preview(false)
                .on_navigation(is_ours)
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                // The page must answer the shortcut at once, although its window is hidden most of the time.
                .background_throttling(BackgroundThrottlingPolicy::Disabled)
                .initialization_script(webkit::QUIET_CONTEXT_MENU)
                .initialization_script(REPORT_VISIBLE)
                .with_webview_configuration(configuration)
        })
        .build()?;
    if let Some(panel) = panel(app) {
        // Otherwise macOS zooms and fades the whole panel by itself for a quarter of a second each time it comes, goes or
        // gives the keyboard back, on top of the movement that the page draws.
        panel
            .as_panel()
            .setAnimationBehavior(NSWindowAnimationBehavior::None);
        // Until the mouse is over the hollow.
        panel.set_ignores_mouse_events(true);
        state(app).lets_clicks_through = true;
    }
    place(app);
    follow_displays(app);
    #[cfg(debug_assertions)]
    motion::start_if_asked(app);
    Ok(())
}

/// The pages never leave the app.
pub fn is_ours(url: &tauri::Url) -> bool {
    let local = |host: Option<&str>| matches!(host, Some("localhost" | "127.0.0.1"));
    url.scheme() == "tauri"
        || url.as_str() == "about:blank"
        || (cfg!(debug_assertions) && url.scheme() == "http" && local(url.host_str()))
}

fn follow_displays(app: &AppHandle) {
    let app = app.clone();
    let changed = block2::RcBlock::new(move |_| place(&app));
    // SAFETY: the block only touches the app handle, and AppKit posts this notification on the main thread.
    // The observer lives as long as the app, so its token is not needed.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            None,
            &changed,
        );
    }
}

pub fn area(rect: NSRect) -> Area {
    Area {
        x: rect.origin.x,
        y: rect.origin.y,
        w: rect.size.width,
        h: rect.size.height,
    }
}

fn number_of(screen: &NSScreen) -> u32 {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"));
    number
        .and_then(|n| n.downcast::<NSNumber>().ok())
        .map_or(0, |n| n.as_u32())
}

/// Primary display first, as AppKit lists them.
pub fn displays(main: MainThreadMarker) -> Vec<Display> {
    let active = NSScreen::mainScreen(main).map(|s| number_of(&s));
    let part = |rect: NSRect| Some(area(rect)).filter(|a| a.w > 0.0 && a.h > 0.0);
    NSScreen::screens(main)
        .iter()
        .map(|screen| {
            let id = number_of(&screen);
            Display {
                id,
                frame: area(screen.frame()),
                scale: screen.backingScaleFactor(),
                inset_top: screen.safeAreaInsets().top,
                beside_left: part(screen.auxiliaryTopLeftArea()),
                beside_right: part(screen.auxiliaryTopRightArea()),
                has_keyboard: active == Some(id),
            }
        })
        .collect()
}

/// Stays on one display while it is open, and otherwise picks the one where the person is working.
pub fn current_display(app: &AppHandle) -> Option<Display> {
    let displays = displays(MainThreadMarker::new()?);
    let state = state(app);
    let stay = state.display.filter(|_| state.shown);
    displays
        .iter()
        .find(|d| Some(d.id) == stay)
        .or_else(|| geometry::choose(&displays))
        .copied()
}

pub fn notch(app: &AppHandle) -> Option<Notch> {
    let notch = current_display(app).and_then(|d| d.notch());
    state(app).told = notch;
    notch
}

/// Puts the panel where it belongs. Its size only depends on the display, so nothing moves while it is on screen.
fn place(app: &AppHandle) {
    let (Some(panel), Some(display)) = (panel(app), current_display(app)) else {
        return;
    };
    let notch = display.notch();
    let news = {
        let mut state = state(app);
        state.display = Some(display.id);
        let news = state.told != notch;
        state.told = notch;
        news
    };
    if let Some(at) = display.hang(geometry::PANEL.0, geometry::PANEL.1) {
        let frame = NSRect::new(NSPoint::new(at.x, at.y), NSSize::new(at.w, at.h));
        if panel.as_panel().frame() != frame {
            panel.as_panel().setFrame_display(frame, true);
        }
    }
    if news && let Some(shell) = app.try_state::<Arc<Shell>>() {
        shell.hub.notch(notch);
    }
}

/// The page says how big the hollow is going to be, once per layout change, and when it has closed. The panel around it
/// keeps its size: only the part that takes the mouse changes.
pub fn resize(app: &AppHandle, width: f64, height: f64) {
    let real = width >= 1.0 && height >= 1.0 && width.is_finite() && height.is_finite();
    let closed = {
        let mut state = state(app);
        state.hollow = real.then_some((width, height));
        state.is_closed()
    };
    follow_mouse(app);
    if closed {
        give_keyboard_back(app);
    }
}

/// The mouse belongs to the panel only where the hollow is. macOS cannot decide that by itself: once a window has been
/// told about mouse events, its clear parts take them too.
fn follow_mouse(app: &AppHandle) {
    let_mouse_in(app, NSEvent::mouseLocation());
}

fn let_mouse_in(app: &AppHandle, mouse: NSPoint) {
    let Some(panel) = panel(app) else { return };
    let mut state = state(app);
    // Whoever holds a button down has started something, here or elsewhere, and finishes it there.
    if NSEvent::pressedMouseButtons() != 0 && !state.stands_aside {
        return;
    }
    let inside = state.shown
        && !state.is_closed()
        && state.hollow.is_some_and(|size| {
            geometry::hollow(&area(panel.as_panel().frame()), size).contains(mouse.x, mouse.y)
        });
    let takes_clicks = inside && !state.stands_aside;
    let turns = std::mem::replace(&mut state.lets_clicks_through, !takes_clicks) == takes_clicks;
    // While Tip clicks under the panel the pointer is his, and tells nothing about the person.
    let is_news = !state.stands_aside && state.pointed_at != inside;
    if is_news {
        state.pointed_at = inside;
    }
    drop(state);
    if turns {
        panel.set_ignores_mouse_events(!takes_clicks);
    }
    if is_news && let Some(shell) = app.try_state::<Arc<Shell>>() {
        shell.hub.hover(inside);
    }
}

/// Looks after the mouse until the panel is hidden.
fn watch_mouse(app: &AppHandle) {
    if std::mem::replace(&mut state(app).watched, true) {
        return;
    }
    let app = app.clone();
    let look = block2::RcBlock::new(move |timer: NonNull<NSTimer>| {
        if is_shown(&app) {
            follow_mouse(&app);
        } else {
            state(&app).watched = false;
            // SAFETY: a timer hands itself to its block.
            unsafe { timer.as_ref() }.invalidate();
        }
    });
    // SAFETY: the block only touches the app handle, and runs on this thread, the main one.
    let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(LOOK, true, &look) };
    timer.setTolerance(LOOK / 4.0);
    // SAFETY: the mode is a constant of the system.
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
}

/// Brings the panel in, from any thread. The page's messages wait until it can draw them.
pub fn open(app: &AppHandle) {
    flight::make_way(app);
    if is_shown(app) {
        return;
    }
    gate(app).close();
    let (panel_app, late_app) = (app.clone(), app.clone());
    let _ = app.run_on_main_thread(move || show(&panel_app));
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PATIENCE).await;
        gate(&late_app).open();
    });
}

pub fn gate(app: &AppHandle) -> &Gate {
    &app.state::<Companion>().inner().gate
}

/// Orders the panel in without touching the keyboard or the frontmost app.
fn show(app: &AppHandle) {
    if std::mem::replace(&mut state(app).shown, true) {
        return;
    }
    // Choose the display again each time the hollow opens.
    state(app).display = None;
    place(app);
    if let Some(panel) = panel(app) {
        panel.order_front_regardless();
    }
    follow_mouse(app);
    watch_mouse(app);
}

/// Takes the panel out once nothing can be seen in it. Returns false while someone still writes in it.
pub fn hide(app: &AppHandle) -> bool {
    if !state(app).is_closed() && has_keyboard(app) {
        return false;
    }
    state(app).shown = false;
    if let Some(panel) = panel(app) {
        panel.hide();
    }
    follow_mouse(app);
    true
}

pub fn is_shown(app: &AppHandle) -> bool {
    state(app).shown
}

/// Lets the person type or press buttons here. The app they were in stays frontmost.
pub fn take_keyboard(app: &AppHandle) {
    if !is_shown(app) {
        return;
    }
    let Some(panel) = panel(app) else { return };
    panel.make_key_window();
    if let Some(page) = app.get_webview_window(LABEL) {
        let _ = page.with_webview(|view| {
            // SAFETY: Tauri hands out live pointers to the web view and its window, on the main thread.
            unsafe {
                let (view, window) = (
                    &*view.inner().cast::<NSResponder>(),
                    &*view.ns_window().cast::<NSWindow>(),
                );
                window.makeFirstResponder(Some(view));
            }
        });
    }
}

pub fn has_keyboard(app: &AppHandle) -> bool {
    panel(app).is_some_and(|p| p.as_panel().isKeyWindow())
}

/// Before Tip types, the keyboard must belong to the other app again. The panel stays where it is: ordering it out and in
/// would also do, but then the page is hidden for a moment, and jumps to the end of whatever it was drawing.
pub fn give_keyboard_back(app: &AppHandle) {
    let (Some(panel), Some(main)) = (panel(app), MainThreadMarker::new()) else {
        return;
    };
    if !panel.as_panel().isKeyWindow() {
        return;
    }
    let us = NSApplication::sharedApplication(main);
    match us.mainWindow() {
        // The person has our own window in front.
        Some(window) => window.makeKeyWindow(),
        // Also hands over the keyboard when we are not the active app, which is the usual case here.
        None => us.deactivate(),
    }
    if panel.as_panel().isKeyWindow() {
        panel.hide();
        panel.order_front_regardless();
    }
}

/// While Tip works, the panel is on the level of his mitt. `control` knows our windows on that level as ones that let
/// clicks through. Any other window of ours in front of a target makes it send the click to the app alone, which many web
/// pages ignore, and the panel is in front of a large part of the display.
pub fn work_through(app: &AppHandle, works: bool) {
    let Some(panel) = panel(app) else { return };
    let level = if works {
        MITT
    } else {
        PanelLevel::Status.value()
    };
    let window = panel.as_panel();
    if window.level() == level as isize {
        return;
    }
    panel.set_level(level);
    if works && is_shown(app) {
        // Behind everything else on this level, so that the mitt is never hidden.
        window.orderWindow_relativeTo(NSWindowOrderingMode::Below, 0);
    }
}

/// When Tip is about to click something under the panel, or to drag something there, that has to pass through it, wherever
/// the mouse is now. Without targets the hollow takes clicks again.
pub fn let_clicks_through(app: &AppHandle, targets: &[Point]) {
    let (Some(panel), Some(main)) = (panel(app), MainThreadMarker::new()) else {
        return;
    };
    let primary_height = NSScreen::screens(main)
        .firstObject()
        .map_or(0.0, |s| s.frame().size.height);
    let under = is_shown(app)
        && targets
            .iter()
            .any(|at| geometry::covers(&area(panel.as_panel().frame()), primary_height, *at));
    state(app).stands_aside = under;
    follow_mouse(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise Tip's own clicks would count as covered wherever the clear panel is in front.
    #[test]
    fn the_panel_works_on_the_level_that_control_lets_through() {
        let pointer = include_str!("../../control/src/pointer.rs");
        assert!(pointer.contains(&format!("const LEVEL: isize = {MITT};")));
    }

    #[test]
    fn the_panel_only_leaves_once_the_hollow_has_closed() {
        let mut state = State {
            told: Some(Notch {
                width: 185.0,
                height: 32.0,
            }),
            ..State::default()
        };
        assert!(state.is_closed(), "before the page has spoken");
        state.hollow = Some((301.0, 62.0));
        assert!(!state.is_closed());
        state.hollow = Some((185.0, 32.0));
        assert!(state.is_closed());
    }

    #[test]
    fn pages_cannot_leave_the_app() {
        let ours = |url: &str| is_ours(&url.parse().unwrap());
        assert!(ours("tauri://localhost/index.html"));
        for url in [
            "https://example.com",
            "http://localhost.example.com",
            "file:///etc/passwd",
            "data:text/html,hi",
            "javascript:alert(1)",
        ] {
            assert!(!ours(url), "{url}");
        }
    }
}
