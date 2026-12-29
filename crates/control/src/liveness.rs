//! The epoch counter and the reason work was interrupted, in one atomic word.
//!
//! Keeping both in one word means a check can never see the new epoch with the old reason.

use contract::{ControlError, Epoch, Guard};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

const HOLD_BITS: u32 = 2;
const HOLD_MASK: u64 = (1 << HOLD_BITS) - 1;
const RUNNING: u64 = 0;
const TAKEN_OVER: u64 = 1;
const STOPPED: u64 = 2;

/// Shared by the executor, the takeover watch, the stop key and the harness.
#[derive(Debug, Default)]
pub struct Liveness(AtomicU64);

impl Liveness {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current(&self) -> Epoch {
        Epoch(self.0.load(SeqCst) >> HOLD_BITS)
    }

    /// Start new work: new speech, or the person chose to resume. Older work is now stale.
    pub fn begin(&self) -> Epoch {
        self.bump(|_| Some(RUNNING))
            .unwrap_or_else(|| self.current())
    }

    /// Adopt an epoch counted elsewhere. Refused unless it is newer than the current one, so a
    /// late caller cannot undo a stop.
    pub fn begin_at(&self, epoch: Epoch) -> bool {
        let next = (epoch.0 << HOLD_BITS) | RUNNING;
        self.0
            .try_update(SeqCst, SeqCst, |state| {
                (epoch.0 > state >> HOLD_BITS).then_some(next)
            })
            .is_ok()
    }

    /// Everything in flight is dropped. Wins over a takeover.
    pub fn stop(&self) -> Epoch {
        self.bump(|hold| (hold != STOPPED).then_some(STOPPED))
            .unwrap_or_else(|| self.current())
    }

    /// The person is using the Mac. `None` when work was already held, so one takeover is
    /// reported once.
    pub fn take_over(&self) -> Option<Epoch> {
        self.bump(|hold| (hold == RUNNING).then_some(TAKEN_OVER))
    }

    fn bump(&self, next_hold: impl Fn(u64) -> Option<u64>) -> Option<Epoch> {
        let step = |state: u64| {
            next_hold(state & HOLD_MASK)
                .map(|hold| (((state >> HOLD_BITS) + 1) << HOLD_BITS) | hold)
        };
        self.0
            .try_update(SeqCst, SeqCst, step)
            .ok()
            .map(|old| Epoch((old >> HOLD_BITS) + 1))
    }
}

impl Guard for Liveness {
    fn begin(&self) -> Epoch {
        Liveness::begin(self)
    }

    fn stop(&self) -> Epoch {
        Liveness::stop(self)
    }

    fn check(&self, epoch: Epoch) -> Result<(), ControlError> {
        let state = self.0.load(SeqCst);
        match state & HOLD_MASK {
            TAKEN_OVER => Err(ControlError::UserTakeover),
            RUNNING if state >> HOLD_BITS == epoch.0 => Ok(()),
            _ => Err(ControlError::Cancelled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_and_newer_epochs_are_both_refused() {
        let live = Liveness::new();
        let first = live.begin();
        assert_eq!(live.check(first), Ok(()));
        let second = live.begin();
        assert_eq!(live.check(first), Err(ControlError::Cancelled));
        assert_eq!(live.check(second), Ok(()));
        assert_eq!(
            live.check(Epoch(second.0 + 1)),
            Err(ControlError::Cancelled)
        );
    }

    #[test]
    fn a_hold_blocks_even_the_epoch_it_created() {
        let live = Liveness::new();
        live.begin();
        let held = live.take_over().unwrap();
        assert_eq!(live.check(held), Err(ControlError::UserTakeover));
        assert_eq!(live.take_over(), None, "one takeover is reported once");
        let stopped = live.stop();
        assert!(stopped > held);
        assert_eq!(live.check(stopped), Err(ControlError::Cancelled));
        assert_eq!(live.take_over(), None, "a takeover must not replace a stop");
        assert_eq!(live.stop(), stopped);
        let resumed = live.begin();
        assert_eq!(live.check(resumed), Ok(()));
    }

    #[test]
    fn an_adopted_epoch_cannot_undo_a_stop() {
        let live = Liveness::new();
        assert!(live.begin_at(Epoch(5)));
        let stopped = live.stop();
        assert!(!live.begin_at(Epoch(5)));
        assert!(!live.begin_at(stopped));
        assert_eq!(live.check(stopped), Err(ControlError::Cancelled));
        assert!(live.begin_at(Epoch(stopped.0 + 1)));
    }

    #[test]
    fn concurrent_bumps_never_share_an_epoch() {
        let live = Liveness::new();
        let mut seen: Vec<_> = std::thread::scope(|s| {
            let threads: Vec<_> = (0..8)
                .map(|_| s.spawn(|| (0..500).map(|_| live.begin().0).collect::<Vec<_>>()))
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap())
                .collect()
        });
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 4000);
    }
}
