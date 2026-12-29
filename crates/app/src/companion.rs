//! The hollow: a panel that hangs from the notch, takes the keyboard only when asked, and never activates the app.
//! Everything here runs on the main thread, except where it says otherwise.

use crate::{
    gate::Gate,
    geometry::{self, Area, Display},
    shell::Shell,
    types::Notch,
    webkit,
};
use contract::Point;
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSResponder, NSScreen, NSWindow,
};
use objc2_foundation::{
    MainThreadMarker, NSNotificationCenter, NSNumber, NSPoint, NSRect, NSSize, ns_string,
};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewUrl, utils::config::BackgroundThrottlingPolicy};
use tauri_nspanel::{
    CollectionBehavior, ManagerExt, PanelBuilder, PanelHandle, PanelLevel, StyleMask,
};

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
    /// What the page asked for last.
    size: Option<(f64, f64)>,
    display: Option<u32>,
    shown: bool,
    told: Option<Notch>,
    lets_clicks_through: bool,
}

#[derive(Default)]
struct Companion {
    state: Mutex<State>,
    gate: Gate,
}

/// How long the page's messages wait for it to become visible. Measured on an M5: 10 to 70 ms.
const PATIENCE: Duration = Duration::from_millis(150);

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
    follow_displays(app);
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

fn area(rect: NSRect) -> Area {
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
fn displays(main: MainThreadMarker) -> Vec<Display> {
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
fn current_display(app: &AppHandle) -> Option<Display> {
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

/// Puts the panel where it belongs, in one step.
fn place(app: &AppHandle) {
    let (Some(panel), Some(display)) = (panel(app), current_display(app)) else {
        return;
    };
    let notch = display.notch();
    let (size, news) = {
        let mut state = state(app);
        state.display = Some(display.id);
        let news = state.told != notch;
        state.told = notch;
        (state.size, news)
    };
    // Before the page has spoken, the hollow is no bigger than the notch.
    let (width, height) =
        size.unwrap_or_else(|| notch.map_or((200.0, 32.0), |n| (n.width, n.height)));
    if let Some(at) = display.hang(width, height) {
        let frame = NSRect::new(NSPoint::new(at.x, at.y), NSSize::new(at.w, at.h));
        if panel.as_panel().frame() != frame {
            panel.as_panel().setFrame_display(frame, true);
        }
    }
    if news && let Some(shell) = app.try_state::<Arc<Shell>>() {
        shell.hub.notch(notch);
    }
}

/// The page asks for this once per layout change. It never brings the panel in, because the page also lays itself
/// out while Tip rests. An empty size takes the panel out.
pub fn resize(app: &AppHandle, width: f64, height: f64) {
    if width >= 1.0 && height >= 1.0 && width.is_finite() && height.is_finite() {
        state(app).size = Some((width, height));
        place(app);
    } else {
        state(app).size = None;
        hide(app);
    }
}

/// Brings the panel in, from any thread. The page's messages wait until it can draw them.
pub fn open(app: &AppHandle) {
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
}

pub fn hide(app: &AppHandle) {
    state(app).shown = false;
    if let Some(panel) = panel(app) {
        panel.hide();
    }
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

/// Before Tip types, the keyboard must belong to the other app again.
/// Ordering the panel out and in within one screen update does that without a flicker.
pub fn give_keyboard_back(app: &AppHandle) {
    if let Some(panel) = panel(app).filter(|p| p.as_panel().isKeyWindow()) {
        panel.hide();
        panel.order_front_regardless();
    }
}

/// When Tip is about to click something under the hollow, or to drag something there, that has to pass through it.
/// Without targets the hollow takes clicks again.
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
    // Left alone unless needed: macOS lets clicks through the clear corners only until this is first set.
    if std::mem::replace(&mut state(app).lets_clicks_through, under) != under {
        panel.set_ignores_mouse_events(under);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
