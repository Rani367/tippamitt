//! Drawing over other apps. It only draws, and never touches what is under it.

use crate::{AppInfo, Direction, Rect, Ref};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Circle,
    Arrow,
    Underline,
    Number,
}

/// What a mark belongs to.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    Element(Ref),
    /// Something that is carried: a loop at the start and an arrow to the end.
    Way(Ref, Ref),
    /// The deepest part of the way that can be seen now: the title in the menu bar, or the item once the menu is open.
    Menu {
        app: AppInfo,
        path: Vec<String>,
    },
    /// A slip without a line, at the bottom of the front window. For keys.
    Window,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Unique within a session. Also decides how the hand wobbles.
    pub id: u32,
    pub at: Anchor,
    pub shape: Shape,
    /// Empty for none.
    pub note: String,
    pub number: Option<u32>,
    /// A step of a lesson: Tip's mitt stays with it, and it is ticked off rather than taken away.
    pub is_step: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sight {
    At(Rect),
    /// Scrolled out of its list. This way lies the thing.
    Beyond(Direction),
    /// Covered, minimised, on another desktop, or in a menu that is closed.
    Hidden,
    /// It is no longer in the app.
    Gone,
}

pub trait Draw: Send + Sync {
    /// What is to be on the screen now. Marks with a known id stay as they are. An empty list clears at once.
    fn draw(&self, marks: Vec<Mark>);
    /// The person has done this step: tick it off, then take it away.
    fn tick(&self, id: u32);
    /// How each mark was last seen. Returns at once, and is empty when nothing is drawn.
    fn sights(&self) -> Vec<(u32, Sight)>;
}

/// Draws nothing, for tests and for the demo.
#[derive(Debug, Default)]
pub struct NoDraw;

impl Draw for NoDraw {
    fn draw(&self, _: Vec<Mark>) {}
    fn tick(&self, _: u32) {}
    fn sights(&self) -> Vec<(u32, Sight)> {
        Vec::new()
    }
}
