//! The menu bar item with Tip's four poses, and the ordinary app menu while the main window is open.

use crate::{shell::Shell, shortcut, types::Page, window};
use contract::{
    say,
    ui::{Phase, UiCommand, Wait},
};
use policy::shorten;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{
    AppHandle, Manager, Wry,
    image::Image,
    menu::{AboutMetadataBuilder, Menu, MenuBuilder, MenuItem, MenuItemBuilder, SubmenuBuilder},
    tray::{TrayIcon, TrayIconBuilder},
};
use tauri_plugin_global_shortcut::Shortcut;

const POSE_PIXELS: u32 = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Perched,
    Listening,
    Gliding,
    MittsUp,
}

impl Pose {
    fn of(phase: Phase) -> Pose {
        match phase {
            Phase::Resting | Phase::Done => Pose::Perched,
            Phase::Listening => Pose::Listening,
            Phase::Thinking | Phase::Driving => Pose::Gliding,
            Phase::Asking | Phase::Yielded | Phase::Stuck => Pose::MittsUp,
        }
    }

    /// Drawn from the SVG files by the build script.
    fn pixels(self) -> &'static [u8] {
        match self {
            Pose::Perched => include_bytes!(concat!(env!("OUT_DIR"), "/perched.rgba")),
            Pose::Listening => include_bytes!(concat!(env!("OUT_DIR"), "/listening.rgba")),
            Pose::Gliding => include_bytes!(concat!(env!("OUT_DIR"), "/gliding.rgba")),
            Pose::MittsUp => include_bytes!(concat!(env!("OUT_DIR"), "/mitts-up.rgba")),
        }
    }

    fn image(self) -> Image<'static> {
        Image::new(self.pixels(), POSE_PIXELS, POSE_PIXELS)
    }
}

/// Followed by the id of what is waited for.
const STOP_WAITING: &str = "stop-waiting:";
/// The lines for what Tip waits for come below the status, "Talk" and "Stop".
const WAITS_AT: usize = 3;
/// A menu should not be wider than this.
const LONGEST: usize = 70;

/// What the item itself says, whatever the picture is.
fn status(phase: Phase, hears_name: bool) -> String {
    if hears_name && phase == Phase::Resting {
        say!("Tip is listening for its name")
    } else {
        words(phase).to_owned()
    }
}

/// The picture is never the only signal.
fn words(phase: Phase) -> &'static str {
    match phase {
        Phase::Resting => "Tip is resting",
        Phase::Listening => "Tip is listening",
        Phase::Thinking => "Tip is thinking",
        Phase::Driving => "Tip is using your Mac",
        Phase::Asking => "Tip needs your answer",
        Phase::Yielded => "Tip let go, you have the mouse",
        Phase::Done => "Tip is done",
        Phase::Stuck => "Tip is stuck",
    }
}

pub struct MenuBar {
    icon: TrayIcon<Wry>,
    menu: Menu<Wry>,
    status: MenuItem<Wry>,
    talk: MenuItem<Wry>,
    stop: MenuItem<Wry>,
    line: Mutex<Line>,
    /// Two for each thing that Tip waits for: what it is, and "Stop waiting".
    waits: Mutex<Vec<MenuItem<Wry>>>,
}

#[derive(Clone, Default)]
struct Line {
    phase: Phase,
    /// In symbols.
    shortcut: String,
    /// The microphone is open for Tip's name and nothing else.
    hears_name: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MenuBar {
    pub fn build(app: &AppHandle) -> tauri::Result<Self> {
        let item = |id: &str, text: &str| MenuItemBuilder::with_id(id, text).build(app);
        let status = MenuItemBuilder::with_id("status", words(Phase::Resting))
            .enabled(false)
            .build(app)?;
        let talk = item("talk", "Talk to Tip")?;
        let stop = MenuItemBuilder::with_id("stop", "Stop")
            .enabled(false)
            .build(app)?;
        let menu = MenuBuilder::new(app)
            .items(&[&status, &talk, &stop])
            .separator()
            .items(&[
                &item("activity", "Activity")?,
                &item("apps", "Apps")?,
                &item("settings", "Settings…")?,
            ])
            .separator()
            .item(&item("quit", "Quit Tippamitt")?)
            .build()?;
        let icon = TrayIconBuilder::with_id("tip")
            .icon_templated(Pose::Perched.image())
            .tooltip(words(Phase::Resting))
            .menu(&menu)
            .show_menu_on_left_click(true)
            .build(app)?;
        Ok(Self {
            icon,
            menu,
            status,
            talk,
            stop,
            line: Mutex::default(),
            waits: Mutex::default(),
        })
    }

    /// One line for each thing that Tip waits for, and a way to give it up. On the main thread.
    pub fn show_waits(&self, waits: &[Wait]) -> tauri::Result<()> {
        let mut shown = lock(&self.waits);
        for old in shown.drain(..) {
            self.menu.remove(&old)?;
        }
        for (id, text, enabled) in wait_lines(waits) {
            let item = MenuItemBuilder::with_id(id, text)
                .enabled(enabled)
                .build(self.icon.app_handle())?;
            self.menu.insert(&item, WAITS_AT + shown.len())?;
            shown.push(item);
        }
        Ok(())
    }

    pub fn show_name_watch(&self, on: bool) -> tauri::Result<()> {
        lock(&self.line).hears_name = on;
        self.write_status()
    }

    fn write_status(&self) -> tauri::Result<()> {
        let line = lock(&self.line).clone();
        let status = status(line.phase, line.hears_name);
        self.icon.set_tooltip(Some(&status))?;
        self.status.set_text(&status)
    }

    pub fn show_phase(&self, phase: Phase) -> tauri::Result<()> {
        let before = std::mem::replace(&mut lock(&self.line).phase, phase);
        if Pose::of(before) != Pose::of(phase) {
            self.icon
                .set_icon_templated(Some(Pose::of(phase).image()))?;
        }
        self.write_status()?;
        self.stop
            .set_enabled(!matches!(phase, Phase::Resting | Phase::Done))?;
        self.write_talk_line()
    }

    /// `None` when the shortcut could not be set up.
    pub fn show_shortcut(&self, shortcut: Option<&Shortcut>) -> tauri::Result<()> {
        lock(&self.line).shortcut = shortcut.map(shortcut::symbols).unwrap_or_default();
        self.write_talk_line()
    }

    /// The shortcut is plain text, because a real menu key would fire a second time while the menu is open.
    fn write_talk_line(&self) -> tauri::Result<()> {
        let line = lock(&self.line).clone();
        self.talk.set_text(talk_line(line.phase, &line.shortcut))
    }
}

/// Id, text, and whether it can be chosen.
fn wait_lines(waits: &[Wait]) -> Vec<(String, String, bool)> {
    let lines = |wait: &Wait| {
        [
            (
                format!("wait:{}", wait.id),
                shorten(&wait.words, LONGEST),
                false,
            ),
            (
                format!("{STOP_WAITING}{}", wait.id),
                say!("Stop waiting"),
                true,
            ),
        ]
    };
    waits.iter().flat_map(lines).collect()
}

fn talk_line(phase: Phase, shortcut: &str) -> String {
    let action = if phase == Phase::Listening {
        "Send what I said"
    } else {
        "Talk to Tip"
    };
    if shortcut.is_empty() {
        action.to_owned()
    } else {
        format!("{action} ({shortcut})")
    }
}

pub fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let about = AboutMetadataBuilder::new()
        .name(Some("Tippamitt"))
        .comments(Some("Everything stays on this Mac."))
        .build();
    let settings = MenuItemBuilder::with_id("settings", "Settings…")
        .accelerator("Cmd+,")
        .build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit Tippamitt")
        .accelerator("Cmd+Q")
        .build(app)?;
    let tippamitt = SubmenuBuilder::new(app, "Tippamitt")
        .about(Some(about))
        .separator()
        .item(&settings)
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&quit)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .close_window()
        .build()?;
    MenuBuilder::new(app)
        .items(&[&tippamitt, &edit, &window])
        .build()
}

/// Both menus end up here.
pub fn chosen(app: &AppHandle, id: &str) {
    let shell = app.state::<Arc<Shell>>();
    match id {
        "talk" => shell.talk_from_menu(),
        "stop" => shell.command(UiCommand::Stop),
        "activity" => window::open(app, Some(Page::Activity)),
        "apps" => window::open(app, Some(Page::Apps)),
        "settings" => window::open(app, Some(Page::Settings)),
        "quit" => app.exit(0),
        other => {
            if let Some(wait) = other.strip_prefix(STOP_WAITING) {
                shell.command(UiCommand::StopWaiting { id: wait.into() });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_poses_are_drawn_and_differ() {
        let poses = [Pose::Perched, Pose::Listening, Pose::Gliding, Pose::MittsUp];
        for (i, pose) in poses.iter().enumerate() {
            let pixels = pose.pixels();
            assert_eq!(pixels.len(), (POSE_PIXELS * POSE_PIXELS * 4) as usize);
            let ink = pixels.chunks(4).filter(|p| p[3] > 127).count();
            assert!((300..1_100).contains(&ink), "{pose:?} covers {ink} pixels");
            assert!(
                pixels
                    .chunks(4)
                    .filter(|p| p[3] > 0)
                    .all(|p| p[..3] == [0, 0, 0]),
                "a template picture is black"
            );
            assert!(poses[..i].iter().all(|other| other.pixels() != pixels));
        }
    }

    #[test]
    fn the_menu_line_names_the_action_and_the_shortcut() {
        assert_eq!(
            talk_line(Phase::Resting, "⌃⌥Space"),
            "Talk to Tip (⌃⌥Space)"
        );
        assert_eq!(talk_line(Phase::Listening, ""), "Send what I said");
    }

    #[test]
    fn each_thing_that_is_waited_for_has_its_line_and_its_way_out() {
        let wait = |id: &str, words: &str| Wait {
            id: id.into(),
            words: words.into(),
        };
        let long = "I’ll tell you when “".to_owned() + &"very ".repeat(40) + "long” appears";
        let lines = wait_lines(&[
            wait("w1", "I’ll click “Join” when it appears in Zoom"),
            wait("w2", &long),
        ]);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].1, "I’ll click “Join” when it appears in Zoom");
        assert_eq!(
            lines[1],
            ("stop-waiting:w1".into(), "Stop waiting".into(), true)
        );
        assert!(lines[2].1.chars().count() <= LONGEST + 1 && !lines[2].2);
        assert!(wait_lines(&[]).is_empty());
    }

    #[test]
    fn an_open_microphone_is_never_called_rest() {
        assert_eq!(status(Phase::Resting, false), "Tip is resting");
        assert_eq!(
            status(Phase::Resting, true),
            "Tip is listening for its name"
        );
        assert_eq!(status(Phase::Driving, true), "Tip is using your Mac");
    }

    #[test]
    fn waiting_for_the_person_never_looks_like_resting() {
        for phase in [Phase::Asking, Phase::Stuck, Phase::Yielded] {
            assert_ne!(Pose::of(phase), Pose::of(Phase::Resting));
        }
    }
}
