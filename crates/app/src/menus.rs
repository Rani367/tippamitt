//! The menu bar item with Tip's four poses, and the ordinary app menu while the main window is open.

use crate::{shell::Shell, shortcut, types::Page, window};
use contract::{
    say,
    ui::{Phase, UiCommand, Wait},
};
use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use policy::shorten;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{
    AppHandle, Manager, Wry,
    image::Image,
    menu::{
        CheckMenuItem, CheckMenuItemBuilder, Menu, MenuBuilder, MenuItem, MenuItemBuilder,
        SubmenuBuilder,
    },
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
    fn of(phase: Phase, types_only: bool) -> Pose {
        match phase {
            // His mitt is behind his ear only for somebody who speaks.
            Phase::Listening if types_only => Pose::Perched,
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
/// "Stop" and the lines for what Tip waits for come below "Open Tippamitt" and "Ask something".
const WORK_AT: usize = 2;
/// A menu should not be wider than this.
const LONGEST: usize = 70;

/// What VoiceOver and the pointer are told about the item, because the picture is never the only signal.
fn status(phase: Phase, hears_name: bool, types_only: bool) -> String {
    match phase {
        Phase::Resting if types_only => say!("Tip is ready"),
        Phase::Listening if types_only => say!("Tip is reading along"),
        Phase::Resting if hears_name => say!("Tip is listening for its name"),
        Phase::Resting => say!("Tip is resting"),
        Phase::Listening => say!("Tip is listening"),
        Phase::Thinking => say!("Tip is thinking"),
        Phase::Driving => say!("Tip is using your Mac"),
        Phase::Asking => say!("Tip needs your answer"),
        Phase::Yielded => say!("Tip let go, you have the mouse"),
        Phase::Done => say!("Tip is done"),
        Phase::Stuck => say!("Tip is stuck"),
    }
}

pub struct MenuBar {
    icon: TrayIcon<Wry>,
    menu: Menu<Wry>,
    open: MenuItem<Wry>,
    ask: MenuItem<Wry>,
    typing: CheckMenuItem<Wry>,
    settings: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    line: Mutex<Line>,
    /// "Stop" while there is something to stop, and two for each thing that Tip waits for: what it is, and "Stop waiting".
    work: Mutex<Vec<MenuItem<Wry>>>,
}

#[derive(Clone, Default)]
struct Line {
    phase: Phase,
    /// In symbols.
    shortcut: String,
    /// The microphone is open for Tip's name and nothing else.
    hears_name: bool,
    /// The person never speaks.
    types_only: bool,
    waits: Vec<Wait>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MenuBar {
    pub fn build(app: &AppHandle) -> tauri::Result<Self> {
        // The words come with `write_words`.
        let item = |id: &str| MenuItemBuilder::with_id(id, "").build(app);
        let (open, ask) = (item("open")?, item("ask")?);
        let (settings, quit) = (item("settings")?, item("quit")?);
        let typing = CheckMenuItemBuilder::with_id("typing", "").build(app)?;
        let menu = MenuBuilder::new(app)
            .items(&[&open, &ask])
            .separator()
            .items(&[&typing, &settings, &quit])
            .build()?;
        let icon = TrayIconBuilder::with_id("tip")
            .icon_templated(Pose::Perched.image())
            .menu(&menu)
            .show_menu_on_left_click(true)
            .build(app)?;
        let made = Self {
            icon,
            menu,
            open,
            ask,
            typing,
            settings,
            quit,
            line: Mutex::default(),
            work: Mutex::default(),
        };
        made.write_words()?;
        Ok(made)
    }

    /// Everything again, in the language of now. On the main thread, like all that follows.
    pub fn write_words(&self) -> tauri::Result<()> {
        self.open.set_text(say!("Open Tippamitt"))?;
        self.typing.set_text(say!("Type only, microphone off"))?;
        self.settings.set_text(say!("Settings…"))?;
        self.quit.set_text(say!("Quit Tippamitt"))?;
        self.write_ask()?;
        self.write_status()?;
        self.write_work()
    }

    /// One line for each thing that Tip waits for, and a way to give it up.
    pub fn show_waits(&self, waits: &[Wait]) -> tauri::Result<()> {
        lock(&self.line).waits = waits.to_vec();
        self.write_work()
    }

    pub fn show_name_watch(&self, on: bool) -> tauri::Result<()> {
        lock(&self.line).hears_name = on;
        self.write_status()
    }

    /// macOS has set the mark by itself when the item was chosen, and here it follows what is so.
    pub fn show_choice(&self, types_only: bool) -> tauri::Result<()> {
        let line = {
            let mut line = lock(&self.line);
            line.types_only = types_only;
            line.clone()
        };
        self.typing.set_checked(types_only)?;
        self.icon
            .set_icon_templated(Some(Pose::of(line.phase, types_only).image()))?;
        self.write_status()?;
        self.write_ask()
    }

    pub fn show_phase(&self, phase: Phase) -> tauri::Result<()> {
        let (before, types_only) = {
            let mut line = lock(&self.line);
            (std::mem::replace(&mut line.phase, phase), line.types_only)
        };
        let pose = Pose::of(phase, types_only);
        if Pose::of(before, types_only) != pose {
            self.icon.set_icon_templated(Some(pose.image()))?;
        }
        if works(before) != works(phase) {
            self.write_work()?;
        }
        self.write_status()?;
        self.write_ask()
    }

    /// `None` when the shortcut could not be set up.
    pub fn show_shortcut(&self, shortcut: Option<&Shortcut>) -> tauri::Result<()> {
        lock(&self.line).shortcut = shortcut.map(shortcut::symbols).unwrap_or_default();
        self.write_ask()
    }

    fn write_status(&self) -> tauri::Result<()> {
        let line = lock(&self.line).clone();
        self.icon
            .set_tooltip(Some(status(line.phase, line.hears_name, line.types_only)))
    }

    /// The shortcut is plain text, because a real menu key would fire a second time while the menu is open.
    fn write_ask(&self) -> tauri::Result<()> {
        let line = lock(&self.line).clone();
        let speaks = line.phase == Phase::Listening && !line.types_only;
        self.ask.set_text(ask_line(speaks, &line.shortcut))
    }

    fn write_work(&self) -> tauri::Result<()> {
        let line = lock(&self.line).clone();
        let mut shown = lock(&self.work);
        for old in shown.drain(..) {
            self.menu.remove(&old)?;
        }
        for (id, text, enabled) in work_lines(line.phase, &line.waits) {
            let item = MenuItemBuilder::with_id(id, text)
                .enabled(enabled)
                .build(self.icon.app_handle())?;
            self.menu.insert(&item, WORK_AT + shown.len())?;
            shown.push(item);
        }
        Ok(())
    }
}

/// There is something to stop.
fn works(phase: Phase) -> bool {
    !matches!(phase, Phase::Resting | Phase::Done)
}

/// Id, text, and whether it can be chosen.
fn work_lines(phase: Phase, waits: &[Wait]) -> Vec<(String, String, bool)> {
    let stop = works(phase).then(|| ("stop".to_owned(), say!("Stop"), true));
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
    stop.into_iter()
        .chain(waits.iter().flat_map(lines))
        .collect()
}

/// `speaks`: they are in the middle of a sentence.
fn ask_line(speaks: bool, shortcut: &str) -> String {
    let action = if speaks {
        say!("That’s all I wanted to say")
    } else {
        say!("Ask something")
    };
    if shortcut.is_empty() {
        action
    } else {
        format!("{action} ({shortcut})")
    }
}

pub fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let about = MenuItemBuilder::with_id("about", say!("About Tippamitt")).build(app)?;
    let settings = MenuItemBuilder::with_id("settings", say!("Settings…"))
        .accelerator("Cmd+,")
        .build(app)?;
    let quit = MenuItemBuilder::with_id("quit", say!("Quit Tippamitt"))
        .accelerator("Cmd+Q")
        .build(app)?;
    let tippamitt = SubmenuBuilder::new(app, "Tippamitt")
        .item(&about)
        .separator()
        .item(&settings)
        .separator()
        .hide_with_text(say!("Hide Tippamitt"))
        .hide_others_with_text(say!("Hide Others"))
        .show_all_with_text(say!("Show All"))
        .separator()
        .item(&quit)
        .build()?;
    let edit = SubmenuBuilder::new(app, say!("Edit"))
        .undo_with_text(say!("Undo"))
        .redo_with_text(say!("Redo"))
        .separator()
        .cut_with_text(say!("Cut"))
        .copy_with_text(say!("Copy"))
        .paste_with_text(say!("Paste"))
        .select_all_with_text(say!("Select all"))
        .build()?;
    let window = SubmenuBuilder::new(app, say!("Window"))
        .minimize_with_text(say!("Minimise"))
        .maximize_with_text(say!("Zoom"))
        .separator()
        .close_window_with_text(say!("Close window"))
        .build()?;
    MenuBuilder::new(app)
        .items(&[&tippamitt, &edit, &window])
        .build()
}

/// Both menus end up here, on the main thread.
pub fn chosen(app: &AppHandle, id: &str) {
    let shell = app.state::<Arc<Shell>>();
    match id {
        "open" => window::open(app, None),
        "ask" => shell.talk_from_menu(),
        "typing" => shell.switch_typing(),
        "stop" => shell.command(UiCommand::Stop),
        "about" => window::open(app, Some(about_page(NSEvent::modifierFlags_class()))),
        "settings" => window::open(app, Some(Page::Settings)),
        "quit" => app.exit(0),
        other => {
            if let Some(wait) = other.strip_prefix(STOP_WAITING) {
                shell.command(UiCommand::StopWaiting { id: wait.into() });
            }
        }
    }
}

/// Whoever helps somebody has them hold Option, and is told what is inside.
fn about_page(held: NSEventModifierFlags) -> Page {
    if held.contains(NSEventModifierFlags::Option) {
        Page::Support
    } else {
        Page::About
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
        assert_eq!(ask_line(false, "⌃⇧Space"), "Ask something (⌃⇧Space)");
        assert_ne!(ask_line(true, ""), ask_line(false, ""));
    }

    #[test]
    fn stop_is_there_whenever_there_is_something_to_stop() {
        for phase in [
            Phase::Listening,
            Phase::Thinking,
            Phase::Driving,
            Phase::Asking,
            Phase::Yielded,
            Phase::Stuck,
        ] {
            assert_eq!(work_lines(phase, &[])[0].0, "stop", "{phase:?}");
        }
        for phase in [Phase::Resting, Phase::Done] {
            assert!(work_lines(phase, &[]).is_empty());
        }
    }

    #[test]
    fn about_shows_the_details_only_with_option() {
        assert_eq!(about_page(NSEventModifierFlags::empty()), Page::About);
        assert_eq!(about_page(NSEventModifierFlags::Command), Page::About);
        assert_eq!(about_page(NSEventModifierFlags::Option), Page::Support);
    }

    #[test]
    fn each_thing_that_is_waited_for_has_its_line_and_its_way_out() {
        let wait = |id: &str, words: &str| Wait {
            id: id.into(),
            words: words.into(),
        };
        let long = "I’ll tell you when “".to_owned() + &"very ".repeat(40) + "long” appears";
        let two = [
            wait("w1", "I’ll click “Join” when it appears in Zoom"),
            wait("w2", &long),
        ];
        let lines = work_lines(Phase::Resting, &two);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].1, "I’ll click “Join” when it appears in Zoom");
        assert_eq!(
            lines[1],
            ("stop-waiting:w1".into(), "Stop waiting".into(), true)
        );
        assert!(lines[2].1.chars().count() <= LONGEST + 1 && !lines[2].2);
        assert_eq!(work_lines(Phase::Driving, &two).len(), 5);
    }

    #[test]
    fn an_open_microphone_is_never_called_rest() {
        assert_eq!(status(Phase::Resting, false, false), "Tip is resting");
        assert_eq!(
            status(Phase::Resting, true, false),
            "Tip is listening for its name"
        );
        assert_eq!(status(Phase::Driving, true, false), "Tip is using your Mac");
    }

    #[test]
    fn nobody_is_listened_to_who_only_types() {
        assert_eq!(Pose::of(Phase::Listening, true), Pose::Perched);
        for phase in [Phase::Resting, Phase::Listening] {
            let words = status(phase, false, true);
            assert!(!words.contains("listening") && !words.contains("resting"));
        }
        assert_eq!(status(Phase::Stuck, false, true), "Tip is stuck");
    }

    #[test]
    fn waiting_for_the_person_never_looks_like_resting() {
        for phase in [Phase::Asking, Phase::Stuck, Phase::Yielded] {
            assert_ne!(Pose::of(phase, false), Pose::of(Phase::Resting, false));
        }
    }
}
