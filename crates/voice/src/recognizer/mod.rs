//! Speech to text.

mod apple;
mod choice;
mod languages;
mod merge;
mod pair;
mod sound;

pub use apple::AppleRecognizer;
pub(crate) use apple::{c_string, within};
pub use languages::{Heard, fetch_language, find_languages, language_of};
pub use pair::Pair;

use crate::VoiceError;

/// The text of one utterance so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transcript {
    /// Unlikely to change. Only [`Update::Done`] is certain, because a final pass may correct it.
    pub committed: String,
    /// The recogniser's current guess for what follows.
    pub tentative: String,
}

impl Transcript {
    pub fn full(&self) -> String {
        format!("{}{}", self.committed, self.tentative)
    }

    pub fn is_empty(&self) -> bool {
        self.committed.trim().is_empty() && self.tentative.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    /// The language of what follows, such as `he-IL`. It can change once the recogniser is surer of another one.
    Language(String),
    Heard(Transcript),
    /// The complete text. Nothing follows.
    Done(String),
    /// Nothing follows.
    Failed(VoiceError),
}

/// Makes one [`Utterance`] per turn. Everything must stay on this Mac.
pub trait Recognizer: Send {
    /// Loads the model, so that the first utterance starts quickly. May block, but not for ever: the
    /// session can do nothing else meanwhile.
    fn prepare(&mut self) -> Result<(), VoiceError>;
    /// Lets go of whatever holds much memory and can be loaded again in a moment. The next utterance does that by itself.
    fn rest(&mut self) {}
    /// Gives back all the memory that [`prepare`](Self::prepare) took, for somebody who no longer speaks. What macOS holds
    /// goes as well, and takes longer to come back.
    fn let_go(&mut self) {
        self.rest();
    }
    /// `vocabulary` lists names likely to be said, such as apps and contacts.
    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError>;
}

/// One turn being transcribed. Dropping it cancels the work.
///
/// Calls come from the voice worker every 10 ms and must not block. An implementation that
/// computes in the calling process needs a thread of its own.
pub trait Utterance: Send {
    /// 16 kHz mono samples.
    fn feed(&mut self, samples: &[f32]);
    /// The person paused, and may go on. A chance to start a final pass early.
    fn paused(&mut self) {}
    /// They went on after [`paused`](Self::paused).
    fn resumed(&mut self) {}
    /// Whether an [`Update::Heard`] always follows a pause, even with the same text. The session then
    /// reports the pause with that text, instead of an older one that may lack the last words.
    fn answers_pauses(&self) -> bool {
        false
    }
    /// No more audio. [`Update::Done`] or [`Update::Failed`] follows.
    fn finish(&mut self);
    /// The newest state, if it changed since the last call.
    fn poll(&mut self) -> Option<Update>;
}

/// Whether `locale`, such as `en-US`, is one for English.
pub(crate) fn is_english(locale: &str) -> bool {
    let language = locale.split(['-', '_']).next().unwrap_or_default();
    language.eq_ignore_ascii_case("en")
}
