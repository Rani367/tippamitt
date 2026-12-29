//! Notices that the person is using the Mac, without any permission, by asking how long ago the
//! hardware last produced each kind of event.
//!
//! Events sent straight to an app do not count as hardware input (reported by cua-driver, MIT).
//! Events we post system-wide do, so those times are recorded and ignored.

use crate::{
    control::Control,
    hand::{Kind, OwnPosts, pointer},
    liveness::Liveness,
};
use contract::{ControlError, Epoch, Point};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType, CGMouseButton};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const EVERY: Duration = Duration::from_millis(20);
/// The key or click that started the run is still settling.
const GRACE: Duration = Duration::from_millis(150);
/// Points the pointer must travel. A nudged desk moves it less.
const TRAVEL: f64 = 6.0;
/// A pause this long starts a new movement, so slow drift never adds up.
const MOVE_PAUSE: Duration = Duration::from_millis(300);

/// What the hardware did last.
#[derive(Clone, Copy, Debug)]
struct Sample {
    now: Instant,
    /// Time since the last key, button and turn of the wheel.
    pressed: [Option<Duration>; 3],
    moved: Option<Duration>,
    pointer: Option<Point>,
}

/// Pure decision logic, fed with samples.
struct Detector {
    armed: Instant,
    travel: Option<Travel>,
}

struct Travel {
    from: Point,
    samples: u32,
    last_moved: Instant,
}

impl Detector {
    fn new(now: Instant) -> Self {
        Self {
            armed: now + GRACE,
            travel: None,
        }
    }

    /// True once the person has clearly pressed, scrolled or moved something.
    fn sees_person(&mut self, s: Sample, is_ours: impl Fn(Kind, Instant) -> bool) -> bool {
        let at = |kind, since: Option<Duration>| {
            since
                .and_then(|d| s.now.checked_sub(d))
                .filter(|t| *t >= self.armed && !is_ours(kind, *t))
        };
        let kinds = [Kind::Key, Kind::Button, Kind::Wheel];
        let mut pressed = kinds.into_iter().zip(s.pressed);
        if pressed.any(|(kind, since)| at(kind, since).is_some()) {
            return true;
        }
        let (Some(moved), Some(pointer)) = (at(Kind::Move, s.moved), s.pointer) else {
            // Nothing moved since the start, or the movement was ours.
            self.travel = None;
            return false;
        };
        match &mut self.travel {
            Some(t) if moved.saturating_duration_since(t.last_moved) <= MOVE_PAUSE => {
                if moved > t.last_moved {
                    t.last_moved = moved;
                    t.samples += 1;
                }
                t.samples >= 2 && (pointer.x - t.from.x).hypot(pointer.y - t.from.y) >= TRAVEL
            }
            _ => {
                self.travel = Some(Travel {
                    from: pointer,
                    samples: 1,
                    last_moved: moved,
                });
                false
            }
        }
    }
}

/// Time since the hardware last produced an event of one of these kinds.
fn latest(kinds: &[CGEventType]) -> Option<Duration> {
    let since = |kind: &CGEventType| {
        let seconds = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::HIDSystemState,
            *kind,
        );
        Duration::try_from_secs_f64(seconds).ok()
    };
    kinds.iter().filter_map(since).min()
}

/// Time since the hardware last did each of these things.
pub(crate) struct Since {
    pub key: Duration,
    pub button: Duration,
    pub wheel: Duration,
    pub moved: Duration,
}

pub(crate) fn since() -> Since {
    use CGEventType as E;
    let of = |kinds: &[E]| latest(kinds).unwrap_or(Duration::MAX);
    Since {
        key: of(&[E::KeyDown]),
        button: of(&[E::LeftMouseUp, E::LeftMouseDown, E::RightMouseDown]),
        wheel: of(&[E::ScrollWheel]),
        moved: of(&[E::MouseMoved]),
    }
}

/// Whether the left button is down right now.
pub(crate) fn is_pressed() -> bool {
    CGEventSource::button_state(CGEventSourceStateID::HIDSystemState, CGMouseButton::Left)
}

/// How long the person's hands have been still, first on the keys and then on the buttons and the wheel. Needs no
/// permission and says nothing about what was pressed.
pub(crate) fn stillness() -> (Duration, Duration) {
    use CGEventType as E;
    let touch = [E::LeftMouseDown, E::RightMouseDown, E::ScrollWheel];
    (
        latest(&[E::KeyDown]).unwrap_or(Duration::MAX),
        latest(&touch).unwrap_or(Duration::MAX),
    )
}

/// How often a button was let go since the Mac started. A count cannot miss a tap between two looks.
pub(crate) fn let_go(right: bool) -> u32 {
    let kind = if right {
        CGEventType::RightMouseUp
    } else {
        CGEventType::LeftMouseUp
    };
    CGEventSource::counter_for_event_type(CGEventSourceStateID::HIDSystemState, kind)
}

fn sample() -> Sample {
    use CGEventType as E;
    Sample {
        pressed: [
            latest(&[E::KeyDown]),
            latest(&[E::LeftMouseDown, E::RightMouseDown, E::OtherMouseDown]),
            latest(&[E::ScrollWheel]),
        ],
        moved: latest(&[E::MouseMoved, E::LeftMouseDragged, E::RightMouseDragged]),
        pointer: pointer(),
        now: Instant::now(),
    }
}

/// Watches while a run is active. Dropping it ends the watch.
pub struct TakeoverWatch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TakeoverWatch {
    /// `on_takeover` runs once per takeover, on the watch thread, after work has been held.
    pub fn start(
        control: &Control,
        live: Arc<Liveness>,
        on_takeover: impl Fn(Epoch) + Send + 'static,
    ) -> Result<Self, ControlError> {
        Self::run(control.own_posts.clone(), live, on_takeover)
    }

    fn run(
        own: Arc<OwnPosts>,
        live: Arc<Liveness>,
        on_takeover: impl Fn(Epoch) + Send + 'static,
    ) -> Result<Self, ControlError> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let watch = move || {
            let mut detector = Detector::new(Instant::now());
            while !stopped.load(SeqCst) {
                if detector.sees_person(sample(), |kind, t| own.explains(kind, t)) {
                    if let Some(epoch) = live.take_over() {
                        on_takeover(epoch);
                    }
                    // The same input must not end the run that the person resumes next.
                    detector = Detector::new(Instant::now());
                }
                std::thread::sleep(EVERY);
            }
        };
        let thread = std::thread::Builder::new()
            .name("takeover".into())
            .spawn(watch)
            .map_err(|e| ControlError::Failed {
                message: format!("could not watch for takeover: {e}"),
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for TakeoverWatch {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // `on_takeover` may drop the watch from its own thread, which must not wait for itself.
        if let Some(thread) = self
            .thread
            .take()
            .filter(|t| t.thread().id() != std::thread::current().id())
            && thread.join().is_err()
        {
            tracing::error!("the takeover watch ended unexpectedly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY: fn(Kind, Instant) -> bool = |_, _| false;
    const MS: fn(u64) -> Duration = Duration::from_millis;

    struct Script {
        start: Instant,
        detector: Detector,
    }

    impl Script {
        fn new() -> Self {
            let start = Instant::now() + Duration::from_secs(100);
            Self {
                start,
                detector: Detector::new(start),
            }
        }
        fn sample(&self, ms: u64, pressed: Option<u64>, moved: Option<u64>, x: f64) -> Sample {
            Sample {
                now: self.start + MS(ms),
                pressed: [None, pressed.map(MS), None],
                moved: moved.map(MS),
                pointer: Some(Point { x, y: 0.0 }),
            }
        }
        fn at(&mut self, ms: u64, pressed: Option<u64>, moved: Option<u64>, x: f64) -> bool {
            let s = self.sample(ms, pressed, moved, x);
            self.detector.sees_person(s, NOBODY)
        }
    }

    #[test]
    fn input_from_before_the_run_does_not_count() {
        let mut s = Script::new();
        assert!(!s.at(20, Some(500), Some(500), 0.0));
        assert!(
            !s.at(200, Some(100), None, 0.0),
            "the key that started the run"
        );
        assert!(s.at(400, Some(10), None, 0.0));
    }

    #[test]
    fn a_nudge_is_ignored_and_a_real_movement_is_not() {
        let mut s = Script::new();
        assert!(!s.at(300, None, Some(0), 0.0));
        assert!(!s.at(320, None, Some(0), 3.0));
        assert!(!s.at(340, None, Some(5), 5.0));
        assert!(s.at(360, None, Some(0), 9.0));
    }

    #[test]
    fn one_jump_is_not_enough_and_slow_drift_never_adds_up() {
        let mut s = Script::new();
        assert!(!s.at(300, None, Some(0), 0.0));
        assert!(!s.at(320, None, Some(20), 50.0), "no second movement yet");
        let mut s = Script::new();
        for i in 0..20 {
            assert!(!s.at(300 + i * 1000, None, Some(0), i as f64 * 4.0));
        }
    }

    #[test]
    fn our_own_system_wide_events_are_not_the_person() {
        let mut s = Script::new();
        let ours = s.start + MS(400);
        let is_ours = move |_: Kind, t: Instant| t >= ours - MS(10) && t <= ours + MS(60);
        let click = s.sample(410, Some(10), Some(10), 300.0);
        assert!(!s.detector.sees_person(click, is_ours));
        let later = s.sample(600, Some(20), None, 300.0);
        assert!(s.detector.sees_person(later, is_ours));
    }

    #[test]
    fn a_key_pressed_during_a_long_movement_of_ours_is_the_person() {
        let mut s = Script::new();
        let own = OwnPosts::default();
        for ms in (300..1_000).step_by(8) {
            own.record(s.start + MS(ms), Kind::Move);
        }
        own.record(s.start + MS(300), Kind::Button);
        let is_ours = |kind, t| own.explains(kind, t);
        // Our own moves and the press at the start.
        let quiet = Sample {
            now: s.start + MS(600),
            pressed: [None, Some(MS(300)), None],
            moved: Some(MS(4)),
            pointer: None,
        };
        assert!(!s.detector.sees_person(quiet, is_ours));
        for kind in 0..3 {
            let mut pressed = quiet.pressed;
            pressed[kind] = Some(MS(5));
            assert!(
                s.detector.sees_person(Sample { pressed, ..quiet }, is_ours),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_watch_ends_promptly_when_dropped() {
        // Reads idle times only. If someone uses this Mac during the test, that is reported
        // through `live` and does not affect the result.
        let watch = TakeoverWatch::run(Arc::default(), Arc::new(Liveness::new()), |_| {}).unwrap();
        std::thread::sleep(MS(60));
        let started = Instant::now();
        drop(watch);
        assert!(started.elapsed() < MS(200));
    }
}
