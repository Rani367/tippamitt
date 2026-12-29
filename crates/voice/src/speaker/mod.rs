//! Speech output: a synthesiser renders to memory and a player owns the loudspeaker.
//!
//! Playing the samples ourselves gives a clean fade when the person interrupts, and an exact
//! reference for echo cancellation.

mod apple;
mod output;
#[cfg(feature = "phonon")]
mod phonon;
mod player;
mod polyglot;

pub use apple::AppleSynthesizer;
pub use output::{AudioOutput, Mixer, Speakers};
#[cfg(feature = "phonon")]
pub use phonon::PHONON;
#[cfg(feature = "phonon")]
pub(crate) use phonon::Phonon;
pub use player::PlayerSpeaker;
pub(crate) use polyglot::Polyglot;

use crate::VoiceError;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// What the session needs from speech output. All calls return quickly, apart from `warm_up`.
pub trait Speaker: Send {
    /// Loads the voice without making a sound.
    fn warm_up(&mut self);
    /// Queues text after whatever is already being said.
    fn say(&mut self, text: &str) -> Result<(), VoiceError>;
    /// The language of the texts that follow, such as `he-IL`, or `None` for the person's first one. A speaker with one
    /// voice has nothing to change.
    fn set_language(&mut self, _language: Option<&str>) {}
    /// Drops queued text and silences the current sound over `time`.
    fn fade_out(&mut self, time: Duration);
    /// True until the last sound has left the loudspeaker.
    fn talking(&self) -> bool;
    /// Moves audio along. Call every 10 ms or so while [`talking`](Self::talking).
    fn pump(&mut self, now: Instant) -> Result<(), VoiceError>;
    /// Appends what was played since the last call, as 16 kHz mono.
    fn played(&mut self, out: &mut Vec<f32>);
}

/// Rendered speech, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Pcm {
    Samples { mono: Vec<f32>, rate: u32 },
    End,
}

/// Text to samples.
pub trait Synthesizer: Send {
    /// Loads the voice for `language`, such as `he-IL`.
    fn warm_up(&mut self, language: &str);
    /// Starts rendering and returns at once. Dropping the receiver abandons the text. An empty `language` stands for that
    /// of the system.
    fn render(&mut self, text: &str, language: &str) -> Result<Receiver<Pcm>, VoiceError>;
    /// Stops all rendering that is under way.
    fn stop(&mut self);
}

/// Any kind of English, such as `en-IL`.
#[cfg(any(feature = "parakeet", feature = "phonon"))]
pub(crate) fn is_english(language: &str) -> bool {
    let primary = language.split(['-', '_']).next().unwrap_or_default();
    primary.eq_ignore_ascii_case("en")
}
