//! The one lock on the microphone.
//!
//! The microphone can be off, because the person types or because macOS does not let us have it, and then none is opened,
//! whoever asks for one. Every [`AudioInput`] wants a [`Leave`] before it opens, only [`Hearing::leave`] makes one, and not
//! while it is off. So nothing can pass by accident: a new way to a microphone does not compile without it.
//!
//! [`AudioInput`]: crate::AudioInput

use crate::VoiceError;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Leave to open a microphone, once and now.
#[derive(Debug)]
pub struct Leave(());

/// Whether a microphone may be opened. All copies are the same switch.
#[derive(Clone, Debug)]
pub struct Hearing(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    now: Mutex<Now>,
    changed: Condvar,
}

#[derive(Debug)]
struct Now {
    is_on: bool,
    /// The person is typing at this moment, and what is said in the room is not for us.
    is_paused: bool,
}

impl Hearing {
    pub fn new(on: bool) -> Self {
        Self(Arc::new(Inner {
            now: Mutex::new(Now {
                is_on: on,
                is_paused: false,
            }),
            changed: Condvar::new(),
        }))
    }

    /// From the moment this returns, nobody gets leave any more if it is off. [`VoiceSession::follow_hearing`] closes what
    /// is open.
    ///
    /// [`VoiceSession::follow_hearing`]: crate::VoiceSession::follow_hearing
    pub fn set(&self, on: bool) {
        self.lock().is_on = on;
        self.0.changed.notify_all();
    }

    /// The same for as long as somebody types. Everything that only makes sense for somebody who speaks goes on meanwhile.
    pub fn pause(&self, on: bool) {
        self.lock().is_paused = on;
    }

    pub fn is_on(&self) -> bool {
        self.lock().is_on
    }

    /// It is on, and nobody is typing.
    pub fn may_open(&self) -> bool {
        let now = self.lock();
        now.is_on && !now.is_paused
    }

    pub fn leave(&self) -> Result<Leave, VoiceError> {
        self.may_open()
            .then_some(Leave(()))
            .ok_or(VoiceError::MicrophoneOff)
    }

    /// Sleeps for as long as it is off. For work that only makes sense for somebody who speaks, such as fetching a
    /// language.
    pub fn wait(&self) {
        let now = self.lock();
        let waited = self.0.changed.wait_while(now, |now| !now.is_on);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.0.now.lock().unwrap_or_else(PoisonError::into_inner)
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
        assert_eq!(copy.leave().unwrap_err(), VoiceError::MicrophoneOff);
    }

    #[test]
    fn nobody_gets_leave_while_somebody_types_whether_it_is_on_or_not() {
        for on in [true, false] {
            let hearing = Hearing::new(on);
            hearing.pause(true);
            assert!(!hearing.may_open() && hearing.leave().is_err());
            assert_eq!(hearing.is_on(), on, "that is another matter");
            hearing.pause(false);
            assert_eq!(hearing.leave().is_ok(), on);
        }
    }

    #[test]
    fn whoever_waits_goes_on_when_it_is_turned_on() {
        let hearing = Hearing::new(false);
        let copy = hearing.clone();
        let waiting = thread::spawn(move || copy.wait());
        thread::sleep(Duration::from_millis(30));
        assert!(!waiting.is_finished());
        hearing.set(true);
        waiting.join().unwrap();
    }
}
