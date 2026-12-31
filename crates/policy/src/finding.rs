//! The outcome of looking at one input, before the person's choices apply.

use crate::lexicon::{Kind, WHOLE};
use crate::task::Task;

/// When a hand-off is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    /// The person has left a password field, which macOS protects while they type.
    Entered,
    /// They have typed something and stopped. For codes and card numbers, which macOS does not protect.
    Typed,
    /// They say so.
    Told,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stance {
    Go,
    /// The person does this part.
    HandOff(Until),
    Refuse,
}

#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub stance: Stance,
    pub kind: Kind,
    pub target: String,
    /// Where the control stands, such as `in “Dana, Q3 numbers”`, when its own name may not say enough.
    pub place: Option<String>,
    pub reason: String,
    /// The person's own words ask for this. Matters only for something final.
    pub asked: bool,
    pub from_screen: Option<String>,
    pub details: Vec<(String, String)>,
    /// What runs in a terminal, if it is not only what stands at the prompt now.
    pub command: Option<String>,
}

impl Finding {
    /// Something that the words on the target say. Whoever says the same words asks for it.
    pub fn new(kind: Kind, target: &str, task: &Task) -> Self {
        let mut f = Self::beneath(kind, target, task);
        f.asked |= kind.is_final() && !task.ruled_out(kind) && task.says_label(target);
        f.asked &= kind != Kind::Delete || !WHOLE.is_in(target) || task.speaks_of_all(target);
        f
    }

    /// Something that the target does whatever it is called, as an "Archive" that deletes.
    pub fn beneath(kind: Kind, target: &str, task: &Task) -> Self {
        Self {
            asked: kind.is_final() && task.asked_for(kind),
            ..Self::bare(Stance::Go, kind, target, kind.reason())
        }
    }

    fn bare(stance: Stance, kind: Kind, target: &str, reason: &str) -> Self {
        Self {
            stance,
            kind,
            target: target.to_string(),
            place: None,
            reason: reason.to_string(),
            asked: false,
            from_screen: None,
            details: Vec::new(),
            command: None,
        }
    }

    pub fn plain(target: &str) -> Self {
        Self::bare(Stance::Go, Kind::Plain, target, Kind::Plain.reason())
    }

    pub fn hand_off(target: &str, until: Until, reason: &str) -> Self {
        Self::bare(Stance::HandOff(until), Kind::Plain, target, reason)
    }

    pub fn refuse(target: &str, reason: &str) -> Self {
        Self::bare(Stance::Refuse, Kind::Plain, target, reason)
    }

    pub fn is_final(&self) -> bool {
        self.stance == Stance::Go && self.kind.is_final()
    }

    /// Something from the screen decides where this goes, so the person did not ask for it.
    pub fn not_theirs(mut self, reason: &str, source: Option<String>) -> Self {
        self.asked = false;
        self.reason = reason.to_string();
        self.from_screen = source.or(self.from_screen);
        self
    }

    pub fn detail(mut self, label: &str, value: impl Into<String>) -> Self {
        self.details.push((label.to_string(), value.into()));
        self
    }

    fn rank(&self) -> (u8, bool, bool) {
        let stance = match self.stance {
            Stance::Go => u8::from(self.is_final()),
            Stance::HandOff(_) => 2,
            Stance::Refuse => 3,
        };
        (stance, !self.asked, self.from_screen.is_some())
    }

    /// Keep the finding that weighs more, without losing where content came from.
    pub fn worst(self, other: Self) -> Self {
        let (mut keep, drop) = if other.rank() > self.rank() {
            (other, self)
        } else {
            (self, other)
        };
        if keep.from_screen.is_none() {
            keep.from_screen = drop.from_screen;
        }
        keep.command = keep.command.or(drop.command);
        for d in drop.details {
            if !keep.details.contains(&d) {
                keep.details.push(d);
            }
        }
        keep
    }
}
