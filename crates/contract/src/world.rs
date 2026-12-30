//! The boundary between the harness and the real Mac. Tests implement `World` with a fake.

use crate::{
    AppInfo, Direction, Epoch, Frame, MediaAction, Point, Rect, Ref, Snapshot, TypeMode,
    WindowInfo, WindowRef,
    keep::{ByHand, Deed},
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// A step after its target has been re-checked against live state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Input {
    Click {
        target: Target,
        button: Button,
        count: u8,
    },
    Type {
        target: Target,
        text: String,
        mode: TypeMode,
    },
    /// `app` is the one that was looked at. The key must reach no other.
    Key {
        app: AppInfo,
        keys: String,
    },
    Scroll {
        target: Target,
        dir: Direction,
    },
    Drag {
        from: Target,
        to: Target,
        /// The app that receives it.
        into: AppInfo,
    },
    Select {
        target: Target,
        text: String,
    },
    Slide {
        target: Target,
        to: u8,
    },
    Hover {
        target: Target,
    },
    Menu {
        app: AppInfo,
        path: Vec<String>,
    },
    Media {
        action: MediaAction,
    },
    OpenApp {
        bundle_id: String,
    },
    OpenUrl {
        url: String,
    },
    FocusWindow {
        window: WindowRef,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
}

/// Everything the policy and the approval card need to describe the real target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub r: Ref,
    pub role: String,
    pub name: String,
    /// The name was read from the app or its picture. False when only the model's words name a place found by sight.
    pub confirmed_name: bool,
    pub identifier: Option<String>,
    pub secure: bool,
    pub multiline: bool,
    pub frame: Option<Rect>,
    /// Set for targets found by sight. Execution must hit-test it first.
    pub point: Option<Point>,
}

/// Delivery is not proof: only `Confirmed` means the change was read back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    Confirmed {
        detail: String,
    },
    NoVisibleChange,
    /// Sent, but the result cannot be observed. Never replay automatically.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionKind {
    /// Operating an app, or the whole Mac when no app is named.
    Control,
    ScreenRecording,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum ControlError {
    #[error("{r} no longer exists")]
    StaleRef { r: Ref },
    #[error("the window changed")]
    WindowChanged,
    /// `name` is what needs the permission, for example an app. `bundle_id` is set if it is one app.
    #[error("macOS permission is missing for {name}")]
    PermissionDenied {
        kind: PermissionKind,
        bundle_id: Option<String>,
        name: String,
    },
    #[error("the screen is locked")]
    ScreenLocked,
    #[error("a protected field or system prompt is in front")]
    SecureInput,
    /// Some app keeps secure keyboard entry on, which blocks all typing. No password field is in front.
    #[error("another app has secure keyboard entry on")]
    SecureEntryByOtherApp,
    #[error("the person took over")]
    UserTakeover,
    #[error("stopped")]
    Cancelled,
    #[error("{app} did not respond")]
    AppHung { app: String },
    #[error("not found: {what}")]
    NotFound { what: String },
    #[error("{message}")]
    Failed { message: String },
}

/// What the person's hands are doing. Says nothing about what they type.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    /// macOS protects the keyboard, as it does while a password field has it, or the screen is locked.
    pub protected: bool,
    /// Time since the last key.
    pub since_key: Duration,
    /// Time since the last button or turn of the wheel.
    pub since_touch: Duration,
    /// How often each button was let go since the Mac started.
    pub left: u32,
    pub right: u32,
    pub pointer: Point,
}

/// What [`Perceive::watch`] looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Watched {
    Window(WindowRef),
    Downloads,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// Look again. Says nothing about what changed.
    Changed,
    /// The window is closed or its app has quit.
    Gone,
    Download {
        id: u64,
        name: String,
        share: Option<f32>,
        state: Loading,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loading {
    Running,
    Finished,
    /// Cancelled, failed, or the browser quit.
    Ended,
}

pub type Tell = Box<dyn Fn(Notice) + Send + Sync>;

/// What a method answers on a Mac, real or pretend, that does not have it.
fn missing<T>(what: &str) -> Result<T, ControlError> {
    Err(ControlError::Failed {
        message: format!("{what} is not possible here"),
    })
}

/// Read-only perception. Calls block, so run them off the UI and async threads.
pub trait Perceive: Send + Sync {
    fn frontmost(&self) -> Result<AppInfo, ControlError>;
    fn windows(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError>;
    /// Also what is minimised, hidden or on another desktop, which `windows` leaves out. Tells what the person had open
    /// before a task began.
    fn everything_open(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        self.windows()
    }
    fn installed_apps(&self) -> Result<Vec<AppInfo>, ControlError>;
    /// Must return within `deadline`, setting `partial` if the tree was cut short.
    fn snapshot(&self, deadline: Duration) -> Result<Snapshot, ControlError>;
    fn find(&self, query: &str) -> Result<Vec<crate::Element>, ControlError>;
    /// Re-read one element now. Fails with `StaleRef` rather than guess at a similar one.
    fn resolve(&self, r: Ref) -> Result<Target, ControlError>;
    fn capture(&self, window: WindowRef) -> Result<Frame, ControlError>;
    /// Like `capture`, for an impression and not for finding places: neither side is longer than `longest` pixels.
    fn glimpse(&self, window: WindowRef, longest: u32) -> Result<Frame, ControlError> {
        // Whoever cannot make it smaller gives all of it.
        let _ = longest;
        self.capture(window)
    }
    /// The lines of text that the picture of a window shows in this part of it, from top to bottom. For pages that draw
    /// themselves, whose text accessibility does not know. Empty for whoever cannot read pictures.
    fn read_by_sight(&self, window: WindowRef, area: Rect) -> Result<Vec<String>, ControlError> {
        let _ = (window, area);
        Ok(Vec::new())
    }
    /// Turn a point found by sight into a target. Its `confirmed_name` says whether an accessibility hit-test found
    /// a real control there, or whether `name` is all that is known.
    fn adopt_point(&self, frame: &Frame, point: Point, name: &str) -> Result<Target, ControlError>;
    /// The app that would open this address now. Opens nothing.
    fn app_for_url(&self, url: &str) -> Result<AppInfo, ControlError>;
    /// What the person's hands are doing. Reads no field and no key, needs no permission, and returns at once.
    fn entry(&self) -> Entry;

    /// Apps under the names they have in the person's other languages. Empty if there are none.
    fn other_names(&self) -> Vec<AppInfo> {
        Vec::new()
    }
    /// Like `snapshot`, for one window that may be behind others. Does not count as the window that keys are judged for.
    fn snapshot_of(&self, window: WindowRef, deadline: Duration) -> Result<Snapshot, ControlError> {
        let _ = (window, deadline);
        missing("reading a window behind others")
    }
    /// The app and window that a reference belongs to.
    fn home_of(&self, r: Ref) -> Result<(AppInfo, WindowRef), ControlError> {
        Err(ControlError::StaleRef { r })
    }
    /// Calls `tell` whenever something may have changed, from any thread, until the result is dropped.
    fn watch(&self, what: Watched, tell: Tell) -> Result<Box<dyn Send>, ControlError> {
        let _ = (what, tell);
        missing("waiting for something")
    }
    /// Tells what the person does with their own hands from now on, until the result is dropped. Reads no key without a
    /// modifier, except return, tab, escape and the arrows, and no secure field.
    fn by_hand(&self, seen: Box<dyn Fn(Deed) + Send + Sync>) -> Result<ByHand, ControlError> {
        let _ = seen;
        missing("learning by watching")
    }
}

/// The one epoch counter, shared by the harness, the executor and every event-posting call.
pub trait Guard: Send + Sync {
    /// Start a newer epoch in which work may run. Lifts a stop or takeover, so call it only for the person's own words
    /// or their wish to go on. Must raise the counter by exactly one: a larger step tells the harness that a stop came
    /// from elsewhere in the meantime.
    fn begin(&self) -> Epoch;
    /// Make every epoch so far stale and let nothing run until `begin`. Returns the epoch now in force.
    fn stop(&self) -> Epoch;
    /// Fails if `epoch` is stale, a stop was requested or the person is using the Mac.
    fn check(&self, epoch: Epoch) -> Result<(), ControlError>;
}
