//! Control twice calls Tip. The owner: "the shift+control+space bind is wayyy too long, should be something like double-tap
//! control". macOS takes no modifier alone for a shortcut, so this asks for the state of the keys, which needs no permission
//! and takes less than a microsecond.

use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};
use std::time::{Duration, Instant};

/// The first tap is no longer than this, and the second begins no later after it.
const TAP: Duration = Duration::from_millis(300);
const GAP: Duration = Duration::from_millis(350);
/// How often to look: seldom while nothing is held, or nobody could rest.
const REST: Duration = Duration::from_millis(25);
const CLOSE: Duration = Duration::from_millis(8);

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

    fn is_at_rest(self) -> bool {
        matches!(self, Self::Idle)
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
    let others = [
        CGEventType::KeyDown,
        CGEventType::LeftMouseDown,
        CGEventType::RightMouseDown,
        CGEventType::ScrollWheel,
    ];
    let count = |kind| CGEventSource::counter_for_event_type(STATE, kind);
    Look {
        control: control && !more,
        any: control || more,
        others: others.into_iter().map(count).fold(0, u32::wrapping_add),
    }
}

/// Looks for as long as `tell` returns true. It hears of both taps at the press of the second one, and then of its release.
pub fn watch(mut tell: impl FnMut(Option<Edge>) -> bool + Send + 'static) -> std::io::Result<()> {
    let run = move || {
        // Without this macOS slows a helper down that nobody looks at, and taps are lost. The Mac may still sleep.
        let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
            NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
            ns_string!("Waits for Control twice"),
        );
        let mut taps = Taps::default();
        while tell(taps.step(Instant::now(), look())) {
            std::thread::sleep(if taps.is_at_rest() { REST } else { CLOSE });
        }
    };
    std::thread::Builder::new()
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
