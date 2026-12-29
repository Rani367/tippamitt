//! Holds messages for the companion while its panel comes on screen. A page that is not visible yet gets no frames,
//! so it would jump to its open state instead of growing out of the notch. Nothing could be seen earlier anyway.

use std::sync::{Mutex, MutexGuard, PoisonError};

type Message = Box<dyn FnOnce() -> bool + Send>;

#[derive(Default)]
struct Held {
    closed: bool,
    waiting: Vec<Message>,
}

#[derive(Default)]
pub struct Gate(Mutex<Held>);

impl Gate {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn close(&self) {
        self.lock().closed = true;
    }

    /// Sends now, or as soon as the gate opens. Returns what the message returned, or true while it waits.
    pub fn pass(&self, message: impl FnOnce() -> bool + Send + 'static) -> bool {
        let mut held = self.lock();
        if held.closed {
            held.waiting.push(Box::new(message));
            return true;
        }
        // Still locked, so a message cannot overtake those that are being let go.
        message()
    }

    pub fn open(&self) {
        let mut held = self.lock();
        held.closed = false;
        for message in std::mem::take(&mut held.waiting) {
            message();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn messages_wait_and_keep_their_order() {
        let (gate, seen) = (Gate::default(), Arc::new(Mutex::new(Vec::new())));
        let send = |n: i32| {
            let seen = seen.clone();
            gate.pass(move || {
                seen.lock().unwrap().push(n);
                n != 9
            })
        };
        assert!(send(1));
        gate.close();
        assert!(send(2) && send(3));
        assert_eq!(*seen.lock().unwrap(), [1]);
        gate.open();
        gate.open();
        assert!(!send(9), "a page that is gone is noticed again");
        assert_eq!(*seen.lock().unwrap(), [1, 2, 3, 9]);
    }
}
