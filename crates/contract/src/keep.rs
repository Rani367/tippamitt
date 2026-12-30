//! What the person wants kept between tasks. Only their own words ever become a note.

use crate::{MediaAction, TypeMode};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub instructions: String,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    /// Unix seconds.
    pub at: u64,
}

/// Text with gaps. In JSON a list of strings and numbers: `["send the report to ", 0]`.
pub type Phrase = Vec<Piece>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Piece {
    Text(String),
    Gap(usize),
}

/// How to find a control again: by what it is and what it is called, never by where it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub role: String,
    pub name: Phrase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    /// Words of its row, or beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Phrase,
    /// The list or bar it stands in. Tells a folder in the sidebar from one in the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// Where typed text comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// The same each time, apart from its gaps.
    #[default]
    Fixed,
    /// Depends on the day or on the words. A short question to the model writes it anew.
    Anew,
    /// Was read on the screen, so somebody has to look again.
    Read,
    /// Made up at length, such as a story. It is made up again, and not repeated.
    MadeUp,
}
impl Origin {
    pub fn is_fixed(&self) -> bool {
        *self == Self::Fixed
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Act {
    Open {
        app: String,
        name: String,
    },
    Click {
        at: Spot,
        /// For a switch: how it was afterwards. If it is so already, a click would undo it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<bool>,
    },
    DoubleClick {
        at: Spot,
    },
    RightClick {
        at: Spot,
    },
    Type {
        at: Spot,
        text: Phrase,
        mode: TypeMode,
        #[serde(default, skip_serializing_if = "Origin::is_fixed")]
        origin: Origin,
    },
    Key {
        keys: String,
    },
    /// Only done if the next control is not in view.
    Scroll {
        at: Spot,
        dir: crate::Direction,
    },
    Drag {
        at: Spot,
        to: Spot,
    },
    Select {
        at: Spot,
        text: Phrase,
    },
    Slide {
        at: Spot,
        to: u8,
    },
    Hover {
        at: Spot,
    },
    Menu {
        path: Vec<Phrase>,
    },
    OpenUrl {
        url: Phrase,
    },
    Media {
        action: MediaAction,
    },
    /// Found by sight, so only the model can do it again.
    Sight {
        what: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    pub need: Phrase,
    pub seen: Phrase,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub name: String,
    pub say: Phrase,
    /// What stood in each gap last time.
    pub gaps: Vec<String>,
    pub acts: Vec<Act>,
    /// What showed last time that it had worked. Checked again after every run.
    pub proofs: Vec<Proof>,
    /// How the result is put, such as `["The report went to ", 0]`.
    pub done: Phrase,
    /// The person showed it with their own hands.
    #[serde(default)]
    pub by_hand: bool,
    /// The day it was taught, as the model reads it.
    #[serde(default)]
    pub made: String,
    /// The step that did not fit last time. If the same one fails again, the way that worked instead is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stumbled: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Last>,
}

/// How the last run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    /// Unix seconds.
    pub at: u64,
    pub end: End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Checked,
    NotChecked,
    Stopped,
    Stuck,
    /// Its time came and went, because the Mac was busy, asleep or off.
    Missed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// Monday is 0.
    pub days: Vec<u8>,
    /// Such as `16:00`.
    pub at: String,
    /// What goes into the gaps.
    pub values: Vec<String>,
    /// Unix seconds of the last time that it ran or was given up.
    #[serde(default)]
    pub handled: u64,
}

/// One thing that the person did by hand, as if Tip had done it, with the window as it was just before.
#[derive(Clone, Debug)]
pub struct Deed {
    pub input: crate::Input,
    pub screen: Arc<crate::Snapshot>,
}

/// Ends the watching when it is dropped.
pub type ByHand = Box<dyn Send>;

pub trait Shelf: Send + Sync {
    fn memory(&self) -> Arc<Memory>;
    fn routines(&self) -> Arc<Vec<Routine>>;
    fn set_memory(&self, memory: Memory) -> Result<(), String>;
    fn set_routines(&self, routines: Vec<Routine>) -> Result<(), String>;
}

/// Keeps everything in memory, for tests and exams.
#[derive(Debug, Default)]
pub struct Drawer(Mutex<(Arc<Memory>, Arc<Vec<Routine>>)>);

impl Drawer {
    fn get(&self) -> MutexGuard<'_, (Arc<Memory>, Arc<Vec<Routine>>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Shelf for Drawer {
    fn memory(&self) -> Arc<Memory> {
        self.get().0.clone()
    }
    fn routines(&self) -> Arc<Vec<Routine>> {
        self.get().1.clone()
    }
    fn set_memory(&self, memory: Memory) -> Result<(), String> {
        self.get().0 = Arc::new(memory);
        Ok(())
    }
    fn set_routines(&self, routines: Vec<Routine>) -> Result<(), String> {
        self.get().1 = Arc::new(routines);
        Ok(())
    }
}
