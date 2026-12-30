//! Tip's sounds and the music of the tour.
//!
//! [`Player`] is told what happens and decides what may be heard: one sound at a time, the stronger one first, nothing
//! while somebody speaks, and nothing in a call, in a Focus, beside VoiceOver or on a shared screen. The rules are those of
//! `assets/sound/effects.md`. Nothing is open and nothing is in memory while there is nothing to hear.

mod clip;
mod cue;
mod error;
mod list;
mod mixer;
mod output;
mod player;
mod rules;
mod score;
mod shelf;
mod surroundings;

pub use clip::{Clip, Frame, Sample, read_frames};
pub use cue::Cue;
pub use error::SoundError;
pub use list::{Entry, LIST, Library, Measure};
pub use mixer::Mixer;
pub use output::{Loudspeaker, Output};
pub use player::{BED, Played, Player, Tour};
pub use rules::Ear;
pub use score::{LEAP_PIECE, STOPS};
pub use surroundings::{Facts, Surroundings};

/// Samples a second, everywhere in here.
pub const RATE: u32 = 48_000;
