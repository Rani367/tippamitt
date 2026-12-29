//! The menu bar item with Tip's four poses, and the ordinary app menu while the main window is open.

use crate::{shell::Shell, shortcut, types::Page, window};
use contract::ui::{Phase, UiCommand};
use std::sync::{Arc, Mutex, PoisonError};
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
    status: MenuItem<Wry>,
    talk: MenuItem<Wry>,
    stop: MenuItem<Wry>,
    /// The phase and the shortcut in symbols, which share one menu line.
    line: Mutex<(Phase, String)>,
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
                &item("models", "Models")?,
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
            status,
            talk,
            stop,
            line: Mutex::default(),
        })
    }

    pub fn show_phase(&self, phase: Phase) -> tauri::Result<()> {
        let before = std::mem::replace(
            &mut self.line.lock().unwrap_or_else(PoisonError::into_inner).0,
            phase,
        );
        if Pose::of(before) != Pose::of(phase) {
            self.icon
                .set_icon_templated(Some(Pose::of(phase).image()))?;
        }
        self.icon.set_tooltip(Some(words(phase)))?;
        self.status.set_text(words(phase))?;
        self.stop
            .set_enabled(!matches!(phase, Phase::Resting | Phase::Done))?;
        self.write_talk_line()
    }

    /// `None` when the shortcut could not be set up.
    pub fn show_shortcut(&self, shortcut: Option<&Shortcut>) -> tauri::Result<()> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner).1 =
            shortcut.map(shortcut::symbols).unwrap_or_default();
        self.write_talk_line()
    }

    /// The shortcut is plain text, because a real menu key would fire a second time while the menu is open.
    fn write_talk_line(&self) -> tauri::Result<()> {
        let line = self
            .line
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.talk.set_text(talk_line(line.0, &line.1))
    }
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
        "models" => window::open(app, Some(Page::Models)),
        "settings" => window::open(app, Some(Page::Settings)),
        "quit" => app.exit(0),
        _ => {}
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
    fn waiting_for_the_person_never_looks_like_resting() {
        for phase in [Phase::Asking, Phase::Stuck, Phase::Yielded] {
            assert_ne!(Pose::of(phase), Pose::of(Phase::Resting));
        }
    }
}
