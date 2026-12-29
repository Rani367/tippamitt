//! How long Tip shows a step before doing it.

use crate::settings::Pace;
use contract::{ControlError, Effect, Epoch, Guard};
use policy::{Execute, Permit};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};

/// How often a stop is looked for while waiting.
const LOOK: Duration = Duration::from_millis(10);
/// The aim is published just before the step runs, by another thread.
const ARRIVES: Duration = Duration::from_millis(25);
/// The mitt needs up to 0.42 s to arrive.
const SHOWN: Duration = Duration::from_millis(430);
const DELIBERATE: Duration = Duration::from_millis(1_300);

/// Waits before each step, and gives way at once to a stop, new words or the person's hand.
pub struct Paced {
    inner: Arc<dyn Execute>,
    guard: Arc<dyn Guard>,
    pace: Mutex<Pace>,
    /// The next step points at something on screen.
    aimed: AtomicBool,
    /// The step that was shown last, if there was no phase since. Zero for none.
    shown: AtomicU32,
    /// The next input is more of a step that is going on, as when a text arrives in pieces. It was shown already.
    goes_on: AtomicBool,
}

impl Paced {
    pub fn new(inner: Arc<dyn Execute>, guard: Arc<dyn Guard>, pace: Pace) -> Self {
        Self {
            inner,
            guard,
            pace: Mutex::new(pace),
            aimed: AtomicBool::new(false),
            shown: AtomicU32::new(0),
            goes_on: AtomicBool::new(false),
        }
    }

    /// A step begins, or `None` for whatever else ends one.
    pub fn begins(&self, step: Option<u32>) {
        let step = step.unwrap_or(0);
        let last = self.shown.swap(step, SeqCst);
        self.goes_on.store(step != 0 && last == step, SeqCst);
        self.aimed(false);
    }

    pub fn set(&self, pace: Pace) {
        *self.pace.lock().unwrap_or_else(PoisonError::into_inner) = pace;
    }

    /// Whether the step that is about to run was shown on screen.
    pub fn aimed(&self, aimed: bool) {
        self.aimed.store(aimed, SeqCst);
    }

    fn wait(&self, time: Duration, epoch: Epoch) -> Result<(), ControlError> {
        let end = Instant::now() + time;
        loop {
            self.guard.check(epoch)?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            thread::sleep(left.min(LOOK));
        }
    }
}

impl Execute for Paced {
    fn execute(&self, permit: Permit) -> Result<Effect, ControlError> {
        let (pace, epoch) = (
            *self.pace.lock().unwrap_or_else(PoisonError::into_inner),
            permit.epoch(),
        );
        self.wait(ARRIVES, epoch)?;
        match pace {
            _ if self.goes_on.load(SeqCst) => {}
            Pace::Deliberate => self.wait(DELIBERATE, epoch)?,
            // A step without a target, such as a shortcut, has nothing to look at.
            Pace::Balanced if self.aimed.load(SeqCst) => self.wait(SHOWN, epoch)?,
            Pace::Balanced | Pace::Fast => {}
        }
        self.inner.execute(permit)
    }

    fn release_all(&self) {
        self.inner.release_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{AppInfo, Input, Rect, Snapshot, WindowInfo, WindowRef};
    use control::Liveness;
    use policy::{Context, Gate, Verdict};

    #[derive(Default)]
    struct Hand(AtomicU32);

    impl Execute for Hand {
        fn execute(&self, _: Permit) -> Result<Effect, ControlError> {
            self.0.fetch_add(1, SeqCst);
            Ok(Effect::Unknown)
        }
        fn release_all(&self) {}
    }

    fn permit(epoch: Epoch) -> Permit {
        let app = AppInfo {
            bundle_id: "test.app".into(),
            name: "Test".into(),
            pid: 4_000_000,
        };
        let mut gate = Gate::default();
        gate.know_apps(std::slice::from_ref(&app));
        gate.begin_task("open Test", epoch);
        let snapshot = Snapshot {
            id: 1,
            app: app.clone(),
            window: WindowInfo {
                window: WindowRef(1),
                title: String::new(),
                frame: Rect::default(),
                modal: false,
            },
            focus: None,
            elements: vec![],
            partial: false,
            coverage: 1.0,
        };
        let facts = Context {
            app: &app,
            rule: policy::AppRule::Allow,
            snapshot: &snapshot,
            receiver: None,
        };
        let input = Input::OpenApp {
            bundle_id: app.bundle_id.clone(),
        };
        match gate.judge(input, &facts, epoch) {
            Verdict::Allow(permit) => permit,
            other => panic!("{other:?}"),
        }
    }

    fn timed(pace: Pace, aimed: bool) -> Duration {
        let (live, hand) = (Arc::new(Liveness::new()), Arc::new(Hand::default()));
        let paced = Paced::new(hand.clone(), live.clone(), pace);
        paced.aimed(aimed);
        let permit = permit(live.begin());
        let started = Instant::now();
        paced.execute(permit).unwrap();
        assert_eq!(hand.0.load(SeqCst), 1);
        started.elapsed()
    }

    #[test]
    fn each_pace_takes_its_time() {
        assert!(timed(Pace::Fast, true) < SHOWN);
        assert!(timed(Pace::Balanced, false) < SHOWN);
        assert!(timed(Pace::Balanced, true) >= SHOWN);
        assert!(timed(Pace::Deliberate, false) >= DELIBERATE);
    }

    #[test]
    fn only_the_first_piece_of_a_text_is_shown_at_leisure() {
        let live = Arc::new(Liveness::new());
        let paced = Paced::new(Arc::new(Hand::default()), live.clone(), Pace::Deliberate);
        let took = |step| {
            paced.begins(step);
            let permit = permit(live.begin());
            let started = Instant::now();
            paced.execute(permit).unwrap();
            started.elapsed()
        };
        assert!(took(Some(1)) >= DELIBERATE);
        assert!(took(Some(1)) < SHOWN, "more of the same text");
        assert!(took(Some(2)) >= DELIBERATE);
        // The first step of the next task has the same number.
        paced.begins(None);
        paced.begins(Some(2));
        assert!(!paced.goes_on.load(SeqCst));
    }

    #[test]
    fn a_stop_during_the_wait_wins_at_once() {
        let (live, hand) = (Arc::new(Liveness::new()), Arc::new(Hand::default()));
        let paced = Paced::new(hand.clone(), live.clone(), Pace::Deliberate);
        let permit = permit(live.begin());
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            live.stop();
        });
        let started = Instant::now();
        assert_eq!(paced.execute(permit), Err(ControlError::Cancelled));
        assert!(started.elapsed() < Duration::from_millis(400));
        assert_eq!(hand.0.load(SeqCst), 0, "nothing was sent");
        stopper.join().unwrap();
    }
}
