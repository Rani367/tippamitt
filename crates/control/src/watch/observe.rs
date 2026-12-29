//! What apps report about themselves. The callback reads nothing and only passes the word on.

use super::Teller;
use crate::ax::element::Element;
use contract::Notice;
use objc2_application_services::{AXError, AXObserver, AXUIElement};
use objc2_core_foundation::{CFRetained, CFRunLoop, CFString, kCFRunLoopDefaultMode};
use std::{cell::RefCell, ffi::c_void, ptr::NonNull, sync::Arc};

const CLOSED: &str = "AXUIElementDestroyed";
const HEARD: [&str; 9] = [
    "AXWindowCreated",
    "AXValueChanged",
    "AXTitleChanged",
    "AXFocusedWindowChanged",
    "AXSheetCreated",
    "AXMenuOpened",
    CLOSED,
    "AXApplicationHidden",
    "AXApplicationShown",
];

#[derive(Default)]
struct Heard {
    tellers: RefCell<Vec<Arc<Teller>>>,
    /// What is no longer there, for as long as it takes to compare it.
    closed: RefCell<Vec<Element>>,
}

/// Belongs to the thread that opened it.
pub(super) struct Ear {
    observer: CFRetained<AXObserver>,
    /// The callback points to this, so it stays where it is for as long as the observer is on the run loop.
    heard: Box<Heard>,
}

unsafe extern "C-unwind" fn callback(
    _: NonNull<AXObserver>,
    element: NonNull<AXUIElement>,
    notification: NonNull<CFString>,
    heard: *mut c_void,
) {
    // SAFETY: the pointer given to `add_notification`, which lives until the observer has left the run loop of this very
    // thread. It is only ever shared.
    let heard = unsafe { &*heard.cast_const().cast::<Heard>() };
    // SAFETY: macOS passes a live string and a live handle, also for an element that is gone.
    let (notification, element) = unsafe { (notification.as_ref(), element.as_ref()) };
    if notification.to_string() == CLOSED {
        heard.closed.borrow_mut().push(Element::of(element));
    }
    // A copy, because whoever is told may end the watch at once.
    let tellers = heard.tellers.borrow().clone();
    for teller in tellers {
        teller.say(Notice::Changed);
    }
}

impl Ear {
    /// `None` when the app reports nothing. Then there are still the other sources.
    pub fn open(pid: i32) -> Option<Self> {
        let mut observer: *mut AXObserver = std::ptr::null_mut();
        // SAFETY: `observer` is a valid out pointer that receives a +1 reference on success.
        let observer = unsafe {
            let code = AXObserver::create(pid, Some(callback), NonNull::from(&mut observer));
            if code != AXError::Success {
                return None;
            }
            CFRetained::from_raw(NonNull::new(observer)?)
        };
        let ear = Self {
            observer,
            heard: Box::default(),
        };
        let app = Element::app(pid);
        for name in HEARD {
            // Apps do not know every one of them. One that does not answer would only be waited for again.
            if ear.add(&app, name) == AXError::CannotComplete {
                break;
            }
        }
        // SAFETY: the source of a live observer, and an immutable constant exported by CoreFoundation.
        unsafe {
            CFRunLoop::current()?
                .add_source(Some(&ear.observer.run_loop_source()), kCFRunLoopDefaultMode);
        }
        Some(ear)
    }

    pub fn set(&self, tellers: Vec<Arc<Teller>>) {
        *self.heard.tellers.borrow_mut() = tellers;
    }

    /// Hear of the end of this very element. Not every app reports that for all of its elements by itself.
    pub fn mind(&self, element: &Element) {
        self.add(element, CLOSED);
    }

    fn add(&self, element: &Element, name: &'static str) -> AXError {
        let heard: *const Heard = &*self.heard;
        // SAFETY: `heard` lives as long as the observer, see `Drop`.
        unsafe {
            self.observer.add_notification(
                element.as_ax(),
                &CFString::from_static_str(name),
                heard.cast_mut().cast::<c_void>(),
            )
        }
    }

    /// What has gone since the last time somebody asked.
    pub fn closed(&self) -> Vec<Element> {
        self.heard.closed.take()
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        // SAFETY: as in `open`. After this no callback can come, so `heard` may go.
        unsafe {
            let source = self.observer.run_loop_source();
            source.invalidate();
        }
    }
}
