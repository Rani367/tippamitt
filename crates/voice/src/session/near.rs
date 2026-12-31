//! Tells the person from a television and from people at the other end of the room. How loud the person is at this microphone
//! is known from what they have said to Tip. While others talk all the time and are much quieter than that, they do not count
//! as speech, so nothing is written down for them, and a "stop" of the person stands on its own.
//!
//! Loudness says nothing about what the Mac plays itself. Its loudspeakers are nearer to its microphone than anybody.

use crate::{FRAME, duration};

/// Quieter than the person by this factor of the power, 9 dB, it is somebody else.
const FAR: f32 = 0.126;
/// Between two loud syllables there are quiet ones: 190 ms.
const SYLLABLES: u32 = 6;
/// So many seconds of others make it a room with others in it. Before that a quiet voice may well be the person, who has
/// leant back.
const ENOUGH: f32 = 3.0;
/// They are remembered for this many seconds of talk, and forgotten four times as slowly as they were noticed.
const MOST: f32 = 6.0;
const FORGETS: f32 = 0.25;
/// Fewer frames of speech say nothing about how loud somebody is.
const FEWEST: usize = 10;

#[derive(Default)]
pub(super) struct Near {
    /// Power of the louder half of what they said last.
    person: Option<f32>,
    /// Of each frame of what they are saying now.
    saying: Vec<f32>,
    /// Seconds in which others were heard lately.
    others: f32,
    /// Frames for which the last loud syllable still counts.
    left: u32,
}

impl Near {
    /// The person says this to Tip.
    pub fn learn(&mut self, power: f32) {
        self.saying.push(power);
    }

    /// They have finished.
    pub fn learnt(&mut self) {
        let mut all = std::mem::take(&mut self.saying);
        if all.len() < FEWEST {
            return;
        }
        all.sort_by(f32::total_cmp);
        let loud = &all[all.len() / 2..];
        self.person = Some(loud.iter().sum::<f32>() / loud.len() as f32);
    }

    /// Whether a frame may be the person.
    pub fn may_be_them(&mut self, power: f32, is_speech: bool) -> bool {
        let Some(person) = self.person else {
            return true;
        };
        self.left = if power >= FAR * person {
            SYLLABLES
        } else {
            self.left.saturating_sub(1)
        };
        let is_near = self.left > 0;
        let time = duration(FRAME).as_secs_f32();
        if !is_speech {
            self.others = (self.others - FORGETS * time).max(0.0);
        } else if !is_near {
            self.others = (self.others + time).min(MOST);
        }
        is_near || !self.is_among_others()
    }

    pub fn is_among_others(&self) -> bool {
        self.others >= ENOUGH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERSON: f32 = 0.01;

    fn after_a_request() -> Near {
        let mut near = Near::default();
        (0..40).for_each(|i| near.learn(if i % 2 == 0 { PERSON } else { PERSON / 50.0 }));
        near.learnt();
        near
    }

    fn frames(seconds: f32) -> usize {
        (seconds / duration(FRAME).as_secs_f32()) as usize
    }

    #[test]
    fn somebody_far_away_stops_counting_and_the_person_never_does() {
        let mut near = after_a_request();
        let far = PERSON / 16.0;
        let counted = (0..frames(20.0)).filter(|_| near.may_be_them(far, true));
        let counted = counted.count();
        assert!((frames(2.5)..frames(3.5)).contains(&counted), "{counted}");
        for _ in 0..5 {
            assert!(near.may_be_them(PERSON / 4.0, true), "a soft word");
            assert!(near.may_be_them(far, true), "within a word");
            (0..20).for_each(|_| _ = near.may_be_them(far, true));
            assert!(!near.may_be_them(far, true));
        }
    }

    #[test]
    fn whoever_has_leant_back_is_heard_in_a_quiet_room() {
        let mut near = after_a_request();
        for _ in 0..10 {
            assert!((0..frames(1.0)).all(|_| near.may_be_them(PERSON / 30.0, true)));
            (0..frames(8.0)).for_each(|_| _ = near.may_be_them(0.0, false));
        }
    }

    #[test]
    fn without_a_request_everybody_counts() {
        let mut near = Near::default();
        assert!((0..frames(30.0)).all(|_| near.may_be_them(1e-6, true)));
        // A cough is no request.
        (0..3).for_each(|_| near.learn(1.0));
        near.learnt();
        assert!((0..frames(30.0)).all(|_| near.may_be_them(1e-6, true)));
    }
}
