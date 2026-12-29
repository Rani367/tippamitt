//! Native questions. They hang from the main window as sheets, so the rest of the app keeps running.

use crate::types::Fault;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSApplicationActivationPolicy,
    NSModalResponse, NSModalResponseOK, NSOpenPanel, NSWindow,
};
use objc2_foundation::{MainThreadMarker, NSString};
use std::{io::IsTerminal, path::PathBuf, sync::Mutex};
use tauri::WebviewWindow;
use tokio::sync::oneshot;

/// Runs `ask` on the main thread with the native window, and waits for the answer without blocking anything.
async fn on_sheet<T: Send + 'static>(
    window: &WebviewWindow,
    ask: impl FnOnce(MainThreadMarker, &NSWindow, oneshot::Sender<T>) + Send + 'static,
) -> Result<T, Fault> {
    let (sender, answer) = oneshot::channel();
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            let main = MainThreadMarker::new().expect("on the main thread");
            if let Ok(window) = owner.ns_window() {
                // SAFETY: Tauri returns the live NSWindow, and we are on the main thread.
                ask(main, unsafe { &*window.cast::<NSWindow>() }, sender);
            }
        })
        .map_err(closed)?;
    answer.await.map_err(closed)
}

fn closed(_: impl std::error::Error) -> Fault {
    Fault::new("The window was closed before you answered. Nothing was changed.")
}

/// AppKit may call a handler more than once in theory. Only the first answer counts.
fn once<T: 'static>(sender: oneshot::Sender<T>) -> impl Fn(T) {
    let sender = Mutex::new(Some(sender));
    move |value| {
        if let Some(sender) = sender.lock().ok().and_then(|mut s| s.take()) {
            let _ = sender.send(value);
        }
    }
}

fn alert(main: MainThreadMarker, title: &str, text: &str) -> Retained<NSAlert> {
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    alert
}

/// True only if the person pressed the button called `act`. Return and Esc both choose `keep`.
pub async fn confirm(
    window: &WebviewWindow,
    title: &str,
    text: &str,
    act: &str,
    keep: &str,
) -> Result<bool, Fault> {
    let [title, text, act, keep] = [title, text, act, keep].map(str::to_owned);
    on_sheet(window, move |main, window, sender| {
        let alert = alert(main, &title, &text);
        alert.setAlertStyle(NSAlertStyle::Critical);
        alert
            .addButtonWithTitle(&NSString::from_str(&keep))
            .setKeyEquivalent(&NSString::from_str("\r"));
        let danger = alert.addButtonWithTitle(&NSString::from_str(&act));
        danger.setHasDestructiveAction(true);
        danger.setKeyEquivalent(&NSString::from_str(""));
        let answer = once(sender);
        let handler = RcBlock::new(move |response: NSModalResponse| {
            answer(response == NSAlertFirstButtonReturn + 1)
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
    })
    .await
}

/// `None` if the person cancels.
pub async fn pick_model_file(window: &WebviewWindow) -> Result<Option<PathBuf>, Fault> {
    on_sheet(window, |main, window, sender| {
        let panel = NSOpenPanel::openPanel(main);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(&NSString::from_str(
            "Choose a model file (GGUF) or a folder with a model.",
        )));
        panel.setPrompt(Some(&NSString::from_str("Add")));
        let (answer, chosen) = (once(sender), panel.clone());
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let url = (response == NSModalResponseOK)
                .then(|| chosen.URLs().firstObject())
                .flatten();
            answer(
                url.and_then(|u| u.path())
                    .map(|p| PathBuf::from(p.to_string())),
            );
        });
        panel.beginSheetModalForWindow_completionHandler(window, &handler);
    })
    .await
}

/// For someone who opened the app from the Finder and would otherwise see nothing happen.
pub fn explain_without_terminal(title: &str, text: &str) {
    let Some(main) = MainThreadMarker::new().filter(|_| !std::io::stderr().is_terminal()) else {
        return;
    };
    // Only a double-click from the Finder starts the app from inside its bundle.
    if crate::uninstall::bundle().is_none() {
        return;
    }
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.activate();
    alert(main, title, text).runModal();
}
