//! Everything the interface shows and everything it can ask for.

use crate::{PermissionKind, Point, Rect};
use serde::{Deserialize, Serialize};

/// Drives the mascot, the panel colour and the menu bar icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Resting,
    Listening,
    Thinking,
    Driving,
    /// Waiting for an approval or an answer. Nothing moves until the person replies.
    Asking,
    /// The person took over.
    Yielded,
    Done,
    Stuck,
}

/// When Tip asks before it acts. See `docs/AUTONOMY.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskMe {
    Never,
    /// Only before something final that the person did not ask for.
    #[default]
    Surprises,
    /// Before anything final.
    Always,
}

/// Higher classes need more from the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Observe,
    Reversible,
    /// Can be recovered. On a card, it is about an app that the person wants to be asked about.
    Recoverable,
    /// Leaves the Mac or cannot be undone.
    External,
    /// Passwords, codes, payment details. The person does it.
    HandOff,
    Refuse,
}

/// What macOS has to allow, in the words of the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Microphone,
    Screen,
    /// Operating other apps.
    Control,
}

impl From<PermissionKind> for Permission {
    fn from(kind: PermissionKind) -> Self {
        match kind {
            PermissionKind::Control => Self::Control,
            PermissionKind::ScreenRecording => Self::Screen,
        }
    }
}

/// Exactly what will happen, built from the real target and never from the model's wording.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Approval {
    pub id: String,
    pub risk: Risk,
    pub app: String,
    pub verb: String,
    pub target: String,
    pub details: Vec<(String, String)>,
    /// Why this needs a person.
    pub reason: String,
    /// Set when the content came from the screen and not from the person.
    pub from_screen: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    Phase {
        phase: Phase,
        epoch: u64,
    },
    Transcript {
        committed: String,
        tentative: String,
        done: bool,
    },
    Say {
        text: String,
    },
    /// Shown before input lands. `at` is in global points.
    Aim {
        label: String,
        at: Point,
        frame: Option<Rect>,
    },
    Landed {
        ok: bool,
    },
    Step {
        index: u32,
        label: String,
        ok: Option<bool>,
    },
    ApprovalNeeded {
        approval: Approval,
    },
    ApprovalClosed {
        id: String,
    },
    /// Something final happens in `seconds`, by itself. Not a question. `verb` and `target` read as one line, such as
    /// "Sending" and "to Sam". A stop, a takeover or new words cancel it.
    HeadsUp {
        id: String,
        verb: String,
        target: String,
        app: String,
        seconds: f32,
    },
    HeadsUpOver {
        id: String,
        went_ahead: bool,
    },
    Question {
        id: String,
        text: String,
    },
    Finished {
        summary: String,
        verified: bool,
        seconds: f32,
        steps: u32,
    },
    Problem {
        title: String,
        fix: String,
        /// Set when allowing this in System Settings would solve it.
        permission: Option<Permission>,
    },
    /// The person has to do the next part themselves. Tip goes on when they have finished typing, or with
    /// `UiCommand::Resume`.
    HandOff {
        id: String,
        reason: String,
    },
    /// macOS does not let us operate this app yet.
    AppNotAllowed {
        bundle_id: String,
        name: String,
    },
    /// The microphone is really open or really closed.
    Microphone {
        open: bool,
    },
    /// Speech that is only practice, see [`UiCommand::Practice`]. Never part of a task.
    Practice {
        listening: bool,
        committed: String,
        tentative: String,
        done: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiCommand {
    /// Open the microphone. During work this is the person speaking up, and while a question is open it is their answer.
    StartListening,
    /// Close the microphone. What was said until now counts, as if the person had let go of the key.
    StopListening,
    /// Typed words. They replace anything that is being said.
    Submit {
        text: String,
    },
    Approve {
        id: String,
    },
    Decline {
        id: String,
    },
    Answer {
        id: String,
        text: String,
    },
    /// Go on after a takeover, or without waiting for the end of a hand-off, or try the last request again when stuck.
    Resume,
    Stop,
    /// The person has read the result or the problem. Changes nothing else.
    Dismiss,
    /// While on, listening only shows the words as `UiEvent::Practice`, and nothing said becomes a request.
    Practice {
        on: bool,
    },
}
