//! Which sound belongs to what happens in a task. Whether it is really heard is decided where it is played.

use crate::sounds::Cue;
use contract::{
    Input,
    ui::{Phase, UiEvent},
};
use std::time::{Duration, Instant};

/// Thinking for so long deserves a sound of its own, once for each request.
const THINKS: Duration = Duration::from_secs(3);
/// A quick command goes straight to work. Only what is still being thought about by then gets a nod.
const NOD: Duration = Duration::from_millis(120);
/// Whoever is over within this time needs no other sound than the last one.
const QUICK: Duration = Duration::from_millis(1_500);
/// The harness says right after the phase what the person has to do. If it says nothing, he was told to pause.
const WHY: Duration = Duration::from_millis(30);
/// Somebody who comes back after this long wakes him.
const SLEEP: Duration = Duration::from_secs(60 * 60);
const THOUGHT_FADES: Duration = Duration::from_millis(200);
const HEADS_UP_FADES: Duration = Duration::from_millis(40);

/// What to do about a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Play(Cue),
    /// If nothing else has happened by then, which [`Cues::is_still`] tells.
    PlayAfter(Duration, Cue),
    Fade(Cue, Duration),
    /// More may follow at any moment, or not.
    Attend(bool),
}

/// What cannot be read from the event itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Told {
    /// The request was spoken, so a nod says that it was understood.
    pub by_voice: bool,
    /// Tip says what he is about to do in words.
    pub speaks: bool,
    /// The person works with their own hands.
    pub is_lesson: bool,
    /// Something was written down since the last event.
    pub has_kept: bool,
    /// It is Tip who does not work, and not something in the way.
    pub is_own_fault: bool,
}

#[derive(Debug, Default)]
pub struct Cues {
    phase: Phase,
    /// When the request in hand arrived.
    asked: Option<Instant>,
    has_thought: bool,
    /// Counts what has happened, so that a late sound can tell that it is out of date.
    count: u64,
    /// When he was awake last.
    awake: Option<Instant>,
    /// The person has stopped him, and has heard it.
    is_stopped: bool,
}

impl Cues {
    pub fn follow(&mut self, event: &UiEvent, told: Told, now: Instant) -> Vec<Do> {
        self.count += 1;
        match event {
            UiEvent::Phase { phase, .. } => self.enter(*phase, told, now),
            UiEvent::HeadsUp { .. } if !told.speaks => vec![Do::Play(Cue::HeadsUp)],
            UiEvent::HeadsUpOver {
                went_ahead: false, ..
            } => vec![Do::Fade(Cue::HeadsUp, HEADS_UP_FADES)],
            UiEvent::ApprovalNeeded { .. }
            | UiEvent::Question { .. }
            | UiEvent::HandOff { .. }
            | UiEvent::AppNotAllowed { .. } => vec![Do::Play(Cue::NeedsYou)],
            UiEvent::Problem { .. } if told.is_own_fault => vec![Do::Play(Cue::Sorry)],
            UiEvent::Problem { .. } => vec![Do::Play(Cue::Stuck)],
            UiEvent::Say { .. } | UiEvent::Finished { .. } if told.has_kept => {
                vec![Do::Play(Cue::Memory)]
            }
            // A sound claims no more than the words do.
            UiEvent::Finished { verified, .. } if self.phase == Phase::Done => {
                let cue = if *verified { Cue::Sent } else { Cue::Heard };
                vec![Do::Play(cue)]
            }
            _ => Vec::new(),
        }
    }

    fn enter(&mut self, phase: Phase, told: Told, now: Instant) -> Vec<Do> {
        let before = std::mem::replace(&mut self.phase, phase);
        let is_working = |phase| matches!(phase, Phase::Thinking | Phase::Driving);
        let mut out = vec![Do::Attend(is_working(phase) || phase == Phase::Listening)];
        if phase != Phase::Resting {
            self.awake = Some(now);
        }
        let is_stopped = std::mem::take(&mut self.is_stopped);
        if before == Phase::Thinking && phase != Phase::Thinking {
            out.push(Do::Fade(Cue::Thinking, THOUGHT_FADES));
        }
        match phase {
            Phase::Thinking => {
                let is_new = matches!(
                    before,
                    Phase::Resting | Phase::Listening | Phase::Done | Phase::Stuck
                );
                if is_new {
                    (self.asked, self.has_thought) = (Some(now), false);
                    if told.by_voice {
                        out.push(Do::PlayAfter(NOD, Cue::Heard));
                    }
                }
                if !self.has_thought {
                    out.push(Do::PlayAfter(THINKS, Cue::Thinking));
                }
            }
            Phase::Yielded if is_working(before) && !told.is_lesson => {
                out.push(Do::PlayAfter(WHY, Cue::Stopped));
            }
            // Work that ends without a word was stopped by one.
            Phase::Resting if (is_working(before) || before == Phase::Asking) && !is_stopped => {
                out.push(Do::Play(Cue::Stopped));
            }
            _ => {}
        }
        out
    }

    /// The person stops him by hand, which is heard at once and not only when the rest has heard of it.
    pub fn stops(&mut self) {
        self.is_stopped = true;
    }

    /// To be kept until a sound of [`Do::PlayAfter`] is due.
    pub fn mark(&self) -> u64 {
        self.count
    }

    /// Whether a sound that had to wait is still about what goes on.
    pub fn is_still(&mut self, mark: u64, cue: Cue) -> bool {
        let is_still = match cue {
            // Steps of the same thought may be told meanwhile.
            Cue::Heard | Cue::Thinking => self.phase == Phase::Thinking && !self.has_thought,
            _ => self.count == mark,
        };
        self.has_thought |= is_still && cue == Cue::Thinking;
        is_still
    }

    /// The person wakes him, in no hurry to speak.
    pub fn wakes(&mut self, now: Instant) -> Cue {
        let has_slept = self
            .awake
            .replace(now)
            .is_none_or(|at| now.saturating_duration_since(at) >= SLEEP);
        if has_slept {
            Cue::Waking
        } else {
            Cue::Listening
        }
    }

    /// Whether a click may be heard at this moment. A short task is over before anybody listens for its steps.
    pub fn steps(&self, now: Instant) -> bool {
        self.asked
            .is_some_and(|at| now.saturating_duration_since(at) >= QUICK)
    }
}

/// A click or a key press. Typing is none, and neither is opening something.
pub fn is_pat(input: &Input) -> bool {
    match input {
        Input::Click { .. }
        | Input::Key { .. }
        | Input::Drag { .. }
        | Input::Select { .. }
        | Input::Slide { .. }
        | Input::Menu { .. } => true,
        Input::Type { .. }
        | Input::Scroll { .. }
        | Input::Hover { .. }
        | Input::Media { .. }
        | Input::OpenApp { .. }
        | Input::OpenUrl { .. }
        | Input::FocusWindow { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Task {
        cues: Cues,
        start: Instant,
    }

    impl Task {
        fn new() -> Self {
            Self {
                cues: Cues::default(),
                start: Instant::now(),
            }
        }
        fn at(&self, ms: u64) -> Instant {
            self.start + Duration::from_millis(ms)
        }
        fn tell(&mut self, ms: u64, event: UiEvent, told: Told) -> Vec<Do> {
            let now = self.at(ms);
            let mut all = self.cues.follow(&event, told, now);
            all.retain(|d| !matches!(d, Do::Attend(_)));
            all
        }
        fn phase(&mut self, ms: u64, phase: Phase) -> Vec<Do> {
            let told = Told {
                by_voice: true,
                ..Told::default()
            };
            self.tell(ms, UiEvent::Phase { phase, epoch: 1 }, told)
        }
    }

    fn finished(verified: bool) -> UiEvent {
        UiEvent::Finished {
            summary: "s".into(),
            verified,
            seconds: 1.0,
            steps: 1,
        }
    }
    fn heads_up() -> UiEvent {
        UiEvent::HeadsUp {
            id: "h".into(),
            verb: "Sending".into(),
            target: "to Sam".into(),
            app: "Mail".into(),
            seconds: 2.0,
        }
    }

    #[test]
    fn a_long_task_nods_thinks_once_and_steps() {
        let mut task = Task::new();
        task.phase(0, Phase::Listening);
        assert_eq!(
            task.phase(2_000, Phase::Thinking),
            [
                Do::PlayAfter(NOD, Cue::Heard),
                Do::PlayAfter(THINKS, Cue::Thinking)
            ]
        );
        let mark = task.cues.mark();
        assert!(task.cues.is_still(mark, Cue::Heard));
        assert!(task.cues.is_still(mark, Cue::Thinking));
        assert!(!task.cues.steps(task.at(3_000)) && task.cues.steps(task.at(3_500)));
        assert_eq!(
            task.phase(6_000, Phase::Driving),
            [Do::Fade(Cue::Thinking, THOUGHT_FADES)]
        );
        assert_eq!(
            task.phase(7_000, Phase::Thinking),
            [],
            "once for each request"
        );
        assert!(!task.cues.is_still(mark, Cue::Thinking));
        task.phase(8_000, Phase::Done);
        assert_eq!(
            task.tell(8_000, finished(true), Told::default()),
            [Do::Play(Cue::Sent)]
        );
        assert_eq!(
            task.phase(9_000, Phase::Thinking).len(),
            2,
            "the next request"
        );
    }

    #[test]
    fn a_quick_one_has_only_its_end() {
        let mut task = Task::new();
        task.phase(0, Phase::Thinking);
        let mark = task.cues.mark();
        task.phase(40, Phase::Driving);
        assert!(!task.cues.is_still(mark, Cue::Heard), "gone before the nod");
        assert!(!task.cues.steps(task.at(500)));
        task.phase(600, Phase::Done);
        assert_eq!(
            task.tell(600, finished(true), Told::default()),
            [Do::Play(Cue::Sent)]
        );
    }

    #[test]
    fn a_sound_claims_no_more_than_the_words() {
        let mut task = Task::new();
        task.phase(0, Phase::Done);
        assert_eq!(
            task.tell(0, finished(false), Told::default()),
            [Do::Play(Cue::Heard)]
        );
        let kept = Told {
            has_kept: true,
            ..Told::default()
        };
        assert_eq!(task.tell(0, finished(true), kept), [Do::Play(Cue::Memory)]);
        task.phase(0, Phase::Stuck);
        assert_eq!(task.tell(0, finished(false), Told::default()), []);
    }

    #[test]
    fn a_pause_is_heard_and_being_asked_for_something_is_not() {
        let mut task = Task::new();
        task.phase(0, Phase::Driving);
        assert_eq!(
            task.phase(100, Phase::Yielded),
            [Do::PlayAfter(WHY, Cue::Stopped)]
        );
        let mark = task.cues.mark();
        assert!(task.cues.is_still(mark, Cue::Stopped));
        let reason = UiEvent::HandOff {
            id: "h".into(),
            reason: "r".into(),
        };
        assert_eq!(
            task.tell(101, reason, Told::default()),
            [Do::Play(Cue::NeedsYou)]
        );
        assert!(!task.cues.is_still(mark, Cue::Stopped));
        // The person had stopped him already, and only the microphone closes.
        task.phase(200, Phase::Listening);
        assert_eq!(task.phase(300, Phase::Yielded), []);
        let lesson = Told {
            is_lesson: true,
            ..Told::default()
        };
        task.phase(400, Phase::Thinking);
        let event = UiEvent::Phase {
            phase: Phase::Yielded,
            epoch: 1,
        };
        assert_eq!(
            task.tell(500, event, lesson),
            [Do::Fade(Cue::Thinking, THOUGHT_FADES)]
        );
    }

    #[test]
    fn a_stop_is_heard_once_by_hand_and_by_word() {
        let mut task = Task::new();
        task.phase(0, Phase::Driving);
        assert_eq!(task.phase(10, Phase::Resting), [Do::Play(Cue::Stopped)]);
        task.phase(20, Phase::Driving);
        task.cues.stops();
        assert_eq!(task.phase(30, Phase::Resting), []);
        for before in [Phase::Done, Phase::Stuck, Phase::Listening, Phase::Yielded] {
            task.phase(40, before);
            assert_eq!(task.phase(50, Phase::Resting), [], "{before:?}");
        }
    }

    #[test]
    fn a_heads_up_is_heard_or_said_and_fades_when_it_is_called_off() {
        let mut task = Task::new();
        assert_eq!(
            task.tell(0, heads_up(), Told::default()),
            [Do::Play(Cue::HeadsUp)]
        );
        let speaks = Told {
            speaks: true,
            ..Told::default()
        };
        assert_eq!(task.tell(0, heads_up(), speaks), []);
        let over = |went_ahead| UiEvent::HeadsUpOver {
            id: "h".into(),
            went_ahead,
        };
        assert_eq!(task.tell(0, over(true), speaks), []);
        assert_eq!(
            task.tell(0, over(false), speaks),
            [Do::Fade(Cue::HeadsUp, HEADS_UP_FADES)]
        );
    }

    #[test]
    fn he_wakes_after_a_start_and_after_an_hour() {
        let mut task = Task::new();
        let hour = 60 * 60 * 1_000;
        for (ms, wanted) in [
            (0, Cue::Waking),
            (1_000, Cue::Listening),
            (hour, Cue::Listening),
            (2 * hour + 1, Cue::Waking),
        ] {
            assert_eq!(task.cues.wakes(task.at(ms)), wanted, "{ms}");
        }
        task.phase(3 * hour, Phase::Done);
        assert_eq!(task.cues.wakes(task.at(3 * hour + 5)), Cue::Listening);
    }
}
