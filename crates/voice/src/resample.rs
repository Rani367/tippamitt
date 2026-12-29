//! Sample-rate conversion for one channel, and mixing down to one channel.

use crate::VoiceError;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};

/// Appends the average of each interleaved frame. An incomplete trailing frame is ignored.
pub(crate) fn mix_down(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    if channels <= 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32),
    );
}

/// Streaming converter. Holds back less than 10 ms of input between calls.
pub(crate) struct Resampler {
    /// `None` when both rates are equal.
    fft: Option<Fft<f32>>,
    pending: Vec<f32>,
    scratch: Vec<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Result<Self, VoiceError> {
        if from == 0 || to == 0 {
            return Err(VoiceError::Format(format!("{from} Hz to {to} Hz")));
        }
        if from == to {
            return Ok(Self {
                fft: None,
                pending: Vec::new(),
                scratch: Vec::new(),
            });
        }
        let chunk = (from as usize / 100).max(1);
        let fft = Fft::new(from as usize, to as usize, chunk, 1, FixedSync::Input)
            .map_err(|e| VoiceError::Format(e.to_string()))?;
        let scratch = vec![0.0; fft.output_frames_max()];
        Ok(Self {
            fft: Some(fft),
            pending: Vec::new(),
            scratch,
        })
    }

    /// Converts as much as possible and appends it to `out`.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let Some(fft) = &mut self.fft else {
            out.extend_from_slice(input);
            return Ok(());
        };
        let failed = |e: &dyn std::fmt::Display| VoiceError::Format(e.to_string());
        self.pending.extend_from_slice(input);
        let mut used = 0;
        loop {
            let need = fft.input_frames_next();
            let Some(chunk) = self.pending.get(used..used + need) else {
                break;
            };
            let source = InterleavedSlice::new(chunk, 1, need).map_err(|e| failed(&e))?;
            let room = self.scratch.len();
            let mut target =
                InterleavedSlice::new_mut(&mut self.scratch, 1, room).map_err(|e| failed(&e))?;
            let (read, written) = fft
                .process_into_buffer(&source, &mut target, None)
                .map_err(|e| failed(&e))?;
            out.extend_from_slice(&self.scratch[..written]);
            used += read;
        }
        self.pending.drain(..used);
        Ok(())
    }

    /// Pushes out what is still held back, padded with silence.
    pub fn flush(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let Some(fft) = &self.fft else { return Ok(()) };
        let padding = 2 * fft.input_frames_max() - self.pending.len().min(fft.input_frames_max());
        self.push(&vec![0.0; padding], out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;
    use std::f32::consts::TAU;

    fn tone(rate: u32, hz: f32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| 0.5 * (TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn keeps_speech_and_rejects_what_would_alias() {
        for rate in [8_000, 24_000, 44_100, 48_000, 96_000] {
            let mut out = Vec::new();
            let mut resampler = Resampler::new(rate, RATE).unwrap();
            // Odd sizes, as audio callbacks deliver them.
            for chunk in tone(rate, 1_000.0, 1.0).chunks(313) {
                resampler.push(chunk, &mut out).unwrap();
            }
            assert!(
                out.len().abs_diff(RATE as usize) < 800,
                "{rate}: {} samples",
                out.len()
            );
            let middle = &out[4_000..12_000];
            assert!(
                (rms(middle) - 0.3536).abs() < 0.01,
                "{rate}: {}",
                rms(middle)
            );
            let crossings = middle
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count();
            assert!(
                (499..=501).contains(&crossings),
                "{rate}: {crossings} cycles"
            );
        }

        let mut out = Vec::new();
        Resampler::new(48_000, RATE)
            .unwrap()
            .push(&tone(48_000, 11_000.0, 1.0), &mut out)
            .unwrap();
        assert!(
            rms(&out[4_000..12_000]) < 0.002,
            "11 kHz must not fold into the speech band"
        );
    }

    #[test]
    fn flush_releases_the_last_word() {
        let mut out = Vec::new();
        let mut resampler = Resampler::new(22_050, 48_000).unwrap();
        resampler
            .push(&tone(22_050, 440.0, 0.105), &mut out)
            .unwrap();
        resampler.flush(&mut out).unwrap();
        assert!(out.len() >= 5_040, "{}", out.len());
    }

    #[test]
    fn mixes_channels_and_rejects_impossible_rates() {
        let mut out = Vec::new();
        mix_down(&[1.0, 0.0, 0.5, 0.5, 9.0], 2, &mut out);
        assert_eq!(out, [0.5, 0.5]);
        assert!(matches!(
            Resampler::new(0, RATE),
            Err(VoiceError::Format(_))
        ));
    }
}
