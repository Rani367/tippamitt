use contract::{Notice, Tell};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::SeqCst},
};

/// Passes on what happens until nobody wants to hear it any more.
pub(super) struct Teller {
    tell: Tell,
    is_wanted: AtomicBool,
}

impl Teller {
    pub fn new(tell: Tell) -> Arc<Self> {
        Arc::new(Self {
            tell,
            is_wanted: AtomicBool::new(true),
        })
    }

    pub fn say(&self, notice: Notice) {
        if self.is_wanted.load(SeqCst) {
            (self.tell)(notice);
        }
    }

    pub fn hush(&self) {
        self.is_wanted.store(false, SeqCst);
    }
}
