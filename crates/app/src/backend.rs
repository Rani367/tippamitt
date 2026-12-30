//! The one seam between the shell and the agent. The shell owns windows, the menu bar, the shortcut, settings and
//! history. Everything that listens, thinks or acts is behind [`Backend`].
//!
//! [`crate::agent::Agent`] is the real one, and [`crate::demo::Demo`] plays scripted sessions.

use crate::{
    agent::Agent,
    demo::Demo,
    hub::Hub,
    settings::Settings,
    sounds::Moment,
    types::{
        AppEntry, AppRule, EngineStatus, Fault, Hardware, Memory, Model, PermissionKind,
        Permissions, Routine, Schedule, SpeechLanguage,
    },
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
/// called on a worker thread and may block. No method but [`has_microphone`](Backend::has_microphone) is ever called on the
/// main thread. A [`Fault`] is read by the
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

    /// Called on the same queue as [`send`](Backend::send), after the new settings are on disk. Before a command that turns
    /// the microphone on or off, which holds even if it could not be written down.
    fn settings_changed(&self, settings: Settings);

    /// Somebody has opened Tippamitt or is writing to Tip, and probably wants him soon. Called on the same queue as
    /// [`send`](Backend::send), and returns as quickly.
    fn get_ready(&self) {}

    /// The shortcut stays down after [`UiCommand::StartListening`], so what the person says ends when they let go, however
    /// long they pause. `StopListening` follows. Called on the same queue.
    fn hold(&self) {}

    /// Wipes off whatever is drawn over other apps. Not a stop: nothing else ends. Called on the same queue.
    fn clear_drawing(&self) {}

    /// Something happens in the main window that has a sound. Returns at once, and may be called from any thread.
    fn moment(&self, _moment: Moment) {}

    fn permissions(&self) -> Permissions;
    /// Whether macOS lets us have the microphone, as far as is known. Returns at once, and may be called from any thread.
    fn has_microphone(&self) -> bool;
    /// May show the macOS prompt. Return as soon as it was asked for, and publish the answer when it comes.
    fn request_permission(&self, kind: PermissionKind) -> Result<(), Fault>;
    fn open_permission_settings(&self, kind: PermissionKind) -> Result<(), Fault>;
    /// Shows the macOS prompt for one app. Before macOS 27.3 there is only one answer for all of them.
    fn allow_app(&self, bundle_id: &str) -> Result<(), Fault>;

    fn hardware(&self) -> Hardware;
    fn models(&self) -> Vec<Model>;
    /// Starts or continues a download and returns. Progress goes to the hub. On a connection that costs the person
    /// something it waits for a better one, unless they want it `anyway`.
    fn download_model(&self, id: &str, anyway: bool) -> Result<(), Fault>;
    fn pause_download(&self, id: &str) -> Result<(), Fault>;
    fn cancel_download(&self, id: &str) -> Result<(), Fault>;
    fn activate_model(&self, id: &str) -> Result<(), Fault>;
    fn remove_model(&self, id: &str) -> Result<(), Fault>;
    /// The person picked this file or folder.
    fn add_local_model(&self, path: &Path) -> Result<Model, Fault>;
    fn engine(&self) -> EngineStatus;

    fn apps(&self) -> Vec<AppEntry>;
    fn set_app_rule(&self, bundle_id: &str, rule: AppRule) -> Result<(), Fault>;

    fn memory(&self) -> Result<Memory, Fault> {
        Err(not_yet("remember things"))
    }
    /// Refuses passwords, and anything too long.
    fn save_memory(&self, memory: Memory) -> Result<Memory, Fault> {
        let _ = memory;
        Err(not_yet("remember things"))
    }
    fn routines(&self) -> Result<Vec<Routine>, Fault> {
        Err(not_yet("keep routines"))
    }
    fn save_routine(
        &self,
        id: &str,
        name: &str,
        schedule: Option<Schedule>,
    ) -> Result<Routine, Fault> {
        let _ = (id, name, schedule);
        Err(not_yet("keep routines"))
    }
    fn remove_routine(&self, id: &str) -> Result<(), Fault> {
        let _ = id;
        Err(not_yet("keep routines"))
    }
    /// Takes back the last [`remove_routine`](Backend::remove_routine) with this id.
    fn restore_routine(&self, id: &str) -> Result<Routine, Fault> {
        let _ = id;
        Err(not_yet("keep routines"))
    }

    fn speech_languages(&self) -> Result<Vec<SpeechLanguage>, Fault> {
        Err(not_yet("learn languages"))
    }

    /// The person has cleared their history. Forget what else tells of old requests.
    fn forget_requests(&self) {}

    /// Part of removing Tippamitt, already confirmed by the person: stop, then delete models, app rules, memory and anything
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

/// What a backend answers that does not have it.
fn not_yet(what: &str) -> Fault {
    Fault::new(format!("Tip cannot {what} yet."))
}

/// The backend for this run, on the main thread. `demo` is the value of `TIPPAMITT_DEMO`.
pub fn select(demo: Option<&str>, main: MainThreadMarker) -> Result<Arc<dyn Backend>, Fault> {
    if demo == Some("1") {
        return Ok(Arc::new(Demo::new()));
    }
    Ok(Arc::new(Agent::system(main)?))
}
