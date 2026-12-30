//! The small sounds that the app plays while somebody may speak.

use crate::resample::Resampler;
use crate::{RATE, VoiceError};
use std::time::Instant;

/// What an [`OwnSounds`] plays at.
const PLAYED_AT: u32 = 48_000;
/// Quieter than this, it is lost in any room.
const SILENCE: f32 = 3e-3;

/// Whatever the app plays beside its own voice: sounds of up to 1.6 s. They do not count as somebody speaking, and whoever
/// speaks over them is still heard. Nothing longer, and no music, while the microphone is open.
pub trait OwnSounds: Send {
    /// Appends what was played since the last call, mixed to one channel at 48 kHz.
    fn played(&mut self, out: &mut Vec<f32>);
    /// The person has begun to speak, or has stopped.
    fn person(&mut self, speaks: bool);
}

/// One of our sounds that can be heard, or could be a moment ago.
#[derive(Clone, Copy)]
pub(super) struct Sounding {
    pub began: Instant,
    pub until: Instant,
}

pub(super) struct Own {
    sounds: Box<dyn OwnSounds>,
    to_reference: Resampler,
    raw: Vec<f32>,
    person: bool,
}

impl Own {
    pub fn new(sounds: Box<dyn OwnSounds>) -> Result<Self, VoiceError> {
        Ok(Self {
            sounds,
            to_reference: Resampler::new(PLAYED_AT, RATE)?,
            raw: Vec::new(),
            person: false,
        })
    }

    /// Mixes what was played into `out`. Returns whether anything could be heard.
    pub fn mix_into(&mut self, out: &mut Vec<f32>) -> bool {
        self.raw.clear();
        self.sounds.played(&mut self.raw);
        let mut own = Vec::new();
        if let Err(e) = self.to_reference.push(&self.raw, &mut own) {
            tracing::debug!(error = %e, "echo reference was skipped");
        }
        out.resize(out.len().max(own.len()), 0.0);
        for (sample, own) in out.iter_mut().zip(&own) {
            *sample += own;
        }
        self.raw.iter().any(|s| s.abs() > SILENCE)
    }

    /// Drops what was played while nobody listened.
    pub fn forget(&mut self) {
        self.raw.clear();
        self.sounds.played(&mut self.raw);
    }

    pub fn tell(&mut self, speaks: bool) {
        if self.person != speaks {
            self.person = speaks;
            self.sounds.person(speaks);
        }
    }
}
