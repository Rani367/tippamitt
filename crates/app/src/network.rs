//! What kind of internet this Mac is on, as macOS tells it: whether there is any, and whether it costs the person
//! something, as a phone's does. Asks for no permission and sends nothing.

use block2::{Block, RcBlock};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{rc::Retained, runtime::NSObject};
use std::{sync::mpsc, time::Duration};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network {
    pub online: bool,
    /// Through a phone, or on a plan that counts. Also where the person has turned on Low Data Mode.
    pub costly: bool,
}

impl Default for Network {
    /// Until macOS has said something, nothing stands in the way.
    fn default() -> Self {
        Self {
            online: true,
            costly: false,
        }
    }
}

/// It usually takes a few milliseconds.
const FIRST_ANSWER: Duration = Duration::from_millis(500);

type OnPath = Block<dyn Fn(*mut NSObject)>;

/// `nw_path_status_satisfied`, and `nw_path_status_satisfiable`, for which a connection is made when it is needed.
const USABLE: [i32; 2] = [1, 3];

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> *mut NSObject;
    fn nw_path_monitor_set_queue(monitor: *mut NSObject, queue: &DispatchQueue);
    fn nw_path_monitor_set_update_handler(monitor: *mut NSObject, handler: &OnPath);
    fn nw_path_monitor_start(monitor: *mut NSObject);
    fn nw_path_monitor_cancel(monitor: *mut NSObject);
    fn nw_path_get_status(path: *mut NSObject) -> i32;
    fn nw_path_is_expensive(path: *mut NSObject) -> bool;
    fn nw_path_is_constrained(path: *mut NSObject) -> bool;
}

/// Watches for as long as it lives.
pub struct Monitor {
    monitor: Retained<NSObject>,
    _queue: DispatchRetained<DispatchQueue>,
}

// SAFETY: a path monitor may be used from any thread.
unsafe impl Send for Monitor {}
unsafe impl Sync for Monitor {}

impl Monitor {
    /// Waits a moment for the first answer, so that nothing is fetched before it. `None` if macOS does not offer it.
    pub fn start(tell: watch::Sender<Network>) -> Option<Self> {
        let (first, answer) = mpsc::channel();
        let queue = DispatchQueue::new("app.tippamitt.network", None);
        let handler = RcBlock::new(move |path: *mut NSObject| {
            // SAFETY: the path is valid while the handler runs.
            let now = unsafe {
                Network {
                    online: USABLE.contains(&nw_path_get_status(path)),
                    costly: nw_path_is_expensive(path) || nw_path_is_constrained(path),
                }
            };
            tell.send_if_modified(|before| std::mem::replace(before, now) != now);
            let _ = first.send(());
        });
        // SAFETY: the monitor is a retained object, the handler is copied by it, and it is started once.
        let monitor = unsafe {
            let monitor = Retained::from_raw(nw_path_monitor_create())?;
            let raw = Retained::as_ptr(&monitor).cast_mut();
            nw_path_monitor_set_queue(raw, &queue);
            nw_path_monitor_set_update_handler(raw, &handler);
            nw_path_monitor_start(raw);
            monitor
        };
        if answer.recv_timeout(FIRST_ANSWER).is_err() {
            tracing::warn!("macOS does not say what kind of internet there is");
        }
        Some(Self {
            monitor,
            _queue: queue,
        })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: cancelling is allowed at any time.
        unsafe { nw_path_monitor_cancel(Retained::as_ptr(&self.monitor).cast_mut()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_says_at_once_what_it_is_on() {
        let (tell, told) = watch::channel(Network::default());
        // Something that no Mac says, so that any answer is news.
        tell.send_replace(Network {
            online: false,
            costly: true,
        });
        let monitor = Monitor::start(tell).unwrap();
        let now = *told.borrow();
        assert!(now.online || !now.costly, "{now:?}");
        drop(monitor);
    }
}
