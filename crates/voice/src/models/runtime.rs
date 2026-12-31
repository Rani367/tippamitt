//! What all downloaded models share: loading them, and letting go of them before the process ends.

use crate::VoiceError;
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::time::Duration;
use transcribe_cpp::{Model, ModelOptions};

/// Longest wait at exit for a computation to end, so that quitting never hangs.
const EXIT_LIMIT: Duration = Duration::from_secs(2);

/// How to ask each living [`Guest`] to let go of its model.
struct Guests {
    leaving: bool,
    next: u64,
    living: Vec<(u64, Box<dyn Fn() + Send>)>,
}

static GUESTS: Mutex<Guests> = Mutex::new(Guests {
    leaving: false,
    next: 0,
    living: Vec::new(),
});
static LEFT: Condvar = Condvar::new();

fn guests() -> MutexGuard<'static, Guests> {
    GUESTS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn set_up() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // It writes to the standard error output otherwise.
        transcribe_cpp::disable_logging();
        // Handlers run in reverse order, and listing the devices sets up the library's own one.
        let _ = transcribe_cpp::devices();
        unsafe extern "C" {
            safe fn atexit(handler: extern "C" fn()) -> i32;
        }
        if atexit(see_out) != 0 {
            tracing::warn!("speech models may not be unloaded cleanly at exit");
        }
    });
}

/// Held by a thread for as long as it holds a model on the GPU.
///
/// The library checks at exit that nothing is left on the GPU, and aborts otherwise. An app that
/// calls `exit` without dropping its session first would look as if it had crashed.
pub(super) struct Guest(u64);

impl Guest {
    /// `leave` must make the thread drop its model, and then this guard. `None` during exit.
    pub fn enter(leave: impl Fn() + Send + 'static) -> Option<Self> {
        set_up();
        let mut guests = guests();
        if guests.leaving {
            return None;
        }
        let id = guests.next;
        guests.next += 1;
        guests.living.push((id, Box::new(leave)));
        Some(Self(id))
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        guests().living.retain(|(id, _)| *id != self.0);
        LEFT.notify_all();
    }
}

extern "C" fn see_out() {
    let mut guests = guests();
    guests.leaving = true;
    for (_, leave) in &guests.living {
        leave();
    }
    let left = LEFT.wait_timeout_while(guests, EXIT_LIMIT, |g| !g.living.is_empty());
    if left.is_ok_and(|(_, wait)| wait.timed_out()) {
        unsafe extern "C" {
            safe fn _exit(status: i32) -> !;
        }
        // Going on would end in the abort. macOS does not tell a handler which status the app is ending with, so a longer
        // computation turns every status into this one.
        _exit(0);
    }
}

pub(super) fn load(file: &Path) -> Result<Model, VoiceError> {
    set_up();
    Model::load_with(file, &ModelOptions::default()).map_err(failed)
}

pub(super) fn failed(error: transcribe_cpp::Error) -> VoiceError {
    VoiceError::Recognition(error.to_string())
}
