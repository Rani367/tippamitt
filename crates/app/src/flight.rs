//! The layer on which Tip flies home at the end of the tour: a clear window over the whole display that takes no clicks.
//! It is made at the beginning of the tour, and it goes with the flight, with the tour, and at the latest after [`LONGEST`].
//! Everything here runs on the main thread. What it shows is in `ui/src/flight`.

use crate::{
    companion::{self, is_ours},
    geometry::{self, Display, Way},
    shell::Shell,
    webkit, window,
};
use objc2_app_kit::{NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
use objc2_quartz_core::CATransaction;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tauri::{
    AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    utils::config::BackgroundThrottlingPolicy,
};

pub const LABEL: &str = "flight";

/// The flight takes 4.1 seconds. Whatever has gone wrong, nothing stays in front of the desktop for longer than this.
const LONGEST: Duration = Duration::from_secs(6);
/// Until he has faded out, after somebody has pressed Escape. If the page does not say so, the layer goes even so.
const FADES: Duration = Duration::from_millis(250);
/// The level of the panel at the notch, so that both are over the menu bar.
const LEVEL: isize = 25;

/// `FlightNews` in `ui/src/shared/bridge.ts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum News {
    /// For the layer. The leap is passed on as the tour has told it.
    Off {
        leap: Value,
        way: Way,
    },
    /// For the layer. He fades out where he is.
    Cut,
    /// For the tour, like all that follow. The layer can show him at any moment.
    Ready,
    Seen,
    Over,
}

/// What the layer says of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    Seen,
    Over,
}

#[derive(Debug, Default)]
struct Layer {
    /// The page has loaded everything and can draw at once.
    is_ready: bool,
    /// He is on his way.
    flies: bool,
    /// Counts the layers, so that a late "end" can tell that it is meant for another one.
    number: u64,
}

#[derive(Default)]
struct Flight(Mutex<Layer>);

fn layer(app: &AppHandle) -> MutexGuard<'_, Layer> {
    app.state::<Flight>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Before anything else in this module.
pub fn manage(app: &AppHandle) {
    app.manage(Flight::default());
}

/// Makes the layer, out of sight. Does nothing if there is one.
pub fn prepare(app: &AppHandle) {
    if app.get_webview_window(LABEL).is_some() {
        if layer(app).is_ready {
            app.state::<Arc<Shell>>().hub.flight(&News::Ready);
        }
        return;
    }
    {
        let mut layer = layer(app);
        (layer.is_ready, layer.flies) = (false, false);
        layer.number += 1;
    }
    if let Err(e) = build(app) {
        tracing::warn!("Tip leaves the tour without a flight: {e}");
        end(app);
        app.state::<Arc<Shell>>().hub.flight(&News::Over);
    }
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let main = MainThreadMarker::new().expect("on the main thread");
    let page = WebviewUrl::App(window::address("flight.html", None).into());
    let layer = WebviewWindowBuilder::new(app, LABEL, page)
        .title("Tippamitt")
        .visible(false)
        .focused(false)
        .focusable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .allow_link_preview(false)
        .on_navigation(is_ours)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        // It gets ready while nobody can see it.
        .background_throttling(BackgroundThrottlingPolicy::Disabled)
        .with_webview_configuration(webkit::configuration(main))
        .build()?;
    layer.set_ignore_cursor_events(true)?;
    let layer = native(&layer)?;
    layer.setLevel(LEVEL);
    layer.setAnimationBehavior(NSWindowAnimationBehavior::None);
    layer.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    // Already where he is going to need it, so that nothing has to change its size or its sharpness when he sets off.
    if let Some(display) = companion::current_display(app) {
        cover(layer, &display);
    }
    Ok(())
}

/// Lays it over a display. False if macOS has something else in mind.
fn cover(layer: &NSWindow, Display { frame, .. }: &Display) -> bool {
    let frame = NSRect::new(
        NSPoint::new(frame.x, frame.y),
        NSSize::new(frame.w, frame.h),
    );
    if layer.frame() != frame {
        layer.setFrame_display(frame, true);
    }
    layer.frame() == frame
}

fn native(window: &WebviewWindow) -> tauri::Result<&NSWindow> {
    // SAFETY: Tauri hands out the live window, on the main thread, and it lives at least as long as this borrow of its owner.
    Ok(unsafe { &*window.ns_window()?.cast::<NSWindow>() })
}

/// Where the page of a window lies on the displays.
fn page_of(window: &WebviewWindow) -> tauri::Result<geometry::Area> {
    // SAFETY: as above, and the view belongs to the window.
    let view = unsafe { &*window.ns_view()?.cast::<NSView>() };
    let frame = native(window)?.convertRectToScreen(view.convertRect_toView(view.bounds(), None));
    Ok(companion::area(frame))
}

/// Tip sets off from this window. None if there is no layer that can show him at once, or if he would first have to cross
/// another display: then he leaves the window by himself.
pub fn fly(app: &AppHandle, from: &WebviewWindow, leap: Value) -> Option<Way> {
    let number = {
        let layer = layer(app);
        layer.is_ready.then_some(layer.number)?
    };
    let over = app.get_webview_window(LABEL)?;
    // Where the hollow is going to open in a moment.
    let display = companion::current_display(app)?;
    let way = display.way(page_of(from).ok()?);
    let start = |axis: &str| leap["start"][axis].as_f64();
    let (x, y) = (way.window.x + start("x")?, way.window.y + start("y")?);
    if geometry::is_elsewhere(
        &companion::displays(MainThreadMarker::new()?),
        &display,
        x,
        y,
    ) {
        return None;
    }
    let over = native(&over).ok()?;
    if !cover(over, &display) {
        tracing::warn!("Tip leaves the tour without a flight: his layer does not fit the display");
        return None;
    }
    // Never `show`, which would also take the keyboard.
    over.orderFrontRegardless();
    layer(app).flies = true;
    app.state::<Arc<Shell>>()
        .hub
        .flight(&News::Off { leap, way });
    end_after(app, LONGEST, number);
    Some(way)
}

/// Somebody would rather have him at home at once.
pub fn cut(app: &AppHandle) {
    let number = {
        let mut layer = layer(app);
        layer.flies = false;
        layer.number
    };
    app.state::<Arc<Shell>>().hub.flight(&News::Cut);
    end_after(app, FADES, number);
}

/// The panel at the notch comes in. Whoever has called him before he was home has him there, and there is only one of him.
/// From any thread.
pub fn make_way(app: &AppHandle) {
    if layer(app).flies {
        cut(app);
    }
}

/// The layer tells how it goes.
pub fn follow(app: &AppHandle, state: State) {
    let hub = &app.state::<Arc<Shell>>().hub;
    match state {
        State::Ready => {
            layer(app).is_ready = true;
            hub.flight(&News::Ready);
        }
        State::Seen => hub.flight(&News::Seen),
        State::Over => {
            end(app);
            hub.flight(&News::Over);
        }
    }
}

/// Takes the layer away, whatever it shows, and frees everything that it needed.
pub fn end(app: &AppHandle) {
    {
        let mut layer = layer(app);
        (layer.is_ready, layer.flies) = (false, false);
    }
    if let Some(over) = app.get_webview_window(LABEL) {
        // Out of sight at once. The rest may take a moment.
        if let Ok(over) = native(&over) {
            over.orderOut(None);
        }
        if let Err(e) = over.destroy() {
            tracing::warn!("the layer of the flight stays in memory: {e}");
        }
    }
}

/// The app quits. That may hold up the main thread for some seconds, so nothing can wait for its next turn.
pub fn quit(app: &AppHandle) {
    end(app);
    CATransaction::flush();
}

fn end_after(app: &AppHandle, time: Duration, number: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(time).await;
        let late = app.clone();
        let _ = app.run_on_main_thread(move || {
            if layer(&late).number == number {
                end(&late);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seconds(text: &str, name: &str) -> f64 {
        let from = text.find(&format!("{name} = ")).unwrap() + name.len() + 3;
        let rest = &text[from..];
        rest[..rest.find([',', ';']).unwrap()].parse().unwrap()
    }

    /// The page has to have the time that it needs, and nobody a layer that stays much longer.
    #[test]
    fn the_layer_goes_soon_after_the_flight() {
        let page = include_str!("../../../ui/src/flight/flight.ts");
        let after: f64 = page.split("OVER = LANDS + ").nth(1).unwrap()[..4]
            .parse()
            .unwrap();
        let flight = seconds(page, "OFF") + seconds(page, "FLIGHT") + after;
        let left = LONGEST.as_secs_f64() - flight;
        assert!((1.0..3.0).contains(&left), "{flight} s");
        let fade: u64 = include_str!("../../../ui/src/flight/layer.ts")
            .split("const FADE = ")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .unwrap()
            .parse()
            .unwrap();
        assert!((100..200).contains(&(FADES.as_millis() as u64 - fade)));
    }

    #[test]
    fn the_pages_understand_the_news() {
        let bridge = include_str!("../../../ui/src/shared/bridge.ts");
        let news = |news: &News| serde_json::to_value(news).unwrap();
        for (ours, kind) in [
            (News::Cut, "cut"),
            (News::Ready, "ready"),
            (News::Seen, "seen"),
            (News::Over, "over"),
        ] {
            assert_eq!(news(&ours), json!({ "type": kind }));
            assert!(bridge.contains(&format!("{{ type: \"{kind}\" }}")));
        }
        for (state, name) in [
            (State::Ready, "ready"),
            (State::Seen, "seen"),
            (State::Over, "over"),
        ] {
            assert_eq!(serde_json::from_value::<State>(json!(name)).unwrap(), state);
        }
        assert!(bridge.contains(r#"flightIs(state: "ready" | "seen" | "over")"#));
    }
}
