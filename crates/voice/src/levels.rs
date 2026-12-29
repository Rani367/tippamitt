//! What the interface draws while someone talks.

use crate::{BLOCK, RATE};
use contract::voice::Levels;
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const BANDS: usize = 16;
const WINDOW: usize = 512;
const LOWEST_HZ: f32 = 90.0;
const HIGHEST_HZ: f32 = 7_000.0;
/// Loudness shown as empty and as full, in dB below full scale.
const LEVEL_DB: (f32, f32) = (-58.0, -14.0);
const BAND_DB: (f32, f32) = (-66.0, -24.0);
/// Speech gets quieter towards high frequencies. This evens the bands out.
const TILT_DB_PER_OCTAVE: f32 = 3.0;
const ATTACK_SECONDS: f32 = 0.015;
const RELEASE_SECONDS: f32 = 0.18;

/// Lock-free levels, written by the voice worker and read by the interface ticker.
///
/// Fields are independent. A reader may see bands from two steps 10 ms apart, which does not show.
#[derive(Default)]
pub struct LevelMeter {
    level: AtomicU32,
    speaking: AtomicBool,
    bands: [AtomicU32; BANDS],
}

impl LevelMeter {
    pub fn read(&self) -> Levels {
        Levels {
            level: f32::from_bits(self.level.load(Ordering::Relaxed)),
            speaking: self.speaking.load(Ordering::Relaxed),
            bands: std::array::from_fn(|i| f32::from_bits(self.bands[i].load(Ordering::Relaxed))),
        }
    }

    pub(crate) fn write(&self, levels: &Levels) {
        self.level.store(levels.level.to_bits(), Ordering::Relaxed);
        self.speaking.store(levels.speaking, Ordering::Relaxed);
        for (slot, band) in self.bands.iter().zip(levels.bands) {
            slot.store(band.to_bits(), Ordering::Relaxed);
        }
    }
}

/// Turns 10 ms blocks into smoothed levels.
pub(crate) struct LevelAnalyser {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    recent: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    /// First and one-past-last spectrum bin of each band, and its tilt in dB.
    bands: [(usize, usize, f32); BANDS],
    shown: Levels,
}

impl LevelAnalyser {
    pub fn new() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(WINDOW);
        let hz_per_bin = RATE as f32 / WINDOW as f32;
        let edge = |i: usize| LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf(i as f32 / BANDS as f32);
        let mut next = (LOWEST_HZ / hz_per_bin) as usize;
        let bands = std::array::from_fn(|i| {
            let first = next;
            // Low bands are narrower than one bin, so give each at least one of its own.
            next = ((edge(i + 1) / hz_per_bin).round() as usize).max(first + 1);
            let centre = (first + next) as f32 / 2.0 * hz_per_bin;
            (first, next, TILT_DB_PER_OCTAVE * (centre / 500.0).log2())
        });
        Self {
            window: (0..WINDOW)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos())
                .collect(),
            recent: vec![0.0; WINDOW],
            input: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            fft,
            bands,
            shown: Levels::default(),
        }
    }

    pub fn update(&mut self, block: &[f32], speaking: bool) -> &Levels {
        let block = &block[block.len().saturating_sub(WINDOW)..];
        self.recent.drain(..block.len());
        self.recent.extend_from_slice(block);
        for ((out, sample), weight) in self.input.iter_mut().zip(&self.recent).zip(&self.window) {
            *out = sample * weight;
        }
        if self
            .fft
            .process(&mut self.input, &mut self.spectrum)
            .is_err()
        {
            return &self.shown;
        }
        let step = block.len() as f32 / RATE as f32;
        let power = block.iter().map(|s| s * s).sum::<f32>() / block.len().max(1) as f32;
        self.shown.level = glide(self.shown.level, scale(power, 0.0, LEVEL_DB), step);
        self.shown.speaking = speaking;
        // Undoes the transform's gain and the loss from the Hann window.
        let gain = 2.0 / ((WINDOW * WINDOW) as f32 * 0.375);
        for (shown, &(first, end, tilt)) in self.shown.bands.iter_mut().zip(&self.bands) {
            let power = gain
                * self.spectrum[first..end]
                    .iter()
                    .map(|bin| bin.norm_sqr())
                    .sum::<f32>();
            *shown = glide(*shown, scale(power, tilt, BAND_DB), step);
        }
        &self.shown
    }
}

fn scale(power: f32, tilt: f32, (empty, full): (f32, f32)) -> f32 {
    let db = 10.0 * power.max(1e-12).log10() + tilt;
    ((db - empty) / (full - empty)).clamp(0.0, 1.0)
}

/// Quick to rise and slow to fall, which reads as lively without flicker.
fn glide(from: f32, to: f32, seconds: f32) -> f32 {
    let time = if to > from {
        ATTACK_SECONDS
    } else {
        RELEASE_SECONDS
    };
    to + (from - to) * (-seconds / time).exp()
}

const _: () = assert!(BLOCK <= WINDOW);

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, amplitude: f32, from: usize) -> Vec<f32> {
        (from..from + BLOCK)
            .map(|i| amplitude * (TAU * hz * i as f32 / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn a_tone_lights_its_own_band_and_everything_stays_in_range() {
        for (hz, expected) in [(100.0, 0..=1), (1_000.0, 8..=9), (6_500.0, 15..=15)] {
            let mut analyser = LevelAnalyser::new();
            for step in 0..30 {
                analyser.update(&tone(hz, 0.05, step * BLOCK), true);
            }
            let bands = analyser.shown.bands;
            let loudest = (0..BANDS)
                .max_by(|&a, &b| bands[a].total_cmp(&bands[b]))
                .unwrap();
            assert!(
                expected.contains(&loudest),
                "{hz} Hz lit band {loudest}: {bands:?}"
            );
            assert!(bands.iter().all(|b| (0.0..=1.0).contains(b)));
        }
        let mut analyser = LevelAnalyser::new();
        let clipped = analyser.update(&[1.0; BLOCK], true);
        assert!(clipped.level <= 1.0);
    }

    #[test]
    fn rises_fast_and_falls_slowly() {
        let mut analyser = LevelAnalyser::new();
        for step in 0..5 {
            analyser.update(&tone(400.0, 0.3, step * BLOCK), true);
        }
        let peak = analyser.shown.level;
        assert!(
            peak > 0.85,
            "50 ms of speech should nearly fill the meter: {peak}"
        );
        for _ in 0..5 {
            analyser.update(&[0.0; BLOCK], false);
        }
        assert!(
            analyser.shown.level > 0.6 * peak,
            "50 ms of silence must not drop it"
        );
        for _ in 0..100 {
            analyser.update(&[0.0; BLOCK], false);
        }
        assert!(analyser.shown.level < 0.01);
    }

    #[test]
    fn meter_returns_what_was_written() {
        let meter = LevelMeter::default();
        let levels = Levels {
            level: 0.25,
            speaking: true,
            bands: std::array::from_fn(|i| i as f32 / 16.0),
        };
        meter.write(&levels);
        assert_eq!(meter.read(), levels);
    }
}
