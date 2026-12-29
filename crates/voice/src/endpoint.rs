//! Decides when a turn starts, pauses and ends. Time is counted in audio, not on a clock.

use std::time::Duration;

/// Starting values, to be tuned with real recordings.
///
/// Short pauses are poor evidence: at 300 ms even good models cut off about one speaker in three. The model that
/// thinks starts at the pause, so most of the wait costs nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct EndpointConfig {
    /// Silence that counts as a pause. The turn stays open.
    pub pause: Duration,
    /// Silence that ends a turn which certainly sounds finished.
    pub certain: Duration,
    /// Silence that ends a turn which sounds finished.
    pub confident: Duration,
    /// Silence that ends a turn which does not sound finished.
    pub forced: Duration,
    /// Silence that ends a turn whose last word calls for another one: "send it to".
    pub open: Duration,
    /// Somebody who thinks for a moment and goes on gets this much more than their longest pause so far.
    pub slower: Duration,
    /// Longest turn, so that steady noise cannot keep one open.
    pub longest: Duration,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        Self {
            pause: Duration::from_millis(200),
            certain: Duration::from_millis(800),
            confident: Duration::from_millis(900),
            forced: Duration::from_millis(1_600),
            open: Duration::from_millis(2_600),
            slower: Duration::from_millis(300),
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
    /// Probability that the turn is finished, given the text heard so far. At most [`OPEN`] if the words call for more.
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
    /// The longest silence within this turn after which the person went on.
    thought: Duration,
    length: Duration,
}

/// At or above this, a turn counts as finished.
pub(crate) const FINISHED: f32 = 0.5;
/// At or above this, there is hardly a doubt.
const CERTAIN: f32 = 0.95;
/// At or below this, the last word calls for another one.
pub const OPEN: f32 = 0.05;

impl Endpoint {
    pub fn new(config: EndpointConfig) -> Self {
        Self {
            config,
            state: State::Idle,
            silence: Duration::ZERO,
            thought: Duration::ZERO,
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
            (self.silence, self.thought) = (Duration::ZERO, Duration::ZERO);
            self.length = frame;
            return Decision::Started;
        }
        self.length += frame;
        if self.length >= self.config.longest {
            return self.end(EndReason::TooLong);
        }
        if speaking {
            let resumed = self.state == State::Paused;
            if resumed {
                self.thought = self.thought.max(self.silence);
            }
            self.silence = Duration::ZERO;
            self.state = State::Speaking;
            return if resumed {
                Decision::Resumed
            } else {
                Decision::Continue
            };
        }
        self.silence += frame;
        let config = &self.config;
        if self.silence >= config.open {
            return self.end(EndReason::Silence);
        }
        let slower = match self.thought {
            Duration::ZERO => Duration::ZERO,
            thought => thought + config.slower,
        };
        if self.silence >= config.certain.max(slower) {
            let finished = finished();
            let (enough, reason) = if finished >= CERTAIN {
                (config.certain, EndReason::Finished)
            } else if finished >= FINISHED {
                (config.confident, EndReason::Finished)
            } else if finished > OPEN {
                (config.forced, EndReason::Silence)
            } else {
                (config.open, EndReason::Silence)
            };
            if self.silence >= enough {
                return self.end(reason);
            }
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
    "a", "about", "an", "and", "another", "as", "at", "because", "but", "by", "called", "could",
    "every", "for", "from", "if", "in", "into", "is", "it's", "i'd", "i'll", "i'm", "like", "my",
    "named", "of", "on", "or", "our", "says", "should", "so", "than", "that", "the", "their",
    "then", "titled", "to", "uh", "um", "unless", "until", "when", "whether", "which", "while",
    "with", "without", "would", "your",
];
/// Beginnings after which nothing has been asked yet.
const BEGINNINGS: &[&str] = &[
    "can you",
    "could you",
    "would you",
    "will you",
    "please",
    "i need you",
    "and not",
];

impl TurnModel for TextTurn {
    fn finished(&mut self, text: &str) -> f32 {
        let text = text.trim_end();
        if text.is_empty() || text.ends_with([',', ':', ';', '-', '…']) || text.ends_with("...") {
            return 0.2;
        }
        // The recogniser adds a full stop after any pause, so punctuation proves nothing.
        let last = text.split_whitespace().next_back().unwrap_or_default();
        let last = last
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
            .replace('\u{2019}', "'");
        let whole = text.trim_matches(|c: char| !c.is_alphanumeric());
        let begun = BEGINNINGS.iter().any(|b| whole.eq_ignore_ascii_case(b));
        if begun || UNFINISHED.contains(&last.as_str()) {
            OPEN
        } else if ["too", "don't", "not"].contains(&last.as_str()) {
            // Recognisers write a "to" that nothing follows as "too". The others may be a whole answer or a beginning.
            0.3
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
            run(&mut endpoint, false, 3_000, 0.99),
            [
                (200, Decision::Paused),
                (800, Decision::Ended(EndReason::Finished))
            ]
        );
        assert!(!endpoint.in_turn());
        for (finished, wait, reason) in [
            (0.9, 900, EndReason::Finished),
            (0.3, 1_600, EndReason::Silence),
            (OPEN, 2_600, EndReason::Silence),
        ] {
            run(&mut endpoint, true, 1_000, 0.0);
            assert_eq!(
                run(&mut endpoint, false, 3_000, finished),
                [(200, Decision::Paused), (wait, Decision::Ended(reason))],
                "{finished}"
            );
        }
    }

    #[test]
    fn somebody_who_thinks_between_words_gets_more_time() {
        let mut endpoint = Endpoint::new(EndpointConfig::default());
        run(&mut endpoint, true, 500, 0.0);
        run(&mut endpoint, false, 680, 0.99);
        run(&mut endpoint, true, 500, 0.0);
        assert_eq!(
            run(&mut endpoint, false, 3_000, 0.99),
            [
                (200, Decision::Paused),
                (980, Decision::Ended(EndReason::Finished))
            ]
        );
        run(&mut endpoint, true, 500, 0.0);
        let next = run(&mut endpoint, false, 3_000, 0.99);
        assert_eq!(next[1].0, 800, "the next request starts afresh");
    }

    #[test]
    fn speech_after_a_pause_continues_the_same_turn() {
        let mut endpoint = Endpoint::new(EndpointConfig::default());
        run(&mut endpoint, true, 500, 0.0);
        assert_eq!(
            run(&mut endpoint, false, 680, 0.9),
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
            "Remind me tomorrow too.",
            "Don’t.",
        ] {
            assert!(model.finished(open) < FINISHED, "{open:?}");
        }
        for open in [
            "Send this to",
            "Can you",
            "a page that says",
            "Tell him I’ll",
        ] {
            assert!(model.finished(open) <= OPEN, "{open:?}");
        }
        for done in [
            "Thank you",
            "Turn it off",
            "Open Safari",
            "Close all windows.",
            "What is on my screen?",
        ] {
            assert!(model.finished(done) >= FINISHED, "{done:?}");
        }
    }
}
