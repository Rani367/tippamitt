//! Decides when a turn starts, pauses and ends. Time is counted in audio, not on a clock.

use std::time::Duration;

/// Starting values, to be tuned with real recordings.
///
/// Short pauses are poor evidence: at 300 ms even good models cut off about one speaker in three.
#[derive(Clone, Debug, PartialEq)]
pub struct EndpointConfig {
    /// Silence that counts as a pause. The turn stays open.
    pub pause: Duration,
    /// Silence that ends a turn which sounds finished.
    pub confident: Duration,
    /// Silence that ends any turn.
    pub forced: Duration,
    /// Longest turn, so that steady noise cannot keep one open.
    pub longest: Duration,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            pause: Duration::from_millis(200),
            confident: Duration::from_millis(800),
            forced: Duration::from_millis(1_500),
            longest: Duration::from_secs(60),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// A pause after something that sounded finished.
    Finished,
    /// A long pause, finished or not.
    Silence,
    TooLong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Continue,
    Started,
    Paused,
    /// Speech came back within the same turn.
    Resumed,
    Ended(EndReason),
}

/// Judges whether the person sounds finished. A model such as Smart Turn can listen as well.
pub trait TurnModel: Send {
    /// A new turn began.
    fn begin(&mut self) {}
    /// Audio of the current turn, one frame at a time. Must not block.
    fn hear(&mut self, _frame: &[f32]) {}
    /// The person paused, or went on after a pause.
    fn pause(&mut self, _paused: bool) {}
    /// Probability that the turn is finished, given the text heard so far.
    fn finished(&mut self, text: &str) -> f32;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    Speaking,
    Paused,
}

pub struct Endpoint {
    config: EndpointConfig,
    state: State,
    silence: Duration,
    length: Duration,
}

/// At or above this, a turn counts as finished.
const FINISHED: f32 = 0.5;

impl Endpoint {
    pub fn new(config: EndpointConfig) -> Self {
        Self {
            config,
            state: State::Idle,
            silence: Duration::ZERO,
            length: Duration::ZERO,
        }
    }

    pub fn in_turn(&self) -> bool {
        self.state != State::Idle
    }

    /// Account for one frame. `finished` is asked only when its answer matters.
    pub fn advance(
        &mut self,
        speaking: bool,
        frame: Duration,
        finished: impl FnOnce() -> f32,
    ) -> Decision {
        if self.state == State::Idle {
            if !speaking {
                return Decision::Continue;
            }
            self.state = State::Speaking;
            self.silence = Duration::ZERO;
            self.length = frame;
            return Decision::Started;
        }
        self.length += frame;
        if self.length >= self.config.longest {
            return self.end(EndReason::TooLong);
        }
        if speaking {
            self.silence = Duration::ZERO;
            let resumed = self.state == State::Paused;
            self.state = State::Speaking;
            return if resumed {
                Decision::Resumed
            } else {
                Decision::Continue
            };
        }
        self.silence += frame;
        if self.silence >= self.config.forced {
            return self.end(EndReason::Silence);
        }
        if self.silence >= self.config.confident && finished() >= FINISHED {
            return self.end(EndReason::Finished);
        }
        if self.state == State::Speaking && self.silence >= self.config.pause {
            self.state = State::Paused;
            return Decision::Paused;
        }
        Decision::Continue
    }

    fn end(&mut self, reason: EndReason) -> Decision {
        self.state = State::Idle;
        Decision::Ended(reason)
    }
}

/// Judges by the last words alone. English only: other languages always score as finished,
/// unless the text ends in a comma.
#[derive(Clone, Copy, Debug, Default)]
pub struct TextTurn;

/// Words that rarely end a request.
const UNFINISHED: &[&str] = &[
    "a", "about", "an", "and", "as", "at", "because", "but", "by", "called", "for", "from", "if",
    "in", "into", "is", "like", "my", "named", "of", "on", "or", "so", "than", "that", "the",
    "then", "to", "uh", "um", "when", "which", "with", "your",
];

impl TurnModel for TextTurn {
    fn finished(&mut self, text: &str) -> f32 {
        let text = text.trim_end();
        if text.is_empty() || text.ends_with([',', ':', ';', '-', '…']) || text.ends_with("...") {
            return 0.1;
        }
        // The recogniser adds a full stop after any pause, so punctuation proves nothing.
        let last = text.split_whitespace().next_back().unwrap_or_default();
        let last = last
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if UNFINISHED.contains(&last.as_str()) {
            0.1
        } else {
            0.6
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(20);

    /// Runs `ms` of audio and returns every decision that was not `Continue`, with its time.
    fn run(
        endpoint: &mut Endpoint,
        speaking: bool,
        ms: u64,
        finished: f32,
    ) -> Vec<(u64, Decision)> {
        (1..=ms / 20)
            .map(|i| (i * 20, endpoint.advance(speaking, STEP, || finished)))
            .filter(|(_, d)| *d != Decision::Continue)
            .collect()
    }

    #[test]
    fn a_finished_sentence_ends_sooner_than_an_open_one() {
        let mut endpoint = Endpoint::new(EndpointConfig::default());
        assert_eq!(
            run(&mut endpoint, true, 1_000, 0.0),
            [(20, Decision::Started)]
        );
        assert_eq!(
            run(&mut endpoint, false, 2_000, 0.9),
            [
                (200, Decision::Paused),
                (800, Decision::Ended(EndReason::Finished))
            ]
        );
        assert!(!endpoint.in_turn());

        run(&mut endpoint, true, 1_000, 0.0);
        assert_eq!(
            run(&mut endpoint, false, 2_000, 0.1),
            [
                (200, Decision::Paused),
                (1_500, Decision::Ended(EndReason::Silence))
            ]
        );
    }

    #[test]
    fn speech_after_a_pause_continues_the_same_turn() {
        let mut endpoint = Endpoint::new(EndpointConfig::default());
        run(&mut endpoint, true, 500, 0.0);
        assert_eq!(
            run(&mut endpoint, false, 700, 0.9),
            [(200, Decision::Paused)]
        );
        assert_eq!(
            run(&mut endpoint, true, 300, 0.9),
            [(20, Decision::Resumed)]
        );
        assert_eq!(
            run(&mut endpoint, false, 780, 0.9),
            [(200, Decision::Paused)],
            "silence must be counted afresh"
        );
    }

    #[test]
    fn endless_sound_is_cut() {
        let config = EndpointConfig {
            longest: Duration::from_secs(2),
            ..EndpointConfig::default()
        };
        let mut endpoint = Endpoint::new(config);
        let decisions = run(&mut endpoint, true, 2_000, 0.0);
        assert_eq!(
            decisions,
            [
                (20, Decision::Started),
                (2_000, Decision::Ended(EndReason::TooLong))
            ]
        );
    }

    #[test]
    fn trailing_words_show_whether_more_is_coming() {
        let mut model = TextTurn;
        for open in [
            "",
            "Send this to",
            "open the file called.",
            "first,",
            "Rename it and",
            "wait...",
        ] {
            assert!(model.finished(open) < FINISHED, "{open:?}");
        }
        for done in ["Open Safari", "Close all windows.", "What is on my screen?"] {
            assert!(model.finished(done) >= FINISHED, "{done:?}");
        }
    }
}
