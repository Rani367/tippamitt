//! Tippamitt's native shell. It opens windows, watches the shortcut, stores small files and carries messages
//! between the web pages and the [`backend::Backend`]. It holds no agent logic.

pub mod agent;
pub mod backend;
#[cfg(debug_assertions)]
mod check;
mod children;
mod clashes;
mod commands;
mod companion;
mod demo;
mod dialogs;
mod flight;
mod gate;
mod geometry;
mod history;
pub mod hub;
mod login;
mod menus;
pub mod network;
mod pointer;
mod progress;
pub mod settings;
mod shell;
mod shortcut;
pub mod sounds;
mod store;
mod system;
pub mod talk;
mod taps;
pub mod types;
mod uninstall;
mod webkit;
mod window;

use contract::ui::UiCommand;
use objc2_foundation::MainThreadMarker;
use shell::Shell;
use std::{path::PathBuf, process::ExitCode, sync::Arc};
use tauri::{ActivationPolicy, Manager, RunEvent, WindowEvent, webview::PageLoadEvent};

pub fn run() -> ExitCode {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(std::io::stderr)
        .init();

    let main = MainThreadMarker::new().expect("the app starts on the main thread");
    let backend = match backend::select(std::env::var("TIPPAMITT_DEMO").ok().as_deref(), main) {
        Ok(backend) => backend,
        Err(reason) => {
            eprintln!("tippamitt: {reason}");
            dialogs::explain_without_terminal("Tippamitt cannot start yet", &reason.to_string());
            return ExitCode::from(2);
        }
    };

    let app = tauri::Builder::default()
        // Otherwise the request to come to the front waits until the hollow first opens, and is granted then.
        .activate_ignoring_other_apps(false)
        // First, so that a second copy leaves before it does anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            window::open(app, None)
        }))
        .plugin(tauri_nspanel::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .menu(menus::app_menu)
        .on_menu_event(|app, event| menus::chosen(app, event.id().as_ref()))
        .invoke_handler(commands::handler())
        .on_page_load(|webview, load| {
            // A page that loads again starts with new subscriptions.
            if load.event() == PageLoadEvent::Started {
                forget(webview.app_handle(), webview.label());
            }
        })
        .on_web_content_process_terminate(|webview| {
            if !comes_back(webview.label()) {
                flight::follow(webview.app_handle(), flight::State::Over);
            } else if let Err(e) = webview.reload() {
                tracing::warn!("the page did not come back: {e}");
            }
        })
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Destroyed) {
                let app = window.app_handle();
                forget(app, window.label());
                if window.label() == window::LABEL {
                    window::closed(app);
                    app.state::<Arc<Shell>>().say_where();
                }
            }
        })
        .setup(move |app| {
            companion::prepare(app.handle());
            flight::manage(app.handle());
            let shell = Shell::start(
                app.handle(),
                backend.clone(),
                data_dir(app, backend.is_demo())?,
            )?;
            companion::build(app.handle())?;
            shell.hub.notch(companion::notch(app.handle()));
            // After a login nobody has asked for Tip yet, and the Mac has better uses for its memory.
            if login::is_opened_by_hand() {
                shell.get_ready();
            }
            // Everything is on screen or hidden by now, so this cannot take the keyboard from anyone.
            app.set_activation_policy(ActivationPolicy::Accessory);
            if !shell.settings().onboarded {
                control::warm_up_text_recognition();
                window::open(app.handle(), None);
            }
            #[cfg(debug_assertions)]
            check::start_if_asked(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!());
    let mut app = match app {
        Ok(app) => app,
        Err(e) => {
            eprintln!("tippamitt: {e}");
            return ExitCode::FAILURE;
        }
    };

    // A process that may not become active cannot steal focus while it starts.
    app.set_activation_policy(ActivationPolicy::Prohibited);
    app.run(|app, event| match event {
        // Closing the last window is not quitting. `code` is set when we quit on purpose.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Reopen { .. } => window::open(app, None),
        RunEvent::Exit => {
            if let Some(shell) = app.try_state::<Arc<Shell>>() {
                flight::quit(app);
                shell.shut_down();
            }
        }
        _ => {}
    });
    ExitCode::SUCCESS
}

/// macOS has ended the process of a page, for example because memory is short. The page loads again and hears from the hub
/// where things stand. Only a flight that broke off is over.
fn comes_back(label: &str) -> bool {
    label != flight::LABEL
}

/// A page is gone or starts over, and with it whatever it had asked for. On the main thread.
fn forget(app: &tauri::AppHandle, label: &str) {
    let shell = app.state::<Arc<Shell>>();
    shell.hub.forget(label);
    // Only the tour asks for practice. Without this, a closed window would leave the shortcut without effect.
    if label == window::LABEL {
        flight::end(app);
        shell.command(UiCommand::Practice { on: false });
        shell.backend.moment(sounds::Moment::Over);
    }
}

/// `~/Library/Application Support/app.tippamitt.mac`. A demo keeps its files apart from real ones.
fn data_dir(app: &tauri::App, demo: bool) -> tauri::Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("TIPPAMITT_DATA_DIR") {
        return Ok(dir.into());
    }
    let dir = app.path().app_data_dir()?;
    Ok(if demo { dir.join("demo") } else { dir })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_macos_has_ended_comes_back_but_a_flight_does_not() {
        assert!(comes_back(companion::LABEL) && comes_back(window::LABEL));
        assert!(!comes_back(flight::LABEL));
    }
}
