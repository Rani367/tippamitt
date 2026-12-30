//! What the shortcut and Esc mean. Hold to talk for as long as you hold, or tap once to start and once more to send.
//! While Tip is asking, a tap moves the keyboard to the card instead, so an approval can be given without a mouse. While the
//! microphone is off, holding means nothing, and each press is one: he comes with a field that has the keyboard, or leaves.

use contract::ui::{Phase, UiCommand, UiEvent};
use std::time::{Duration, Instant};

/// Held at least this long, a press is "push to talk". Shorter, it is a tap.
pub const HOLD: Duration = Duration::from_millis(350);
/// Two presses of Esc within this time stop everything.
pub const DOUBLE: Duration = Duration::from_millis(500);

/// Whether this turns the microphone off, or on. Whatever the person types and sends turns it off, and only its button
/// turns it on.
pub fn turns_microphone_off(command: &UiCommand) -> Option<bool> {
    match command {
        UiCommand::Submit { .. } | UiCommand::Answer { .. } => Some(true),
        UiCommand::Microphone { on } => Some(!on),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Start, and call [`Talk::still_held`] with this number after [`HOLD`].
    Listen(u64),
    /// The key stays down, so only letting go ends what the person says. A pause does not.
    Hold,
    StopListening,
    /// Give the keyboard to the companion, without activating the app.
    Focus,
    /// Do nothing yet, and call [`Talk::still_held`] with this number after [`HOLD`].
    CheckLater(u64),
    /// Come with a field that has the keyboard. Work rests meanwhile.
    Write,
    /// The field goes again. If work has rested for it, that goes on.
    PutAway,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    /// Started listening on the way down.
    Began(Instant, u64),
    /// Listening was already on, so letting go ends it.
    Ends,
    /// Tip is asking. Not decided yet.
    Waiting(u64),
    /// The microphone is off. Everything has happened on the way down.
    Written,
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

    /// Tip does nothing, and nobody is about to speak.
    pub fn is_idle(&self) -> bool {
        self.phase == Phase::Resting && !self.open && self.press.is_none()
    }

    /// He is about to listen, and what went on before may still be under way.
    pub fn is_awaited(&self) -> bool {
        self.open && self.phase != Phase::Listening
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
        self.count += 1;
        self.open = true;
        self.press = Some(Press::Began(now, self.count));
        Some(Act::Listen(self.count))
    }

    /// The same key while the microphone is off, or while they are typing. `has_keyboard`: what they type arrives in the
    /// field now.
    pub fn press_to_write(&mut self, has_keyboard: bool) -> Option<Act> {
        if self.press.is_some() {
            return None; // Key repeat.
        }
        self.press = Some(Press::Written);
        Some(match self.phase {
            // The answer has a field of its own, and a card has buttons.
            Phase::Asking => Act::Focus,
            _ if self.open && has_keyboard => {
                self.open = false;
                Act::PutAway
            }
            // They were elsewhere for a moment.
            Phase::Listening if self.open => Act::Focus,
            _ => {
                self.open = true;
                Act::Write
            }
        })
    }

    pub fn still_held(&mut self, count: u64, now: Instant) -> Option<Act> {
        match self.press {
            Some(Press::Began(_, begun)) if begun == count => self.open.then_some(Act::Hold),
            Some(Press::Waiting(waiting)) if waiting == count => {
                self.count += 1;
                self.open = true;
                // Already past the hold time, so letting go ends it.
                let since = now.checked_sub(HOLD).unwrap_or(now);
                self.press = Some(Press::Began(since, self.count));
                Some(Act::Listen(self.count))
            }
            _ => None,
        }
    }

    pub fn release(&mut self, now: Instant) -> Option<Act> {
        match self.press.take()? {
            Press::Written => None,
            Press::Waiting(_) => Some(Act::Focus),
            Press::Began(at, _) if now.duration_since(at) < HOLD => Some(Act::Focus),
            Press::Began(..) | Press::Ends => {
                let was_open = std::mem::take(&mut self.open);
                was_open.then_some(Act::StopListening)
            }
        }
    }
}

/// What one press of Esc means now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escaping {
    /// Two presses stop. One is enough for somebody who types in the hollow.
    Twice,
    /// Stops at once. In a lesson the person's own hands are on the keyboard, and Tip does not let go for them.
    Once,
    /// Only wipes off what is drawn. Whatever Tip waits for goes on.
    Clear,
}

/// Whose hands are on the Mac.
#[derive(Debug, Default)]
pub struct Stance {
    phase: Phase,
    lesson: bool,
    drawing: bool,
    /// The step that the person is about to do is a press of Esc.
    is_their_escape: bool,
    /// The microphone is really open.
    hears: bool,
    /// It was, at some time since he began to listen. It closes before the last words are worked out.
    has_heard: bool,
}

impl Stance {
    /// False for events that change nothing here.
    pub fn follow(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::Phase { phase, .. } => {
                if self.phase != *phase {
                    self.has_heard = self.hears;
                }
                self.phase = *phase;
                self.lesson &= *phase != Phase::Resting;
                self.is_their_escape &= *phase == Phase::Yielded;
            }
            UiEvent::Microphone { open } => {
                self.hears = *open;
                self.has_heard |= open;
            }
            UiEvent::Lesson { on } => self.lesson = *on,
            UiEvent::Drawing { on } => self.drawing = *on,
            UiEvent::YourTurn { text, .. } => self.is_their_escape = is_about_escape(text),
            _ => return false,
        }
        true
    }

    /// `None` when Esc belongs to the other apps, which is most of the time. `writes`: he waits for something typed.
    pub fn escape(&self, writes: bool) -> Option<Escaping> {
        match self.phase {
            // Nothing moves while they write, and the page knows better what Esc means there: in an input method it takes
            // back a word.
            Phase::Listening if writes || !self.has_heard => None,
            Phase::Listening | Phase::Thinking | Phase::Driving if self.lesson => {
                Some(Escaping::Once)
            }
            Phase::Listening | Phase::Thinking | Phase::Driving => Some(Escaping::Twice),
            Phase::Yielded if self.lesson && !self.is_their_escape => Some(Escaping::Once),
            Phase::Yielded | Phase::Asking => None,
            Phase::Resting | Phase::Done | Phase::Stuck => self.drawing.then_some(Escaping::Clear),
        }
    }

    /// He listens, so whoever would rather type just begins to.
    pub fn hears(&self) -> bool {
        self.hears
    }

    /// The person is about to do a step of a lesson themselves, in another app.
    pub fn is_their_turn(&self) -> bool {
        self.lesson && self.phase == Phase::Yielded
    }
}

/// "Press ⎋", but not "Click “Esc”".
fn is_about_escape(text: &str) -> bool {
    let mut outside = String::new();
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '“' => depth += 1,
            '”' => depth = depth.saturating_sub(1),
            _ if depth == 0 => outside.push(c),
            _ => {}
        }
    }
    outside.contains('⎋')
        || outside
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| ["esc", "escape"].contains(&word.to_lowercase().as_str()))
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
        assert_eq!(talk.press(t), Some(Act::Listen(1)));
        talk.phase(Phase::Listening);
        assert_eq!(talk.press(t + ms(200)), None, "key repeat");
        assert_eq!(talk.still_held(1, t + HOLD), Some(Act::Hold));
        assert_eq!(talk.release(t + ms(2_000)), Some(Act::StopListening));
    }

    #[test]
    fn tap_starts_and_the_next_tap_sends() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert_eq!(talk.press(t), Some(Act::Listen(1)));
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
            Some(Act::Listen(2)),
            "speaking up while Tip works"
        );
    }

    #[test]
    fn only_a_key_that_is_still_down_holds() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        talk.press(t);
        talk.release(t + ms(80));
        assert_eq!(talk.still_held(1, t + HOLD), None, "it was a tap");
        // Pressed again before the first timer is over.
        talk.phase(Phase::Resting);
        assert_eq!(talk.press(t + ms(200)), Some(Act::Listen(2)));
        assert_eq!(talk.still_held(1, t + HOLD), None);
        assert_eq!(talk.still_held(2, t + ms(550)), Some(Act::Hold));
        // The microphone failed while the key is down.
        talk.phase(Phase::Listening);
        talk.phase(Phase::Stuck);
        assert_eq!(talk.still_held(2, t + ms(600)), None);
        assert_eq!(talk.release(t + ms(700)), None);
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
        assert_eq!(talk.press(t + ms(5_000)), Some(Act::Listen(2)));
    }

    #[test]
    fn a_microphone_that_fails_to_open_does_not_swallow_the_next_press() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        talk.press(t);
        talk.release(t + ms(50));
        talk.phase(Phase::Stuck);
        assert_eq!(talk.press(t + ms(2_000)), Some(Act::Listen(2)));
    }

    #[test]
    fn practice_can_be_started_again_after_it_ends_by_itself() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert_eq!(talk.press(t), Some(Act::Listen(1)));
        talk.release(t + ms(50));
        talk.practice(true);
        talk.practice(false);
        assert_eq!(talk.press(t + ms(2_000)), Some(Act::Listen(2)));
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
        assert_eq!(talk.still_held(2, t + ms(1_350)), Some(Act::Listen(3)));
        assert_eq!(talk.release(t + ms(1_400)), Some(Act::StopListening));
    }

    #[test]
    fn without_a_microphone_one_press_begins_and_one_leaves() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert_eq!(talk.press_to_write(false), Some(Act::Write));
        assert_eq!(talk.press_to_write(false), None, "key repeat");
        assert_eq!(
            talk.still_held(0, t + HOLD),
            None,
            "only the button of the microphone brings it back"
        );
        assert_eq!(talk.release(t + ms(2_000)), None);
        talk.phase(Phase::Listening);
        assert!(!talk.is_idle());
        assert_eq!(talk.press_to_write(true), Some(Act::PutAway));
        talk.release(t);
        talk.phase(Phase::Resting);
        assert_eq!(talk.press_to_write(false), Some(Act::Write));
        talk.release(t);
        // Quicker than the rest of the app.
        assert_eq!(talk.press_to_write(true), Some(Act::PutAway));
    }

    #[test]
    fn the_shortcut_leads_back_into_the_field_and_into_a_question() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        let mut press = |phase, has_keyboard| {
            talk.phase(phase);
            let act = talk.press_to_write(has_keyboard);
            talk.release(t);
            act
        };
        for works in [Phase::Thinking, Phase::Driving, Phase::Yielded] {
            assert_eq!(press(works, false), Some(Act::Write), "{works:?}");
            assert_eq!(press(Phase::Listening, false), Some(Act::Focus));
            assert_eq!(press(Phase::Listening, true), Some(Act::PutAway));
        }
        for has_keyboard in [false, true] {
            assert_eq!(press(Phase::Asking, has_keyboard), Some(Act::Focus));
        }
        for over in [Phase::Done, Phase::Stuck, Phase::Resting] {
            assert_eq!(press(over, true), Some(Act::Write), "{over:?}");
        }
    }

    #[test]
    fn typing_turns_the_microphone_off_and_only_its_button_turns_it_on() {
        let text = || "Open Notes".to_owned();
        let turned = |command| turns_microphone_off(&command);
        assert_eq!(turned(UiCommand::Submit { text: text() }), Some(true));
        let answer = UiCommand::Answer {
            id: "q".into(),
            text: text(),
        };
        assert_eq!(turned(answer), Some(true));
        assert_eq!(turned(UiCommand::Microphone { on: true }), Some(false));
        assert_eq!(turned(UiCommand::Microphone { on: false }), Some(true));
        for other in [
            UiCommand::StartListening,
            UiCommand::StopListening,
            UiCommand::DoItForMe,
            UiCommand::Stop,
            UiCommand::Resume,
            UiCommand::Field {
                has_keyboard: true,
                has_words: true,
            },
        ] {
            assert_eq!(turned(other.clone()), None, "{other:?}");
        }
    }

    /// Whatever was going on before may take the keyboard away once more.
    #[test]
    fn the_field_is_awaited_until_he_listens() {
        let (mut talk, t) = (Talk::default(), Instant::now());
        assert!(!talk.is_awaited());
        talk.press(t);
        assert_eq!(talk.release(t + ms(80)), Some(Act::Focus));
        talk.phase(Phase::Driving);
        assert!(talk.is_awaited());
        talk.phase(Phase::Listening);
        assert!(!talk.is_awaited());
        talk.phase(Phase::Asking);
        talk.press(t);
        assert_eq!(talk.release(t + ms(80)), Some(Act::Focus));
        assert!(!talk.is_awaited(), "a question is there already");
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

    fn stance(events: &[UiEvent]) -> Stance {
        let mut stance = Stance::default();
        for event in events {
            assert!(stance.follow(event));
        }
        stance
    }
    fn phase(phase: Phase) -> UiEvent {
        UiEvent::Phase { phase, epoch: 1 }
    }
    fn turn(text: &str) -> UiEvent {
        UiEvent::YourTurn {
            id: "t1".into(),
            number: 1,
            text: text.into(),
        }
    }
    const LESSON: UiEvent = UiEvent::Lesson { on: true };
    const DRAWN: UiEvent = UiEvent::Drawing { on: true };
    const HEARS: UiEvent = UiEvent::Microphone { open: true };
    const SILENT: UiEvent = UiEvent::Microphone { open: false };

    #[test]
    fn esc_is_left_alone_when_tip_is_not_working() {
        for quiet in [
            Phase::Resting,
            Phase::Asking,
            Phase::Yielded,
            Phase::Done,
            Phase::Stuck,
        ] {
            assert_eq!(stance(&[phase(quiet)]).escape(false), None);
        }
        for busy in [Phase::Listening, Phase::Thinking, Phase::Driving] {
            for drawn in [&[HEARS, phase(busy)][..], &[DRAWN, HEARS, phase(busy)]] {
                assert_eq!(
                    stance(drawn).escape(false),
                    Some(Escaping::Twice),
                    "{busy:?}"
                );
            }
        }
    }

    #[test]
    fn esc_belongs_to_the_field_while_somebody_writes() {
        let mut stance = stance(&[phase(Phase::Listening)]);
        assert_eq!(stance.escape(false), None, "not open yet");
        stance.follow(&phase(Phase::Driving));
        assert_eq!(stance.escape(true), Some(Escaping::Twice));
        stance.follow(&phase(Phase::Listening));
        stance.follow(&HEARS);
        assert_eq!(stance.escape(false), Some(Escaping::Twice));
        // The first letter closes the microphone.
        stance.follow(&SILENT);
        assert_eq!(stance.escape(true), None);
    }

    /// They have let go of the key, and what they said is still being worked out.
    #[test]
    fn esc_stops_him_until_the_last_words_are_known() {
        let mut stance = stance(&[phase(Phase::Listening), HEARS, SILENT]);
        assert_eq!(stance.escape(false), Some(Escaping::Twice));
        stance.follow(&phase(Phase::Thinking));
        stance.follow(&phase(Phase::Listening));
        assert_eq!(stance.escape(false), None, "that was another time");
    }

    #[test]
    fn one_press_ends_a_lesson_but_not_when_it_is_the_step() {
        for busy in [Phase::Thinking, Phase::Driving, Phase::Yielded] {
            let stance = stance(&[LESSON, phase(busy)]);
            assert_eq!(stance.escape(false), Some(Escaping::Once), "{busy:?}");
        }
        let mut stance = stance(&[LESSON, phase(Phase::Yielded), turn("Press ⎋")]);
        assert_eq!(stance.escape(false), None);
        assert!(stance.is_their_turn());
        // The next step is another one, also without a turn of the model in between.
        stance.follow(&turn("Click “Escape room”"));
        assert_eq!(stance.escape(false), Some(Escaping::Once));
        stance.follow(&turn("Press Esc"));
        stance.follow(&phase(Phase::Thinking));
        assert_eq!(stance.escape(false), Some(Escaping::Once));
        stance.follow(&UiEvent::Lesson { on: false });
        assert_eq!(stance.escape(false), Some(Escaping::Twice));
    }

    #[test]
    fn a_lesson_ends_with_rest_even_if_nobody_says_so() {
        let mut stance = stance(&[LESSON, phase(Phase::Yielded), phase(Phase::Resting)]);
        stance.follow(&phase(Phase::Yielded));
        assert!(!stance.is_their_turn());
        assert_eq!(stance.escape(false), None);
    }

    #[test]
    fn with_nothing_else_going_on_esc_only_wipes_off_the_drawing() {
        for quiet in [Phase::Resting, Phase::Done, Phase::Stuck] {
            let mut stance = stance(&[phase(quiet), DRAWN]);
            assert_eq!(stance.escape(false), Some(Escaping::Clear), "{quiet:?}");
            stance.follow(&UiEvent::Drawing { on: false });
            assert_eq!(stance.escape(false), None);
        }
        for theirs in [Phase::Asking, Phase::Yielded] {
            assert_eq!(stance(&[DRAWN, phase(theirs)]).escape(false), None);
        }
    }

    #[test]
    fn waiting_takes_no_key_from_anybody() {
        let mut stance = Stance::default();
        assert!(!stance.follow(&UiEvent::Waits { items: vec![] }));
        assert_eq!(stance.escape(false), None);
    }
}
