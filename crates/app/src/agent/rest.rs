//! When nobody has needed Tip for a while, what he holds in memory goes back to the Mac.
//!
//! Everything that needs him is told here, and [`follow`] acts on it. Nothing wakes up while he rests.

use std::{
    future::Future,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep_until},
};

/// People who go on do so within a few minutes, and must not wait again. Coming back takes a few seconds, most of which
/// pass while the person speaks. Holding on takes up to 20 GB from everything else on the Mac.
pub const PATIENCE: Duration = Duration::from_secs(10 * 60);
/// The same when the Mac is short of memory. Somebody who turns to Tip needs a moment to begin to speak.
const SHORTLY: Duration = Duration::from_secs(10);

/// What the person sees or does that has to do with Tip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// He may do something in the background, such as waiting for a window.
    Nothing,
    /// A result or a problem is on the screen.
    Shown,
    /// He works, listens, teaches or waits for an answer.
    Busy,
}

#[derive(Debug)]
struct Now {
    need: Need,
    /// Questions that are being answered. Some come up while nothing is on the screen.
    questions: usize,
    /// When somebody last turned to him or left him.
    since: Instant,
    is_short: bool,
    /// Everything was given back, and nobody has needed him since.
    is_done: bool,
}

impl Now {
    /// When the memory may go. `None` until something changes.
    fn due(&self, patience: Duration) -> Option<Instant> {
        if self.is_done || self.questions > 0 {
            return None;
        }
        match self.need {
            Need::Busy => None,
            // It is only read, which needs nobody.
            Need::Nothing | Need::Shown if self.is_short => {
                Some(self.since + SHORTLY.min(patience))
            }
            Need::Shown => None,
            Need::Nothing => Some(self.since + patience),
        }
    }

    fn touch(&mut self) {
        (self.since, self.is_done) = (Instant::now(), false);
    }
}

pub struct Rest {
    me: Weak<Self>,
    patience: Duration,
    now: watch::Sender<Now>,
}

impl Rest {
    pub fn new(patience: Duration) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            patience,
            now: watch::Sender::new(Now {
                need: Need::Nothing,
                questions: 0,
                since: Instant::now(),
                is_short: false,
                is_done: false,
            }),
        })
    }

    /// Somebody turns to him.
    pub fn touch(&self) {
        self.now.send_modify(Now::touch);
    }

    /// May be told as often as wanted.
    pub fn need(&self, need: Need) {
        self.now.send_if_modified(|now| {
            let before = std::mem::replace(&mut now.need, need);
            if need == Need::Busy {
                now.is_done = false;
            }
            if need < before {
                now.since = Instant::now();
            }
            need != before
        });
    }

    /// Hold the answer to this for as long as a question is being answered.
    pub fn question(&self) -> Question {
        self.now.send_modify(|now| {
            now.touch();
            now.questions += 1;
        });
        Question(self.me.clone())
    }

    /// What macOS says about its memory.
    pub fn memory_is_short(&self, is_short: bool) {
        self.now
            .send_if_modified(|now| std::mem::replace(&mut now.is_short, is_short) != is_short);
    }

    pub fn is_short(&self) -> bool {
        self.now.borrow().is_short
    }

    /// Whether the memory may go at this moment.
    pub fn is_due(&self) -> bool {
        let due = self.now.borrow().due(self.patience);
        due.is_some_and(|at| at <= Instant::now())
    }

    async fn until_due(&self) {
        let mut changes = self.now.subscribe();
        loop {
            let due = changes.borrow_and_update().due(self.patience);
            let time = async {
                match due {
                    Some(at) => sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = time => return,
                // Never fails, because the sender is ours.
                _ = changes.changed() => {}
            }
        }
    }

    /// Unless somebody has turned to him meanwhile.
    fn is_done(&self) {
        let patience = self.patience;
        self.now.send_if_modified(|now| {
            let is_done = now.due(patience).is_some_and(|at| at <= Instant::now());
            now.is_done |= is_done;
            is_done
        });
    }
}

/// See [`Rest::question`].
pub struct Question(Weak<Rest>);

impl Drop for Question {
    fn drop(&mut self) {
        if let Some(rest) = self.0.upgrade() {
            rest.now.send_modify(|now| {
                now.questions -= 1;
                now.since = Instant::now();
            });
        }
    }
}

/// Runs for as long as the app. `give_back` looks once more at [`Rest::is_due`] before it takes anything away.
pub async fn follow<F: Future<Output = ()>>(rest: Arc<Rest>, give_back: impl Fn() -> F) {
    loop {
        rest.until_due().await;
        give_back().await;
        rest.is_done();
    }
}

#[cfg(test)]
mod tests;
