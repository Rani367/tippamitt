//! When a sound may be heard. Knows the time only from its callers, so tests can say what time it is.

use crate::{Cue, cue::Rank, surroundings::Facts};
use std::time::{Duration, Instant};

/// Later than this after what it is about, a sound only confuses.
const LATE: Duration = Duration::from_millis(150);
/// The same for one that waits for the person's last word to end, or for the microphone to close.
const LATER: Duration = Duration::from_millis(400);
/// While the microphone is open only sounds that are over sooner than this, or somebody who says "stop" over a longer one
/// might be noticed too late. The two seconds of the heads-up are such a moment.
const SHORT: Duration = Duration::from_millis(1_600);
/// Between two steps, two reaches and two leaves.
const STEPS: Duration = Duration::from_millis(400);
const REACHES: Duration = Duration::from_millis(250);
const LEAVES: Duration = Duration::from_secs(8);
/// Quiet before a step, after anything else.
const BEFORE_STEP: Duration = Duration::from_millis(500);
/// Tip says a word of his own at most this often.
const WORDS: Duration = Duration::from_secs(60);
/// How long the heads-up is.
pub(crate) const HEADS_UP: Duration = Duration::from_secs(2);

/// The microphone, as far as it matters to what plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ear {
    #[default]
    Closed,
    /// It opens within a moment.
    Opening,
    Open,
}

/// One that began, and may still be heard.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Playing {
    pub cue: Cue,
    pub id: u64,
    pub began: Instant,
    pub heard: Duration,
}

impl Playing {
    pub fn ends(&self) -> Instant {
        self.began + self.heard
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    No,
    /// Ask again as soon as something has changed.
    NotYet,
    Now,
    /// Exactly when the heads-up is over, which is this voice.
    AfterHeadsUp(u64),
}

#[derive(Debug)]
pub(crate) struct Rules {
    pub is_on: bool,
    pub facts: Facts,
    pub ear: Ear,
    /// The person speaks.
    pub person: bool,
    /// Tip speaks real words.
    pub tip: bool,
    playing: Option<Playing>,
    step: Option<Instant>,
    reach: Option<Instant>,
    leaf: Option<Instant>,
    word: Option<Instant>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            is_on: true,
            facts: Facts::default(),
            ear: Ear::default(),
            person: false,
            tip: false,
            playing: None,
            step: None,
            reach: None,
            leaf: None,
            word: None,
        }
    }
}

impl Rules {
    /// `asked` is when the thing happened that the sound is about, and `heard` how long it is.
    pub fn judge(&self, cue: Cue, heard: Duration, asked: Instant, now: Instant) -> Verdict {
        let patience = if cue.may_come_later() { LATER } else { LATE };
        if !self.is_on || self.facts.is_quiet() || now.duration_since(asked) > patience {
            return Verdict::No;
        }
        let is_in_the_way = self.person || self.tip || (self.ear != Ear::Closed && heard >= SHORT);
        if is_in_the_way {
            return if cue.may_come_later() {
                Verdict::NotYet
            } else {
                Verdict::No
            };
        }
        let since = |last: Option<Instant>| last.map(|at| now.saturating_duration_since(at));
        let too_soon = |last, least: Duration| since(last).is_some_and(|ago| ago < least);
        if (cue == Cue::Step && too_soon(self.step, STEPS))
            || (cue == Cue::Bark && too_soon(self.reach, REACHES))
            || (cue == Cue::Leaf && too_soon(self.leaf, LEAVES))
            || (cue.is_word() && too_soon(self.word, WORDS))
        {
            return Verdict::No;
        }
        let Some(last) = &self.playing else {
            return Verdict::Now;
        };
        if cue == Cue::Step && last.cue != Cue::Step && now < last.ends() + BEFORE_STEP {
            return Verdict::No;
        }
        // It fades a little sooner than its time is over.
        if cue == Cue::Sent && last.cue == Cue::HeadsUp && now < last.began + HEADS_UP {
            return Verdict::AfterHeadsUp(last.id);
        }
        if now >= last.ends() {
            return Verdict::Now;
        }
        if (last.cue, cue) == (Cue::Leap, Cue::Landing) {
            return Verdict::Now;
        }
        match cue.rank().cmp(&last.cue.rank()) {
            std::cmp::Ordering::Greater => Verdict::Now,
            std::cmp::Ordering::Less => Verdict::No,
            // Two of the same row, or two touches: the newer one is what the person is looking at.
            std::cmp::Ordering::Equal
                if cue == last.cue || matches!(cue.rank(), Rank::Pat | Rank::Touch) =>
            {
                Verdict::Now
            }
            std::cmp::Ordering::Equal => Verdict::No,
        }
    }

    pub fn begins(&mut self, new: Playing) {
        let slot = match new.cue {
            Cue::Step => Some(&mut self.step),
            Cue::Bark => Some(&mut self.reach),
            Cue::Leaf => Some(&mut self.leaf),
            cue if cue.is_word() => Some(&mut self.word),
            _ => None,
        };
        if let Some(slot) = slot {
            *slot = Some(new.began);
        }
        self.playing = Some(new);
    }

    pub fn playing(&self) -> Option<&Playing> {
        self.playing.as_ref()
    }

    /// It was cut off, and nothing took its place.
    pub fn ended(&mut self, now: Instant) {
        if let Some(playing) = &mut self.playing {
            playing.heard = playing
                .heard
                .min(now.saturating_duration_since(playing.began));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    struct Clock {
        rules: Rules,
        start: Instant,
        id: u64,
    }

    impl Clock {
        fn new() -> Self {
            Self {
                rules: Rules::default(),
                start: Instant::now(),
                id: 0,
            }
        }
        fn ask(&self, cue: Cue, at: u64) -> Verdict {
            let now = self.start + ms(at);
            self.rules.judge(cue, ms(500), now, now)
        }
        /// Asks, and plays it if it may.
        fn play(&mut self, cue: Cue, at: u64, heard: u64) -> bool {
            let is_now = self.ask(cue, at) != Verdict::No;
            if is_now {
                self.id += 1;
                self.rules.begins(Playing {
                    cue,
                    id: self.id,
                    began: self.start + ms(at),
                    heard: ms(heard),
                });
            }
            is_now
        }
    }

    #[test]
    fn the_stronger_one_wins_and_the_other_is_not_kept() {
        let order = [
            Cue::Paw,
            Cue::Memory,
            Cue::Button,
            Cue::Heard,
            Cue::Listening,
            Cue::HeadsUp,
            Cue::Sent,
            Cue::Stuck,
            Cue::NeedsYou,
            Cue::Stopped,
        ];
        for (i, first) in order.iter().enumerate() {
            for (j, second) in order.iter().enumerate() {
                let mut clock = Clock::new();
                assert!(clock.play(*first, 0, 1_000));
                if i != j {
                    assert_eq!(
                        clock.ask(*second, 100) != Verdict::No,
                        j > i,
                        "{first:?}, {second:?}"
                    );
                }
                assert_ne!(clock.ask(*second, 1_000), Verdict::No, "it has faded");
            }
        }
    }

    #[test]
    fn the_answer_comes_exactly_at_the_end_of_the_heads_up() {
        let mut clock = Clock::new();
        assert!(clock.play(Cue::HeadsUp, 0, 1_960));
        assert_eq!(clock.ask(Cue::Sent, 1_970), Verdict::AfterHeadsUp(1));
        assert_eq!(clock.ask(Cue::Sent, 2_000), Verdict::Now);
        assert_eq!(clock.ask(Cue::Stopped, 1_200), Verdict::Now);
    }

    #[test]
    fn nobody_is_talked_over() {
        let mut clock = Clock::new();
        clock.rules.person = true;
        for cue in Cue::ALL {
            let verdict = clock.ask(cue, 0);
            let waits = cue == Cue::Stopped || cue == Cue::Sleeping;
            assert_eq!(
                verdict,
                if waits { Verdict::NotYet } else { Verdict::No },
                "{cue:?}"
            );
        }
        (clock.rules.person, clock.rules.tip) = (false, true);
        assert_eq!(clock.ask(Cue::NeedsYou, 0), Verdict::No);
        clock.rules.tip = false;
        assert_eq!(clock.ask(Cue::NeedsYou, 0), Verdict::Now);
    }

    #[test]
    fn an_open_microphone_hears_only_short_ones() {
        let mut clock = Clock::new();
        let now = clock.start;
        for ear in [Ear::Opening, Ear::Open] {
            clock.rules.ear = ear;
            let judge = |cue, heard| clock.rules.judge(cue, ms(heard), now, now);
            assert_eq!(judge(Cue::Stuck, 1_500), Verdict::Now);
            assert_eq!(judge(Cue::HeadsUp, 1_960), Verdict::No);
            assert_eq!(judge(Cue::Sleeping, 2_700), Verdict::NotYet);
        }
    }

    #[test]
    fn calls_a_focus_a_shared_screen_and_voice_over_are_left_alone() {
        let quiet: [fn(&mut Facts); 4] = [
            |f| f.in_call = true,
            |f| f.in_focus = true,
            |f| f.is_shared = true,
            |f| f.voice_over = true,
        ];
        for change in quiet {
            let mut clock = Clock::new();
            change(&mut clock.rules.facts);
            assert!(Cue::ALL.iter().all(|c| clock.ask(*c, 0) == Verdict::No));
        }
        let mut clock = Clock::new();
        clock.rules.is_on = false;
        assert_eq!(clock.ask(Cue::Stopped, 0), Verdict::No);
    }

    #[test]
    fn a_sound_is_never_late() {
        let clock = Clock::new();
        let judge = |cue, late| {
            let now = clock.start + ms(late);
            clock.rules.judge(cue, ms(300), clock.start, now)
        };
        assert_eq!(judge(Cue::Sent, 150), Verdict::Now);
        assert_eq!(judge(Cue::Sent, 151), Verdict::No);
        assert_eq!(judge(Cue::Stopped, 400), Verdict::Now);
        assert_eq!(judge(Cue::Stopped, 401), Verdict::No);
    }

    #[test]
    fn rows_keep_their_distance() {
        let mut clock = Clock::new();
        assert!(clock.play(Cue::Step, 0, 160));
        assert!(!clock.play(Cue::Step, 399, 160));
        assert!(clock.play(Cue::Step, 400, 160));
        assert!(clock.play(Cue::Heard, 1_000, 600));
        assert!(
            !clock.play(Cue::Step, 2_099, 160),
            "0.5 s after it has faded"
        );
        assert!(clock.play(Cue::Step, 2_100, 160));

        assert!(clock.play(Cue::Bark, 5_000, 250));
        assert!(!clock.play(Cue::Bark, 5_200, 250));
        assert!(clock.play(Cue::Bark, 5_250, 250));

        assert!(clock.play(Cue::Leaf, 10_000, 500));
        assert!(!clock.play(Cue::Leaf, 17_999, 500));
        assert!(clock.play(Cue::Leaf, 18_000, 500));
    }

    #[test]
    fn tip_says_a_word_once_a_minute() {
        let mut clock = Clock::new();
        assert!(clock.play(Cue::Hello, 0, 600));
        assert!(!clock.play(Cue::Curious, 59_999, 600));
        assert!(clock.play(Cue::Pleased, 60_000, 600));
    }

    #[test]
    fn the_landing_follows_the_leap() {
        let mut clock = Clock::new();
        assert!(clock.play(Cue::Leap, 0, 1_700));
        assert!(!clock.play(Cue::Memory, 1_000, 500));
        assert!(clock.play(Cue::Landing, 1_250, 1_000));
    }

    #[test]
    fn what_was_cut_off_stands_in_nobodys_way() {
        let mut clock = Clock::new();
        assert!(clock.play(Cue::HeadsUp, 0, 2_000));
        clock.rules.ended(clock.start + ms(500));
        assert_eq!(clock.ask(Cue::Heard, 501), Verdict::Now);
    }
}
