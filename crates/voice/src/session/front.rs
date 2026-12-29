//! From raw microphone samples to clean 16 kHz frames.

use crate::capture::InputFormat;
use crate::echo::EchoCanceller;
use crate::levels::LevelAnalyser;
use crate::resample::{Resampler, mix_down};
use crate::{BLOCK, LevelMeter, RATE, VoiceError};

pub(super) struct FrontEnd {
    channels: usize,
    resampler: Resampler,
    echo: EchoCanceller,
    analyser: LevelAnalyser,
    mono: Vec<f32>,
    /// 16 kHz samples that do not fill a block yet.
    pending: Vec<f32>,
    reference: Vec<f32>,
}

impl FrontEnd {
    pub fn new(format: InputFormat) -> Result<Self, VoiceError> {
        Ok(Self {
            channels: usize::from(format.channels),
            resampler: Resampler::new(format.rate, RATE)?,
            echo: EchoCanceller::new(),
            analyser: LevelAnalyser::new(),
            mono: Vec::new(),
            pending: Vec::new(),
            reference: Vec::new(),
        })
    }

    /// What the loudspeaker played since the last call. Empty while the app is silent.
    pub fn played(&mut self, samples: &[f32]) {
        self.reference.extend_from_slice(samples);
        let whole = self.reference.len() / BLOCK * BLOCK;
        for block in self.reference[..whole].chunks(BLOCK) {
            self.echo.played(block);
        }
        self.reference.drain(..whole);
    }

    /// Appends clean samples to `out` and updates the meter.
    pub fn process(
        &mut self,
        raw: &[f32],
        cancel_echo: bool,
        speaking: bool,
        meter: &LevelMeter,
        out: &mut Vec<f32>,
    ) -> Result<(), VoiceError> {
        self.mono.clear();
        mix_down(raw, self.channels, &mut self.mono);
        self.resampler.push(&self.mono, &mut self.pending)?;
        let whole = self.pending.len() / BLOCK * BLOCK;
        for block in self.pending[..whole].chunks_mut(BLOCK) {
            if cancel_echo {
                self.echo.clean(block);
            }
            meter.write(self.analyser.update(block, speaking));
        }
        out.extend(self.pending.drain(..whole));
        Ok(())
    }
}
