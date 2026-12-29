//! A look at the real thing, for developers: `TIPPAMITT_CHECK=1` plays one demo session, prints what AppKit and
//! WebKit report as JSON, and quits. `TIPPAMITT_CHECK=window` also opens the main window for a moment, which takes
//! the focus. Not part of release builds.

use crate::{companion, shell::Shell, window};
use contract::ui::UiCommand;
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSScreen, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSPoint};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tauri_nspanel::ManagerExt;

pub fn start_if_asked(app: &AppHandle) {
    let Ok(kind) = std::env::var("TIPPAMITT_CHECK") else {
        return;
    };
    let app = app.clone();
    if app.state::<Arc<Shell>>().backend.is_demo() {
        thread::spawn(move || {
            let report = look(&app, kind == "window");
            println!(
                "{}",
                serde_json::to_string_pretty(&report).expect("plain data")
            );
            app.exit(0);
        });
    }
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&AppHandle, MainThreadMarker) -> T + Send + 'static,
) -> T {
    let (sender, answer) = mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        drop(sender.send(work(&handle, MainThreadMarker::new().expect("main"))))
    })
    .expect("the app runs");
    answer.recv().expect("the app runs")
}

fn ask_page(app: &AppHandle, label: &str, script: &str) -> Value {
    let (sender, answer) = mpsc::channel();
    let Some(page) = app.get_webview_window(label) else {
        return json!("no window");
    };
    let _ = page.eval_with_callback(script, move |text| drop(sender.send(text)));
    answer
        .recv_timeout(Duration::from_secs(3))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

/// Whether the page was already visible when it heard that the hollow opens, how many frames that took, and what the
/// content policy kept out since.
const WATCH_OPENING: &str = "(() => { const o = (window.opening = { hidden: null, frames: 0, sizes: [], blocked: [] }); addEventListener('securitypolicyviolation', (e) => o.blocked.push(`${e.violatedDirective} ${e.blockedURI}`)); const view = document.querySelector('[data-view]'); if (!view) return 0; new MutationObserver((all) => { for (const m of all) { if (m.attributeName === 'data-view' && o.hidden === null) o.hidden = document.hidden; if (m.attributeName === 'd') o.frames++; } }).observe(view, { attributes: true, subtree: true, attributeFilter: ['data-view', 'd'] }); addEventListener('resize', () => o.sizes.push([innerWidth, innerHeight])); return 1; })()";

const COUNT_FRAMES: &str = "window.frames120 = null; (() => { const t = []; const f = (n) => { t.push(n); if (n - t[0] < 1000) requestAnimationFrame(f); else window.frames120 = Math.round((t.length - 1) * 1000 / (n - t[0])); }; requestAnimationFrame(f); })(); 0";

fn panel(app: &AppHandle) -> Value {
    on_main(app, |app, main| {
        let Ok(panel) = app.get_webview_panel(companion::LABEL) else {
            return json!("no panel");
        };
        let panel = panel.as_panel();
        let (frame, screens) = (panel.frame(), NSScreen::screens(main));
        json!({
            "visible": panel.isVisible(),
            "has_keyboard": panel.isKeyWindow(),
            "frame": [frame.origin.x, frame.origin.y, frame.size.width, frame.size.height],
            "level": panel.level(),
            "style": panel.styleMask().0,
            "spaces": panel.collectionBehavior().0,
            "screens": screens.iter().map(|s| { let f = s.frame(); json!([f.origin.x, f.origin.y, f.size.width, f.size.height, s.safeAreaInsets().top, s.maximumFramesPerSecond()]) }).collect::<Vec<_>>(),
            "app_active": NSApplication::sharedApplication(main).isActive(),
            "policy": NSApplication::sharedApplication(main).activationPolicy().0,
        })
    })
}

/// A mouse click in the middle of our own panel, handed to AppKit inside this process only.
fn click(app: &AppHandle, main: MainThreadMarker) {
    let Ok(panel) = app.get_webview_panel(companion::LABEL) else {
        return;
    };
    let (panel, size) = (panel.as_panel(), panel.as_panel().frame().size);
    for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        let at = NSPoint::new(size.width / 2.0, size.height / 2.0);
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, at, NSEventModifierFlags::empty(), 0.0, panel.windowNumber(), None, 0, 1, 1.0,
        );
        if let Some(event) = event {
            NSApplication::sharedApplication(main).sendEvent(&event);
        }
    }
}

fn look(app: &AppHandle, with_window: bool) -> Value {
    let us = std::process::id() as i32;
    let (watching, stolen) = (
        Arc::new(AtomicBool::new(true)),
        Arc::new(AtomicBool::new(false)),
    );
    let watcher = thread::spawn({
        let (watching, stolen) = (watching.clone(), stolen.clone());
        move || {
            while watching.load(Ordering::Relaxed) {
                if NSWorkspace::sharedWorkspace()
                    .frontmostApplication()
                    .is_some_and(|a| a.processIdentifier() == us)
                {
                    stolen.store(true, Ordering::Relaxed);
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
    });
    let pause = |ms| thread::sleep(Duration::from_millis(ms));
    let shell = app.state::<Arc<Shell>>().inner().clone();

    pause(1_500);
    let resting = panel(app);
    let notch = on_main(app, |app, _| companion::notch(app));
    ask_page(app, companion::LABEL, WATCH_OPENING);
    shell.command(UiCommand::StartListening);
    pause(700);
    let opening = ask_page(app, companion::LABEL, "window.opening ?? null");
    ask_page(app, companion::LABEL, COUNT_FRAMES);
    pause(1_300);
    let listening = panel(app);
    let page = ask_page(
        app,
        companion::LABEL,
        "({ frames: window.frames120, visible: document.visibilityState, size: [innerWidth, innerHeight], phase: document.body.dataset.phase ?? document.querySelector('[data-view]')?.dataset.view, tip: [...document.querySelectorAll('canvas')].some((c) => !c.hidden) ? '3D' : 'still pictures', blocked: window.opening?.blocked, text: document.body.innerText.slice(0, 200), inline: (() => { try { return eval('1') } catch (e) { return e.name } })() })",
    );
    on_main(app, |app, _| companion::take_keyboard(app));
    pause(200);
    let typing = panel(app);
    let typing_in = ask_page(
        app,
        companion::LABEL,
        "[document.hasFocus(), document.activeElement?.tagName ?? null]",
    );
    on_main(app, |app, _| companion::give_keyboard_back(app));
    pause(200);
    let after_typing = panel(app);
    on_main(app, click);
    pause(300);
    let clicked = panel(app);
    on_main(app, |app, _| companion::give_keyboard_back(app));
    shell.command(UiCommand::Stop);
    pause(1_800);
    let stopped = panel(app);
    watching.store(false, Ordering::Relaxed);
    let _ = watcher.join();

    let mut report = json!({
        "notch": notch, "resting": resting, "listening": listening, "opening": opening, "page": page, "typing": typing, "typing_in": typing_in, "after_typing": after_typing, "clicked": clicked,
        "stopped": stopped, "took_focus": stolen.load(Ordering::Relaxed),
    });
    if with_window {
        window::open(app, Some(crate::types::Page::Settings));
        pause(1_800);
        let open = ask_page(
            app,
            window::LABEL,
            "({ title: document.title, hash: location.hash, size: [innerWidth, innerHeight], tip: [...document.querySelectorAll('canvas')].some((c) => !c.hidden) ? '3D' : 'still pictures', text: document.body.innerText.slice(0, 400) })",
        );
        let while_open = panel(app);
        on_main(app, |app, _| {
            drop(app.get_webview_window(window::LABEL).map(|w| w.close()))
        });
        pause(700);
        report["window"] = json!({ "page": open, "while_open": while_open, "after_close": panel(app), "destroyed": app.get_webview_window(window::LABEL).is_none() });
    }
    report
}
