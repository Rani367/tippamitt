//! How long ago the person used the keys and the mouse. Asks the hardware, needs no permission, and never says what was
//! pressed.
//!
//! Nothing here stops the work. Tip once let go by himself as soon as a hand seemed to be on the Mac, and it was wrong
//! again and again: "It still says you have the mouse every 2 seconds, even when my hands are not even on my laptop." He
//! stops when he is told to.

use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType, CGMouseButton};
use std::time::Duration;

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
