//! What the shortcut and Esc mean. Hold to talk and let go to send, or tap once to start and once more to send.
//! While Tip is asking, a tap moves the keyboard to the card instead, so an approval can be given without a mouse.

use contract::ui::Phase;
use std::time::{Duration, Instant};

/// Held at least this long, a press is "push to talk". Shorter, it is a tap.
pub const HOLD: Duration = Duration::from_millis(350);
/// Two presses of Esc within this time stop everything.
pub const DOUBLE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Listen,
    StopListening,
    /// Give the keyboard to the companion, without activating the app.
    Focus,
    /// Call [`Talk::still_held`] with this number after [`HOLD`].
    CheckLater(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    /// Started listening on the way down.
    Began(Instant),
    /// Listening was already on, so letting go ends it.
    Ends,
    /// Tip is asking. Not decided yet.
    Waiting(u64),
}

#[derive(Debug, Default)]
pub struct Talk {
    phase: Phase,
    /// We asked for listening and have not ended it.
    open: bool,
    press: Option<Press>,
    count: u64,
}

impl Talk {
    /// Follows what really happens, for example when a turn ends by itself after a silence.
    pub fn phase(&mut self, phase: Phase) {
        if phase == Phase::Listening {
            self.open = true;
        } else if self.phase == Phase::Listening
            || matches!(phase, Phase::Resting | Phase::Done | Phase::Stuck)
        {
            // The second case is a microphone that never opened.
            self.open = false;
        }
        self.phase = phase;
    }

    /// Practice has no phases. Tells whether the microphone is open for it.
    pub fn practice(&mut self, listening: bool) {
        self.open = listening;
    }

    pub fn press(&mut self, now: Instant) -> Option<Act> {
        if self.press.is_some() {
            return None; // Key repeat.
        }
        if self.open {
            self.press = Some(Press::Ends);
            return None;
        }
        if self.phase == Phase::Asking {
            self.count += 1;
            self.press = Some(Press::Waiting(self.count));
            return Some(Act::CheckLater(self.count));
        }
        self.open = true;
        self.press = Some(Press::Began(now));
        Some(Act::Listen)
    }

    pub fn still_held(&mut self, count: u64, now: Instant) -> Option<Act> {
        if self.press != Some(Press::Waiting(count)) {
            return None;
        }
        self.open = true;
        // Already past the hold time, so letting go ends it.
        self.press = Some(Press::Began(now.checked_sub(HOLD).unwrap_or(now)));
        Some(Act::Listen)
    }

    pub fn release(&mut self, now: Instant) -> Option<Act> {
        match self.press.take()? {
            Press::Waiting(_) => Some(Act::Focus),
            Press::Began(at) if now.duration_since(at) < HOLD => Some(Act::Focus),
            Press::Began(_) | Press::Ends => {
                let was_open = std::mem::take(&mut self.open);
                was_open.then_some(Act::StopListening)
            }
        }
    }
}

/// Esc is only watched while Tip is listening or working. The rest of the time it belongs to the other apps.
pub fn watches_escape(phase: Phase) -> bool {
    matches!(phase, Phase::Listening | Phase::Thinking | Phase::Driving)
}

#[derive(Debug, Default)]
pub struct Escape(Option<Instant>);

impl Escape {
    /// True when this press is the second of two.
    pub fn press(&mut self, now: Instant) -> bool {
        match self.0.take() {
            Some(first) if now.duration_since(first) <= DOUBLE => true,
            _ => {
                self.0 = Some(now);
                false
            }
        }
    }

    /// A second press would still count.
    pub fn is_waiting(&self, now: Instant) -> bool {
        self.0
            .is_some_and(|first| now.duration_since(first) <= DOUBLE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn hold_talks_until_let_go() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert_eq!(talk.press(t), Some(Act::Listen));
        talk.phase(Phase::Listening);
        assert_eq!(talk.press(t + ms(200)), None, "key repeat");
        assert_eq!(talk.release(t + ms(2_000)), Some(Act::StopListening));
    }

    #[test]
    fn tap_starts_and_the_next_tap_sends() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert_eq!(talk.press(t), Some(Act::Listen));
        assert_eq!(
            talk.release(t + ms(80)),
            Some(Act::Focus),
            "typing works just as well"
        );
        talk.phase(Phase::Listening);
        assert_eq!(talk.press(t + ms(3_000)), None);
        assert_eq!(talk.release(t + ms(3_060)), Some(Act::StopListening));
        talk.phase(Phase::Thinking);
        assert_eq!(
            talk.press(t + ms(9_000)),
            Some(Act::Listen),
            "speaking up while Tip works"
        );
    }

    #[test]
    fn two_quick_taps_work_before_the_microphone_reports_back() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        talk.press(t);
        talk.release(t + ms(50));
        talk.press(t + ms(150));
        assert_eq!(talk.release(t + ms(200)), Some(Act::StopListening));
    }

    #[test]
    fn a_turn_that_ends_by_itself_is_not_ended_twice() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        talk.press(t);
        talk.phase(Phase::Listening);
        talk.phase(Phase::Thinking);
        assert_eq!(talk.release(t + ms(4_000)), None);
        assert_eq!(talk.press(t + ms(5_000)), Some(Act::Listen));
    }

    #[test]
    fn a_microphone_that_fails_to_open_does_not_swallow_the_next_press() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        talk.press(t);
        talk.release(t + ms(50));
        talk.phase(Phase::Stuck);
        assert_eq!(talk.press(t + ms(2_000)), Some(Act::Listen));
    }

    #[test]
    fn practice_can_be_started_again_after_it_ends_by_itself() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert_eq!(talk.press(t), Some(Act::Listen));
        talk.release(t + ms(50));
        talk.practice(true);
        talk.practice(false);
        assert_eq!(talk.press(t + ms(2_000)), Some(Act::Listen));
    }

    #[test]
    fn while_asking_a_tap_focuses_and_a_hold_talks() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        talk.phase(Phase::Asking);
        assert_eq!(talk.press(t), Some(Act::CheckLater(1)));
        assert_eq!(talk.release(t + ms(90)), Some(Act::Focus));
        assert_eq!(
            talk.still_held(1, t + HOLD),
            None,
            "the tap was already over"
        );

        assert_eq!(talk.press(t + ms(1_000)), Some(Act::CheckLater(2)));
        assert_eq!(
            talk.still_held(1, t + ms(1_001)),
            None,
            "a timer from the earlier press"
        );
        assert_eq!(talk.still_held(2, t + ms(1_350)), Some(Act::Listen));
        assert_eq!(talk.release(t + ms(1_400)), Some(Act::StopListening));
    }

    #[test]
    fn esc_needs_two_presses_close_together() {
        let (mut esc, t) = (Escape::default(), Instant::now());
        assert!(!esc.press(t));
        assert!(
            !esc.press(t + ms(900)),
            "too slow counts as a new first press"
        );
        assert!(esc.press(t + ms(1_200)));
        assert!(!esc.is_waiting(t + ms(1_200)));
        assert!(!esc.press(t + ms(1_300)), "the pair is used up");
        assert!(esc.is_waiting(t + ms(1_500)) && !esc.is_waiting(t + ms(1_900)));
    }

    #[test]
    fn esc_is_left_alone_when_tip_is_not_working() {
        for phase in [
            Phase::Resting,
            Phase::Asking,
            Phase::Yielded,
            Phase::Done,
            Phase::Stuck,
        ] {
            assert!(!watches_escape(phase));
        }
    }
}
