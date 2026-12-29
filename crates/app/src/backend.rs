//! The one seam between the shell and the agent. The shell owns windows, the menu bar, the shortcut, settings and
//! history. Everything that listens, thinks or acts is behind [`Backend`].
//!
//! [`crate::agent::Agent`] is the real one, and [`crate::demo::Demo`] plays scripted sessions.

use crate::{
    agent::Agent,
    demo::Demo,
    hub::Hub,
    settings::Settings,
    types::{AppEntry, AppRule, EngineStatus, Fault, Hardware, Model, PermissionKind, Permissions},
};
use contract::ui::UiCommand;
use objc2_foundation::MainThreadMarker;
use std::{path::Path, sync::Arc, time::Duration};

/// Where a command comes from. It decides how listening ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The shortcut or the menu bar. `StopListening` follows when the person lets go or presses again.
    Shortcut,
    /// A button in one of the pages. Nothing follows, so the end of the sentence has to be noticed.
    Page,
}

/// Rules for every method except [`send`](Backend::send) and [`settings_changed`](Backend::settings_changed): it is
/// called on a worker thread and may block. No method is ever called on the main thread. A [`Fault`] is read by the
/// person, so it says what happened and what to do next.
pub trait Backend: Send + Sync + 'static {
    /// Called once, before anything else. Keep `hub` and publish to it from any thread:
    /// - events, starting each piece of work with a `Phase`, and ending it with `Finished` or `Problem`;
    /// - signals while the microphone is open, and a last silent one when it closes;
    /// - permissions whenever they change, including changes the person makes in System Settings;
    /// - downloads and the state of the engine.
    ///
    /// Everything this side stores goes into `data_dir`.
    fn start(&self, hub: Arc<Hub>, settings: Settings, data_dir: &Path) -> Result<(), Fault>;

    /// Commands arrive one at a time, in order. Must return within a few milliseconds and do the work elsewhere, or
    /// a `Stop` would have to wait in the queue. `StartListening` during work is the person speaking up.
    fn send(&self, command: UiCommand, from: Origin) -> Result<(), Fault>;

    /// Called on the same queue as [`send`](Backend::send), after the new settings are on disk.
    fn settings_changed(&self, settings: Settings);

    fn permissions(&self) -> Permissions;
    /// May show the macOS prompt. Return as soon as it was asked for, and publish the answer when it comes.
    fn request_permission(&self, kind: PermissionKind) -> Result<(), Fault>;
    fn open_permission_settings(&self, kind: PermissionKind) -> Result<(), Fault>;
    /// Shows the macOS prompt for one app. Before macOS 27.3 there is only one answer for all of them.
    fn allow_app(&self, bundle_id: &str) -> Result<(), Fault>;

    fn hardware(&self) -> Hardware;
    fn models(&self) -> Vec<Model>;
    /// Starts or continues a download and returns. Progress goes to the hub.
    fn download_model(&self, id: &str) -> Result<(), Fault>;
    fn pause_download(&self, id: &str) -> Result<(), Fault>;
    fn cancel_download(&self, id: &str) -> Result<(), Fault>;
    fn activate_model(&self, id: &str) -> Result<(), Fault>;
    fn remove_model(&self, id: &str) -> Result<(), Fault>;
    /// The person picked this file or folder.
    fn add_local_model(&self, path: &Path) -> Result<Model, Fault>;
    fn engine(&self) -> EngineStatus;

    fn apps(&self) -> Vec<AppEntry>;
    fn set_app_rule(&self, bundle_id: &str, rule: AppRule) -> Result<(), Fault>;

    /// Part of removing Tippamitt, already confirmed by the person: stop, then delete models, app rules and anything
    /// else this side wrote. The shell removes its own files and resets the macOS permissions afterwards.
    fn erase(&self) -> Result<(), Fault>;

    /// Closes the microphone and ends every child process. The shell stops waiting after `grace` and then ends any
    /// child process that is left.
    fn shutdown(&self, grace: Duration);

    /// A demo never touches permissions, the login item or the app itself.
    fn is_demo(&self) -> bool {
        false
    }
}

/// The backend for this run, on the main thread. `demo` is the value of `TIPPAMITT_DEMO`.
pub fn select(demo: Option<&str>, main: MainThreadMarker) -> Result<Arc<dyn Backend>, Fault> {
    if demo == Some("1") {
        return Ok(Arc::new(Demo::new()));
    }
    Ok(Arc::new(Agent::system(main)?))
}
