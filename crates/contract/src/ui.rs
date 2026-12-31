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
    /// Work rests until the person says how it goes on, or has done their part.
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

/// One thing that Tip waits for, in words for the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wait {
    pub id: String,
    pub words: String,
}

/// Why Tip does not listen for its name although it was asked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameOff {
    /// Another app uses a microphone.
    InUse,
    Locked,
    /// Low Power Mode.
    Power,
    /// There is no other microphone than a Bluetooth one.
    Bluetooth,
    NoAccess,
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
        /// Where the mitt carries it, for a drag.
        to: Option<Point>,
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
    /// "Sending" and "to Sam". A stop or new words cancel it.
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
    /// Tip is at the notch for the first time, and waves. The phase is `Done`, and what he says comes as `Finished`.
    Hello,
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
    /// Everything Tip waits for, each time it changes. A fact of its own, whatever the phase is.
    Waits {
        items: Vec<Wait>,
    },
    /// What Tip waited for has come, and a piece of work of its own begins. `request` is what the person had asked for.
    Happened {
        request: String,
    },
    /// Something is drawn on the screen, or nothing is any more. A fact of its own.
    Drawing {
        on: bool,
    },
    /// The person wants to learn it and works with their own hands, so nobody "takes over". Sent when it begins and ends.
    Lesson {
        on: bool,
    },
    /// The next step of a lesson, which is for the person. The phase is `Yielded`.
    YourTurn {
        id: String,
        number: u32,
        text: String,
    },
    /// Tip watches the person do something, to learn it. The phase is `Yielded`. `last` is the newest step, or empty.
    Learning {
        steps: u32,
        last: String,
    },
    /// Something worth remembering, from the person's own words. Not a question: it goes when the result goes.
    Offer {
        id: String,
        text: String,
    },
    /// The microphone would be open, and stays closed because the Mac plays something aloud. It opens afterwards, or when
    /// somebody presses for it. A fact of its own.
    Playing {
        on: bool,
    },
    /// The microphone is open for Tip's name and nothing else. `off` says why not, when it was asked to be. A fact of its
    /// own.
    NameWatch {
        on: bool,
        off: Option<NameOff>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiCommand {
    /// The person is about to say something: open the microphone. During work this is them speaking up, and while a question
    /// is open it is their answer. While the microphone is off, none is opened, and the work rests until they have written.
    StartListening,
    /// Close the microphone. What was said until now counts, as if the person had let go of the key. While it is off, they
    /// have left the field.
    StopListening,
    /// The microphone button. Turned on, it opens at once. Turned off, the field stays. It is also turned off by whatever
    /// the person types and sends, and by nothing else.
    Microphone {
        on: bool,
    },
    /// What goes on in the field. For as long as somebody is there and has written something, no microphone is open.
    Field {
        has_keyboard: bool,
        has_words: bool,
    },
    /// Typed words. They replace anything that is being said.
    Submit {
        text: String,
    },
    /// Tip shows how it is done, and the person would rather have him do it.
    DoItForMe,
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
    /// Go on after a pause, or without waiting for the end of a hand-off, or try the last request again when stuck.
    Resume,
    Stop,
    /// The person has read the result or the problem. Changes nothing else.
    Dismiss,
    /// While on, listening only shows the words as `UiEvent::Practice`, and nothing said becomes a request. While the
    /// microphone is off, the shortcut shows as a `Practice` that listens and is over at once.
    Practice {
        on: bool,
    },
    /// Give up one of the things in the last `Waits`.
    StopWaiting {
        id: String,
    },
    /// Remember what the last `Offer` says.
    Remember {
        id: String,
    },
    /// Run a routine from the list or because its time has come. One value for each gap.
    Run {
        routine: String,
        values: Vec<String>,
    },
}
