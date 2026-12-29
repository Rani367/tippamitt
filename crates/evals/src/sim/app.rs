//! What every simulated app has to answer.

use super::{
    shared::{Facts, Shared},
    ui::Ui,
};
use contract::Rect;

#[derive(Clone, Debug)]
pub struct Win {
    /// The app's own name for it. Never reused while the app runs.
    pub key: String,
    pub title: String,
    pub frame: Rect,
    /// A sheet or dialog is attached to it.
    pub modal: bool,
}

impl Win {
    pub fn new(key: impl Into<String>, title: impl Into<String>, [x, y, w, h]: [f64; 4]) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            frame: Rect { x, y, w, h },
            modal: false,
        }
    }
    pub fn modal(mut self, on: bool) -> Self {
        self.modal = on;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Once,
    Twice,
    Right,
}

/// A menu bar item and what it does.
#[derive(Clone, Debug)]
pub struct Command {
    /// `File>Save As…`.
    pub path: &'static str,
    pub does: Does,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Does {
    Shortcut(&'static str),
    Press(&'static str),
}

pub fn shortcut(path: &'static str, keys: &'static str) -> Command {
    Command {
        path,
        does: Does::Shortcut(keys),
        enabled: true,
    }
}
pub fn press(path: &'static str, key: &'static str) -> Command {
    Command {
        path,
        does: Does::Press(key),
        enabled: true,
    }
}

pub trait App {
    /// Front to back.
    fn windows(&self) -> Vec<Win>;
    fn draw(&self, window: &str, ui: &mut Ui<'_>, sh: &Shared);
    fn press(&mut self, window: &str, key: &str, how: Press, sh: &mut Shared);
    /// The whole new content of a field.
    fn write(&mut self, window: &str, key: &str, text: &str, sh: &mut Shared);
    /// `false` if the app has no use for it, so that the system may.
    fn shortcut(&mut self, window: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool;
    fn commands(&self) -> Vec<Command>;
    fn raise(&mut self, _window: &str) {}
    /// Bring back a window if none is open, as macOS does when an app is opened again.
    fn reopen(&mut self) {}
    fn facts(&self, out: &mut Facts);
}
