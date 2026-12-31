//! The main window: made when it is wanted, destroyed when it is closed. The app is only in the Dock meanwhile.

use crate::{companion::is_ours, shell::Shell, types::Page, webkit};
use objc2_app_kit::{
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationOptions,
    NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSArray};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    time::Duration,
};
use tauri::{
    ActivationPolicy, AppHandle, LogicalPosition, Manager, TitleBarStyle, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, webview::PageLoadEvent, window::Color,
};

pub const LABEL: &str = "main";

const FOG: Color = Color(0xDC, 0xE5, 0xEF, 0xFF);
const DUSK: Color = Color(0x27, 0x32, 0x4E, 0xFF);

/// The app the person was in when they opened the window.
static BEFORE: AtomicI32 = AtomicI32::new(0);

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some()
}

/// May be called from any thread. Opens the page, or brings the open window to that page. Without a page somebody has opened
/// Tippamitt itself.
pub fn open(app: &AppHandle, page: Option<Page>) {
    if page.is_none()
        && let Some(shell) = app.try_state::<Arc<Shell>>()
    {
        shell.get_ready();
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            if let Some(page) = page {
                handle.state::<Arc<Shell>>().hub.page(page);
            }
            reveal(&window);
        } else if let Err(e) = build(&handle, page) {
            tracing::error!("cannot open the main window: {e}");
            let _ = handle.set_activation_policy(ActivationPolicy::Accessory);
        }
    });
}

/// Says which language to begin in, so that nothing flashes in English until the page has read the settings.
pub fn address(file: &str, page: Option<Page>) -> String {
    let language = contract::words::now().code();
    let page = page.map(|p| format!("#{}", p.name())).unwrap_or_default();
    format!("{file}?lang={language}{page}")
}

fn build(app: &AppHandle, page: Option<Page>) -> tauri::Result<()> {
    let main = MainThreadMarker::new().expect("on the main thread");
    if let Some(front) = NSWorkspace::sharedWorkspace().frontmostApplication() {
        BEFORE.store(front.processIdentifier(), Ordering::Relaxed);
    }
    app.set_activation_policy(ActivationPolicy::Regular)?;

    let path = address("index.html", page);
    // A page that loads again must not bring back a window that was put away.
    let is_shown = AtomicBool::new(false);
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(path.into()))
        .title("Tippamitt")
        .inner_size(1080.0, 720.0)
        .min_inner_size(860.0, 600.0)
        .center()
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(LogicalPosition::new(20.0, 24.0))
        // Hidden until the page has drawn, over the right colour, so that it never flashes white.
        .visible(false)
        .background_color(if is_dark(main) { DUSK } else { FOG })
        .allow_link_preview(false)
        .on_navigation(is_ours)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .initialization_script(webkit::QUIET_CONTEXT_MENU)
        .with_webview_configuration(webkit::configuration(main))
        .on_page_load(move |window, load| {
            if load.event() == PageLoadEvent::Finished && !is_shown.swap(true, Ordering::Relaxed) {
                reveal(&window);
            }
        })
        .build()?;

    // A page that never finishes loading must not leave the person with nothing.
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let late = window.clone();
        let _ = window.run_on_main_thread(move || {
            if !late.is_visible().unwrap_or(true) {
                reveal(&late);
            }
        });
    });
    Ok(())
}

fn reveal(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Back to the menu bar, and the person back to where they were.
pub fn closed(app: &AppHandle) {
    let _ = app.set_activation_policy(ActivationPolicy::Accessory);
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let before = NSRunningApplication::runningApplicationWithProcessIdentifier(
        BEFORE.swap(0, Ordering::Relaxed),
    );
    if let Some(before) = before.filter(|_| NSApplication::sharedApplication(main).isActive()) {
        before.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

fn is_dark(main: MainThreadMarker) -> bool {
    // SAFETY: both names are constants that AppKit always exports.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let look = NSApplication::sharedApplication(main).effectiveAppearance();
    look.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]))
        .is_some_and(|name| &*name == dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_opened_in_the_language_of_the_person() {
        assert_eq!(address("companion.html", None), "companion.html?lang=en");
        assert_eq!(
            address("index.html", Some(Page::Memory)),
            "index.html?lang=en#memory"
        );
    }
}
