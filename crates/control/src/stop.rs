//! Esc as the emergency brake while a run is active: once pauses, twice stops. Uses the Carbon
//! hotkey service, which needs no permission.

use crate::liveness::Liveness;
use contract::{ControlError, Epoch};
use objc2::MainThreadMarker;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::NonNull,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// A second press within this time stops instead of pausing.
pub const DOUBLE_PRESS: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopSignal {
    /// Keep the key armed for [`DOUBLE_PRESS`], then disarm it so that Esc works normally while
    /// the person is in charge.
    Paused(Epoch),
    Stopped(Epoch),
}

/// Tells a single press from a double one.
#[derive(Debug, Default)]
struct Presses(Cell<Option<Instant>>);

impl Presses {
    fn is_second(&self, now: Instant) -> bool {
        let second = self
            .0
            .take()
            .is_some_and(|first| now.saturating_duration_since(first) <= DOUBLE_PRESS);
        if !second {
            self.0.set(Some(now));
        }
        second
    }
}

struct Shared {
    live: Arc<Liveness>,
    presses: Presses,
    on_press: Box<dyn Fn(StopSignal)>,
}

impl Shared {
    fn pressed(&self, now: Instant) {
        let signal = if self.presses.is_second(now) {
            StopSignal::Stopped(self.live.stop())
        } else {
            // Already paused by the pointer or by this key: the epoch stays as it is.
            StopSignal::Paused(self.live.take_over().unwrap_or_else(|| self.live.current()))
        };
        (self.on_press)(signal);
    }
}

type OsStatus = i32;
type Opaque = NonNull<c_void>;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventKind {
    class: u32,
    kind: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Option<Opaque>;
    fn InstallEventHandler(
        target: Opaque,
        handler: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> OsStatus,
        count: usize,
        kinds: *const EventKind,
        data: *mut c_void,
        out: *mut Option<Opaque>,
    ) -> OsStatus;
    fn RemoveEventHandler(handler: Opaque) -> OsStatus;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: HotKeyId,
        target: Opaque,
        options: u32,
        out: *mut Option<Opaque>,
    ) -> OsStatus;
    fn UnregisterEventHotKey(key: Opaque) -> OsStatus;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> OsStatus;
}

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

const ESC: u32 = 53;
const OURS: HotKeyId = HotKeyId {
    signature: code(b"LSkE"),
    id: 1,
};
/// Tells Carbon to try the next handler. Other hotkeys of this app arrive here too.
const NOT_HANDLED: OsStatus = -9874;

/// Takes Esc away from every app while armed, so arm it only during a run.
///
/// The pointers inside also keep it on the main thread, where it was made.
pub struct StopKey {
    /// Kept alive for the handler, which holds a raw pointer to it.
    _shared: Rc<Shared>,
    handler: Opaque,
    armed: RefCell<Option<Opaque>>,
}

impl StopKey {
    /// `on_press` runs on the main thread, after work has been held or stopped. It must not drop
    /// this key.
    pub fn new(
        _: MainThreadMarker,
        live: Arc<Liveness>,
        on_press: impl Fn(StopSignal) + 'static,
    ) -> Result<Self, ControlError> {
        let shared = Rc::new(Shared {
            live,
            presses: Presses::default(),
            on_press: Box::new(on_press),
        });
        let kinds = [EventKind {
            class: code(b"keyb"),
            kind: 5,
        }];
        let mut handler = None;
        // SAFETY: on the main thread. `shared` lives until the handler is removed in `drop`, and
        // `kinds` is copied.
        let status = unsafe {
            let target = GetApplicationEventTarget().ok_or_else(|| failed(0))?;
            InstallEventHandler(
                target,
                on_event,
                kinds.len(),
                kinds.as_ptr(),
                Rc::as_ptr(&shared).cast_mut().cast(),
                &mut handler,
            )
        };
        let handler = handler
            .filter(|_| status == 0)
            .ok_or_else(|| failed(status))?;
        Ok(Self {
            _shared: shared,
            handler,
            armed: RefCell::new(None),
        })
    }

    pub fn arm(&self) -> Result<(), ControlError> {
        let mut armed = self.armed.borrow_mut();
        if armed.is_some() {
            return Ok(());
        }
        let mut key = None;
        // SAFETY: the key cannot leave the main thread, and `key` is a valid out pointer.
        let status = unsafe {
            RegisterEventHotKey(
                ESC,
                0,
                OURS,
                GetApplicationEventTarget().ok_or_else(|| failed(0))?,
                0,
                &mut key,
            )
        };
        *armed = Some(key.filter(|_| status == 0).ok_or_else(|| failed(status))?);
        Ok(())
    }

    pub fn disarm(&self) {
        if let Some(key) = self.armed.borrow_mut().take() {
            // SAFETY: `key` came from a successful registration and is given up exactly once.
            unsafe { UnregisterEventHotKey(key) };
        }
    }

    pub fn is_armed(&self) -> bool {
        self.armed.borrow().is_some()
    }
}

impl Drop for StopKey {
    fn drop(&mut self) {
        self.disarm();
        // SAFETY: the handler was installed in `new` and is removed exactly once.
        unsafe { RemoveEventHandler(self.handler) };
    }
}

fn failed(status: OsStatus) -> ControlError {
    ControlError::Failed {
        message: format!("could not set up Esc as the stop key (error {status})"),
    }
}

/// Carbon calls this on the main thread.
unsafe extern "C" fn on_event(
    _next: *mut c_void,
    event: *mut c_void,
    data: *mut c_void,
) -> OsStatus {
    let mut id = HotKeyId::default();
    // SAFETY: `event` is the live event for this call, and the size passed is that of `id`.
    let status = unsafe {
        GetEventParameter(
            event,
            code(b"----"),
            code(b"hkid"),
            std::ptr::null_mut(),
            size_of::<HotKeyId>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != 0 || id != OURS {
        return NOT_HANDLED;
    }
    // SAFETY: `data` is the `Shared` that `StopKey` keeps alive until this handler is removed.
    let shared = unsafe { &*data.cast::<Shared>() };
    // A panic must not unwind into Carbon. The run is already held at this point.
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        shared.pressed(Instant::now())
    }))
    .is_err()
    {
        shared.live.stop();
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Guard;

    #[test]
    fn one_press_pauses_and_a_quick_second_one_stops() {
        let live = Arc::new(Liveness::new());
        let running = live.begin();
        let signals = Rc::new(RefCell::new(vec![]));
        let seen = signals.clone();
        let shared = Shared {
            live: live.clone(),
            presses: Presses::default(),
            on_press: Box::new(move |s| seen.borrow_mut().push(s)),
        };
        let t = Instant::now();
        shared.pressed(t);
        assert_eq!(live.check(running), Err(ControlError::UserTakeover));
        shared.pressed(t + Duration::from_millis(300));
        assert_eq!(live.check(live.current()), Err(ControlError::Cancelled));
        assert!(matches!(
            signals.borrow()[..],
            [StopSignal::Paused(_), StopSignal::Stopped(_)]
        ));
    }

    #[test]
    fn slow_presses_and_a_third_press_start_over() {
        let presses = Presses::default();
        let t = Instant::now();
        assert!(!presses.is_second(t));
        assert!(!presses.is_second(t + Duration::from_millis(900)));
        assert!(presses.is_second(t + Duration::from_millis(1200)));
        assert!(!presses.is_second(t + Duration::from_millis(1300)));
    }
}
