//! Recording for the test with a developer's own voice. The app is built without this.

use crate::resample::{Resampler, mix_down};
use crate::{AudioInput, InputFormat, RATE, VoiceError};

/// Everything a microphone delivered, as mono samples at [`RATE`].
pub struct Take {
    pub samples: Vec<f32>,
    channels: usize,
    resampler: Resampler,
    raw: Vec<f32>,
    mono: Vec<f32>,
}

impl Take {
    pub fn new(format: InputFormat) -> Result<Self, VoiceError> {
        Ok(Self {
            samples: Vec::new(),
            channels: usize::from(format.channels),
            resampler: Resampler::new(format.rate, RATE)?,
            raw: Vec::new(),
            mono: Vec::new(),
        })
    }

    /// Takes over what has arrived since the last call.
    pub fn read(&mut self, input: &mut dyn AudioInput) -> Result<(), VoiceError> {
        self.raw.clear();
        self.mono.clear();
        input.read(&mut self.raw)?;
        mix_down(&self.raw, self.channels, &mut self.mono);
        self.resampler.push(&self.mono, &mut self.samples)
    }
}
