//! How long Tip shows a step before doing it.

use super::cues::is_pat;
use contract::{ControlError, Effect, Epoch, Guard, Point};
use policy::{Execute, Permit};
use std::{
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};

/// How often a stop is looked for while waiting.
const LOOK: Duration = Duration::from_millis(10);
/// The aim is published just before the step runs, by another thread.
const ARRIVES: Duration = Duration::from_millis(25);
/// The mitt needs up to 0.42 s to arrive.
pub const SHOWN: Duration = Duration::from_millis(430);

/// What of the next step is to be seen on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Aim {
    #[default]
    Nothing,
    At,
    /// Something is picked up and put down here.
    Carry(Point),
}

/// Moves the mitt to this point, as the drag below it moves.
pub type Carry = Box<dyn Fn(Point) + Send + Sync>;

/// Waits before each step, and gives way at once to a stop, new words or the person's hand.
pub struct Paced {
    inner: Arc<dyn Execute>,
    guard: Arc<dyn Guard>,
    /// How long a step that has a target is shown first.
    shown: Duration,
    aim: Mutex<Aim>,
    /// The next step was waited for, maybe for hours, and has to come at once.
    hurry: AtomicBool,
    carry: Carry,
    /// Told at the moment of a click or a key press.
    pat: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Paced {
    /// `carry` is called at the moment in which a drag begins.
    pub fn new(
        inner: Arc<dyn Execute>,
        guard: Arc<dyn Guard>,
        shown: Duration,
        carry: Carry,
    ) -> Self {
        Self {
            inner,
            guard,
            shown,
            aim: Mutex::default(),
            hurry: AtomicBool::new(false),
            carry,
            pat: OnceLock::new(),
        }
    }

    /// To be told of every click and key press, just before it. Only once.
    pub fn on_pat(&self, tell: impl Fn() + Send + Sync + 'static) {
        let _ = self.pat.set(Box::new(tell));
    }

    /// Where the step that is about to run was shown on screen.
    pub fn aim(&self, aim: Aim) {
        *self.aim.lock().unwrap_or_else(PoisonError::into_inner) = aim;
    }

    /// Whether the next step is to come without being shown first.
    pub fn hurry(&self, hurry: bool) {
        self.hurry.store(hurry, SeqCst);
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
        let epoch = permit.epoch();
        self.wait(ARRIVES, epoch)?;
        // Used up, because a click that was waited for comes without an aim of its own.
        let aim = std::mem::take(&mut *self.aim.lock().unwrap_or_else(PoisonError::into_inner));
        let is_urgent = self.hurry.swap(false, SeqCst);
        // A step without a target, such as a shortcut, has nothing to look at.
        if aim != Aim::Nothing && !is_urgent {
            self.wait(self.shown, epoch)?;
        }
        if let Aim::Carry(to) = aim {
            (self.carry)(to);
        }
        if let Some(pat) = self.pat.get()
            && is_pat(permit.input())
        {
            pat();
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
    use std::sync::atomic::AtomicU32;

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

    fn timed(shown: Duration, aimed: bool) -> Duration {
        let (live, hand) = (Arc::new(Liveness::new()), Arc::new(Hand::default()));
        let paced = Paced::new(hand.clone(), live.clone(), shown, Box::new(|_| {}));
        paced.aim(if aimed { Aim::At } else { Aim::Nothing });
        let permit = permit(live.begin());
        let started = Instant::now();
        paced.execute(permit).unwrap();
        assert_eq!(hand.0.load(SeqCst), 1);
        started.elapsed()
    }

    #[test]
    fn only_a_step_with_a_target_is_shown_first() {
        assert!(timed(Duration::ZERO, true) < SHOWN);
        assert!(timed(SHOWN, false) < SHOWN);
        assert!(timed(SHOWN, true) >= SHOWN);
    }

    #[test]
    fn what_was_waited_for_comes_at_once_and_only_that() {
        let live = Arc::new(Liveness::new());
        let paced = Paced::new(
            Arc::new(Hand::default()),
            live.clone(),
            SHOWN,
            Box::new(|_| {}),
        );
        paced.hurry(true);
        let took = || {
            paced.aim(Aim::At);
            let permit = permit(live.begin());
            let started = Instant::now();
            paced.execute(permit).unwrap();
            started.elapsed()
        };
        assert!(took() < SHOWN);
        assert!(took() >= SHOWN);
    }

    #[test]
    fn the_mitt_carries_from_the_moment_in_which_the_drag_begins() {
        let (live, carried) = (Arc::new(Liveness::new()), Arc::new(Mutex::new(Vec::new())));
        let seen = carried.clone();
        let paced = Paced::new(
            Arc::new(Hand::default()),
            live.clone(),
            SHOWN,
            Box::new(move |to| seen.lock().unwrap().push((to, Instant::now()))),
        );
        let to = Point { x: 3.0, y: 4.0 };
        let started = Instant::now();
        paced.aim(Aim::Carry(to));
        for _ in 0..2 {
            paced.execute(permit(live.begin())).unwrap();
        }
        let carried = carried.lock().unwrap();
        let [(there, when)] = carried[..] else {
            panic!("{carried:?}");
        };
        assert_eq!(there, to);
        assert!(when - started >= SHOWN, "not before the mitt is there");
        paced.aim(Aim::Carry(to));
        let old = permit(live.begin());
        live.stop();
        drop(carried);
        assert!(paced.execute(old).is_err());
    }

    /// A text that arrives in pieces is one step. Only the first piece has an aim.
    #[test]
    fn only_the_first_piece_of_a_text_is_shown_at_leisure() {
        let live = Arc::new(Liveness::new());
        let paced = Paced::new(
            Arc::new(Hand::default()),
            live.clone(),
            SHOWN,
            Box::new(|_| {}),
        );
        let took = |is_first: bool| {
            paced.aim(Aim::Nothing);
            if is_first {
                paced.aim(Aim::At);
            }
            let permit = permit(live.begin());
            let started = Instant::now();
            paced.execute(permit).unwrap();
            started.elapsed()
        };
        assert!(took(true) >= SHOWN);
        assert!(took(false) < SHOWN, "more of the same text");
        assert!(took(true) >= SHOWN, "the next step");
    }

    #[test]
    fn a_stop_during_the_wait_wins_at_once() {
        let (live, hand) = (Arc::new(Liveness::new()), Arc::new(Hand::default()));
        let paced = Paced::new(hand.clone(), live.clone(), SHOWN, Box::new(|_| {}));
        paced.aim(Aim::At);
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
