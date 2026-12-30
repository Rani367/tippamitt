//! Notices that the person is using the Mac, without any permission, by asking how long ago the
//! hardware last produced each kind of event.
//!
//! Only a key and a click count. Moving the mouse and scrolling are what people do while they watch, and Tip works without
//! the pointer. The owner, after the first days with him: "make it not stop when moving the mouse, it's so annoying".
//!
//! Events sent straight to an app do not count as hardware input (reported by cua-driver, MIT).
//! Events we post system-wide do, so those times are recorded and ignored.

use crate::{
    control::Control,
    hand::{Kind, OwnPosts},
    liveness::Liveness,
};
use contract::{ControlError, Epoch};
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
/// What the hardware did last.
#[derive(Clone, Copy, Debug)]
struct Sample {
    now: Instant,
    /// Time since the last key and the last press of a button.
    pressed: [Option<Duration>; 2],
}

/// Pure decision logic, fed with samples.
struct Detector {
    armed: Instant,
}

impl Detector {
    fn new(now: Instant) -> Self {
        Self { armed: now + GRACE }
    }

    /// True once the person has pressed something.
    fn sees_person(&self, s: Sample, is_ours: impl Fn(Kind, Instant) -> bool) -> bool {
        let kinds = [Kind::Key, Kind::Button];
        kinds.into_iter().zip(s.pressed).any(|(kind, since)| {
            since
                .and_then(|d| s.now.checked_sub(d))
                .is_some_and(|t| t >= self.armed && !is_ours(kind, t))
        })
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
        ],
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

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn start() -> Instant {
        Instant::now() + Duration::from_secs(100)
    }

    /// `key` and `button` are how long ago they were pressed.
    fn seen(start: Instant, at: u64, key: Option<u64>, button: Option<u64>) -> bool {
        let pressed = [key, button].map(|d| d.map(MS));
        let now = start + MS(at);
        Detector::new(start).sees_person(Sample { now, pressed }, |_, _| false)
    }

    #[test]
    fn a_key_and_a_click_are_the_person() {
        let start = start();
        assert!(seen(start, 400, Some(10), None));
        assert!(seen(start, 400, None, Some(10)));
        assert!(!seen(start, 400, None, None));
    }

    #[test]
    fn input_from_before_the_run_does_not_count() {
        let start = start();
        assert!(!seen(start, 20, Some(500), Some(500)));
        let that_began_it = seen(start, 200, None, Some(100));
        assert!(!that_began_it);
    }

    #[test]
    fn our_own_system_wide_events_are_not_the_person() {
        let start = start();
        let (own, detector) = (OwnPosts::default(), Detector::new(start));
        own.record(start + MS(300), Kind::Button);
        let is_ours = |kind, t| own.explains(kind, t);
        let ours = Sample {
            now: start + MS(320),
            pressed: [None, Some(MS(10))],
        };
        assert!(!detector.sees_person(ours, is_ours));
        let key = Sample {
            pressed: [Some(MS(10)), Some(MS(10))],
            ..ours
        };
        assert!(
            detector.sees_person(key, is_ours),
            "in the middle of a drag"
        );
        let later = Sample {
            now: start + MS(900),
            pressed: [None, Some(MS(20))],
        };
        assert!(detector.sees_person(later, is_ours));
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
