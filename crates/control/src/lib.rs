//! Perception and input for the real Mac.
//!
//! [`Control`] implements [`contract::Perceive`], [`contract::Guard`] and [`policy::Execute`].
//! Its reads block, so call them away from the main thread. Nothing here shows a permission
//! prompt except the functions in [`permissions`] whose names start with `request`.

mod act;
mod apps;
mod ax;
mod capture;
mod control;
mod coords;
mod hand;
mod liveness;
mod marks;
mod ocr;
pub mod permissions;
mod pixels;
mod pointer;
mod process;
mod protected;
mod refs;
mod stop;
mod sys;
mod takeover;
mod text;
mod watch;
mod windows;

pub use control::Control;
pub use hand::carry_time;
pub use liveness::Liveness;
pub use marks::{Board, Placed, Words};
pub use objc2::MainThreadMarker;
pub use ocr::warm_up as warm_up_text_recognition;
pub use pointer::{Mitt, PointerOverlay};
pub use stop::{DOUBLE_PRESS, StopKey, StopSignal};
pub use takeover::TakeoverWatch;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Every guarded value here is valid between statements, so a panic elsewhere does not spoil it.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
