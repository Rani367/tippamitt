//! The one lock on the microphone.
//!
//! Somebody can choose to type only, and then no microphone is opened, whoever asks for one. Every [`AudioInput`] wants a
//! [`Leave`] before it opens, only [`Hearing::leave`] makes one, and not in this mode. So nothing can pass by accident: a
//! new way to a microphone does not compile without it.
//!
//! [`AudioInput`]: crate::AudioInput

use crate::VoiceError;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Leave to open a microphone, once and now.
#[derive(Debug)]
pub struct Leave(());

/// Whether the person speaks to the app, or only types. All copies are the same switch.
#[derive(Clone, Debug)]
pub struct Hearing(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    on: Mutex<bool>,
    changed: Condvar,
}

impl Hearing {
    pub fn new(on: bool) -> Self {
        Self(Arc::new(Inner {
            on: Mutex::new(on),
            changed: Condvar::new(),
        }))
    }

    /// From the moment this returns, nobody gets leave any more if it is off. [`VoiceSession::follow_hearing`] closes what
    /// is open, and lets go of what was loaded.
    ///
    /// [`VoiceSession::follow_hearing`]: crate::VoiceSession::follow_hearing
    pub fn set(&self, on: bool) {
        *self.lock() = on;
        self.0.changed.notify_all();
    }

    pub fn is_on(&self) -> bool {
        *self.lock()
    }

    pub fn leave(&self) -> Result<Leave, VoiceError> {
        self.is_on()
            .then_some(Leave(()))
            .ok_or(VoiceError::TypingOnly)
    }

    /// Sleeps for as long as it is off. For work that only makes sense for somebody who speaks, such as fetching a
    /// language.
    pub fn wait(&self) {
        let on = self.lock();
        let waited = self.0.changed.wait_while(on, |on| !*on);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.0.on.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread, time::Duration};

    #[test]
    fn every_copy_is_the_same_switch() {
        let hearing = Hearing::new(true);
        let copy = hearing.clone();
        assert!(copy.leave().is_ok());
        hearing.set(false);
        assert!(!copy.is_on());
        assert_eq!(copy.leave().unwrap_err(), VoiceError::TypingOnly);
    }

    #[test]
    fn whoever_waits_goes_on_when_somebody_speaks_again() {
        let hearing = Hearing::new(false);
        let copy = hearing.clone();
        let waiting = thread::spawn(move || copy.wait());
        thread::sleep(Duration::from_millis(30));
        assert!(!waiting.is_finished());
        hearing.set(true);
        waiting.join().unwrap();
    }
}
