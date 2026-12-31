//! Control twice calls Tip. The owner: "the shift+control+space bind is wayyy too long, should be something like double-tap
//! control". macOS takes no modifier alone for a shortcut, so this asks for the state of the keys, which needs no permission
//! and takes about a microsecond.

use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// The first tap is no longer than this, and the second begins no later after it.
const TAP: Duration = Duration::from_millis(300);
const GAP: Duration = Duration::from_millis(350);
/// How often to look: seldom while nothing is held, or nobody could rest.
const REST: Duration = Duration::from_millis(25);
const CLOSE: Duration = Duration::from_millis(8);
/// How often to ask whether anybody could call him this way. While nobody can, nothing else happens.
const ASK: Duration = Duration::from_secs(1);

static TIP_WORKS: AtomicBool = AtomicBool::new(false);

/// While he does, clicks spoil no tap, because they may be his own.
pub fn tip_works(works: bool) {
    TIP_WORKS.store(works, Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Pressed,
    Released,
}

/// What the hardware says at one moment.
#[derive(Clone, Copy)]
struct Look {
    /// Control and no other modifier.
    control: bool,
    any: bool,
    /// Counts every other key, click and turn of the wheel. A change means that Control was held for something.
    others: u32,
}

#[derive(Clone, Copy, Debug, Default)]
enum Taps {
    #[default]
    Idle,
    First(Instant, u32),
    Between(Instant, u32),
    Held,
    /// Not a tap. Waits until every modifier is up again.
    Spoilt,
}

impl Taps {
    fn step(&mut self, now: Instant, look: Look) -> Option<Edge> {
        let Look {
            control,
            any,
            others,
        } = look;
        let (next, edge) = match *self {
            Self::Idle | Self::Spoilt if !any => (Self::Idle, None),
            Self::Idle if control => (Self::First(now, others), None),
            Self::First(since, before) if others == before && now - since <= TAP => {
                if control {
                    return None;
                }
                (
                    if any {
                        Self::Spoilt
                    } else {
                        Self::Between(now, others)
                    },
                    None,
                )
            }
            Self::Between(since, before) if others == before && now - since <= GAP => {
                if !any {
                    return None;
                }
                if control {
                    (Self::Held, Some(Edge::Pressed))
                } else {
                    (Self::Spoilt, None)
                }
            }
            Self::Held if any => return None,
            Self::Held => (Self::Idle, Some(Edge::Released)),
            _ => (if any { Self::Spoilt } else { Self::Idle }, None),
        };
        *self = next;
        edge
    }

    /// Nothing is under way that a slower look could miss.
    fn is_at_rest(self) -> bool {
        matches!(self, Self::Idle | Self::Spoilt)
    }
}

/// When to look, and what to tell of it.
#[derive(Debug, Default)]
struct Watch {
    taps: Taps,
    is_on: bool,
    asked: Option<Instant>,
}

impl Watch {
    fn step(
        &mut self,
        now: Instant,
        is_wanted: impl Fn() -> bool,
        look: impl FnOnce() -> Look,
    ) -> Option<Edge> {
        if self.taps.is_at_rest() && self.asked.is_none_or(|asked| now - asked >= ASK) {
            self.asked = Some(now);
            self.is_on = is_wanted();
        }
        if !self.is_on {
            return None;
        }
        let edge = self.taps.step(now, look())?;
        // The screen may have been locked since. Whoever holds the key by then is still told of its release.
        (edge == Edge::Released || is_wanted()).then_some(edge)
    }

    fn pause(&self) -> Duration {
        match self.is_on {
            false => ASK,
            true if self.taps.is_at_rest() => REST,
            true => CLOSE,
        }
    }
}

fn look() -> Look {
    const STATE: CGEventSourceStateID = CGEventSourceStateID::HIDSystemState;
    let flags = CGEventSource::flags_state(STATE);
    let of = |flag| flags.contains(flag);
    let control = of(CGEventFlags::MaskControl);
    let more = [
        CGEventFlags::MaskShift,
        CGEventFlags::MaskAlternate,
        CGEventFlags::MaskCommand,
        CGEventFlags::MaskSecondaryFn,
    ];
    let more = more.into_iter().any(of);
    let count = |kind| CGEventSource::counter_for_event_type(STATE, kind);
    Look {
        control: control && !more,
        any: control || more,
        others: others(TIP_WORKS.load(Ordering::Relaxed), count),
    }
}

/// Tip's clicks count like those of the hardware. His keys go straight to an app and are not among these.
fn others(tip_works: bool, count: impl Fn(CGEventType) -> u32) -> u32 {
    let keys = count(CGEventType::KeyDown);
    if tip_works {
        return keys;
    }
    let touches = [
        CGEventType::LeftMouseDown,
        CGEventType::RightMouseDown,
        CGEventType::ScrollWheel,
    ];
    touches.into_iter().map(count).fold(keys, u32::wrapping_add)
}

/// Without this macOS slows a helper down that nobody looks at, and taps are lost. The Mac may still sleep.
struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Awake {
    fn begin() -> Self {
        Self(
            NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                ns_string!("Waits for Control twice"),
            ),
        )
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: this is what the beginning returned, and it ends once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
    }
}

/// Looks for as long as the app runs, and hardly at all while `is_wanted` says no. `tell` hears of both taps at the press of
/// the second one, and then of its release.
pub fn watch(
    is_wanted: impl Fn() -> bool + Send + 'static,
    tell: impl Fn(Edge) + Send + 'static,
) -> std::io::Result<()> {
    let run = move || {
        let (mut watch, mut awake) = (Watch::default(), None);
        loop {
            let ask = || autoreleasepool(|_| is_wanted());
            let edge = watch.step(Instant::now(), ask, look);
            if watch.is_on != awake.is_some() {
                awake = watch.is_on.then(Awake::begin);
            }
            if let Some(edge) = edge {
                tell(edge);
            }
            thread::sleep(watch.pause());
        }
    };
    thread::Builder::new()
        .name("taps".into())
        .spawn(run)
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    type History = [(u64, bool, bool, u32)];

    /// Each entry: from this millisecond on, whether Control is down, whether another modifier is, and how many other keys were pressed by then.
    fn edges(history: &History) -> Vec<Edge> {
        let (start, mut taps, mut all) = (Instant::now(), Taps::default(), vec![]);
        for ms in (0..3_000).step_by(8) {
            let (_, control, more, others) = *history.iter().rfind(|h| h.0 <= ms).unwrap();
            let look = Look {
                control: control && !more,
                any: control || more,
                others,
            };
            all.extend(taps.step(start + Duration::from_millis(ms), look));
        }
        all
    }
    const UP: bool = false;
    const DOWN: bool = true;

    #[test]
    fn two_clean_taps_call_him_and_the_second_can_be_held() {
        for (tap, gap) in [(40, 60), (90, 120), (200, 250), (280, 330)] {
            let (up, again) = (100 + tap, 100 + tap + gap);
            for held in [60, 1_500] {
                let history = [
                    (0, UP, false, 7),
                    (100, DOWN, false, 7),
                    (up, UP, false, 7),
                    (again, DOWN, false, 7),
                    (again + held, UP, false, 7),
                ];
                assert_eq!(
                    edges(&history),
                    [Edge::Pressed, Edge::Released],
                    "{tap} {gap} {held}"
                );
            }
        }
    }

    #[test]
    fn nothing_is_looked_at_while_nobody_can_call_him() {
        let (start, mut watch) = (Instant::now(), Watch::default());
        let asked = std::cell::Cell::new(0);
        let no = || {
            asked.set(asked.get() + 1);
            false
        };
        for ms in [0, 400, 1_000] {
            let now = start + Duration::from_millis(ms);
            assert_eq!(watch.step(now, no, || panic!("a look")), None);
            assert_eq!(watch.pause(), ASK);
        }
        assert_eq!(asked.get(), 2);
    }

    /// Two taps from the first moment on, with an answer for each time that somebody asks whether they are wanted.
    fn wanted(answers: &[bool]) -> Vec<Edge> {
        let (start, mut watch, mut all) = (Instant::now(), Watch::default(), vec![]);
        let left = std::cell::RefCell::new(answers.iter());
        for ms in (0..900).step_by(8) {
            let control = matches!(ms, 100..180 | 260..340);
            let look = || Look {
                control,
                any: control,
                others: 0,
            };
            let ask = || *left.borrow_mut().next().unwrap();
            all.extend(watch.step(start + Duration::from_millis(ms), ask, look));
            let is_quiet = matches!(ms, 0..100 | 340..);
            assert_eq!(watch.pause(), if is_quiet { REST } else { CLOSE }, "{ms}");
        }
        all
    }

    #[test]
    fn whoever_has_locked_the_screen_a_moment_ago_does_not_open_the_microphone() {
        assert_eq!(wanted(&[true, true]), [Edge::Pressed, Edge::Released]);
        // A release without a press means nothing to anybody.
        assert_eq!(wanted(&[true, false]), [Edge::Released]);
    }

    #[test]
    fn a_click_spoils_the_taps_only_if_it_cannot_be_his_own_and_a_key_always_does() {
        let count = |pressed| move |kind| u32::from(kind == pressed);
        let keys = CGEventType::KeyDown;
        for touch in [
            CGEventType::LeftMouseDown,
            CGEventType::RightMouseDown,
            CGEventType::ScrollWheel,
        ] {
            assert_eq!(others(false, count(touch)), 1);
            assert_eq!(others(true, count(touch)), 0);
        }
        assert_eq!([false, true].map(|t| others(t, count(keys))), [1, 1]);
    }

    #[test]
    fn nothing_else_does() {
        let all: [(&str, &History); 7] = [
            (
                "once",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, false, 0),
                    (180, UP, false, 0),
                ],
            ),
            (
                "too far apart",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, false, 0),
                    (180, UP, false, 0),
                    (700, DOWN, false, 0),
                    (780, UP, false, 0),
                ],
            ),
            (
                "held first",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, false, 0),
                    (600, UP, false, 0),
                    (700, DOWN, false, 0),
                    (780, UP, false, 0),
                ],
            ),
            (
                "Control-C twice",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, false, 0),
                    (150, DOWN, false, 1),
                    (200, UP, false, 1),
                    (300, DOWN, false, 1),
                    (350, DOWN, false, 2),
                    (400, UP, false, 2),
                ],
            ),
            (
                "a letter in between",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, false, 0),
                    (180, UP, false, 0),
                    (220, UP, false, 1),
                    (260, DOWN, false, 1),
                    (330, UP, false, 1),
                ],
            ),
            (
                "with Shift",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, true, 0),
                    (180, UP, false, 0),
                    (260, DOWN, true, 0),
                    (330, UP, false, 0),
                ],
            ),
            (
                "Shift comes later",
                &[
                    (0, UP, false, 0),
                    (100, DOWN, false, 0),
                    (150, DOWN, true, 0),
                    (200, UP, false, 0),
                    (260, DOWN, false, 0),
                    (330, UP, false, 0),
                ],
            ),
        ];
        for (what, history) in all {
            assert_eq!(edges(history), [], "{what}");
        }
    }
}
