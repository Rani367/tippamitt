//! Is somebody talking?

use crate::{FRAME, RATE};
use std::f32::consts::TAU;

/// Scores one frame at a time. Implementations keep their own history between frames.
pub trait VoiceActivity: Send {
    /// Probability of speech in `frame`, which holds [`FRAME`] samples at [`RATE`].
    fn probability(&mut self, frame: &[f32]) -> f32;
    /// Forget everything, because the microphone was reopened.
    fn reset(&mut self);
    /// Whether it is certain that nobody spoke since the last reset. Recognisers can take a click for
    /// "yes" or "no", so whatever they say then is not reported.
    fn heard_nobody(&self) -> bool {
        false
    }
}

/// Compares loudness with a noise floor that follows the room. It cannot tell speech from other
/// sounds that stand out, such as music or a door.
pub struct EnergyVad {
    floor: Option<f32>,
    /// High-pass filter state: last input and last output.
    filter: (f32, f32),
}

/// Below this, a frame is silence whatever the floor says.
const QUIETEST_DB: f32 = -58.0;
const LOWEST_FLOOR_DB: f32 = -72.0;
/// Speech in the very first frame must not be taken for the room.
const HIGHEST_FIRST_FLOOR_DB: f32 = -45.0;
/// 2 dB per second, so a sentence does not raise the floor but a new fan does.
const FLOOR_RISE_DB: f32 = 2.0 * FRAME as f32 / RATE as f32;
/// Distance above the floor that counts as an even chance of speech.
const MARGIN_DB: f32 = 10.0;

impl EnergyVad {
    pub fn new() -> Self {
        Self {
            floor: None,
            filter: (0.0, 0.0),
        }
    }

    /// Loudness without the rumble below about 120 Hz.
    fn loudness(&mut self, frame: &[f32]) -> f32 {
        let keep = 1.0 / (1.0 + TAU * 120.0 / RATE as f32);
        let (mut last_in, mut last_out) = self.filter;
        let mut sum = 0.0;
        for &sample in frame {
            last_out = keep * (last_out + sample - last_in);
            last_in = sample;
            sum += last_out * last_out;
        }
        self.filter = (last_in, last_out);
        10.0 * (sum / frame.len().max(1) as f32).max(1e-10).log10()
    }
}

impl Default for EnergyVad {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceActivity for EnergyVad {
    fn probability(&mut self, frame: &[f32]) -> f32 {
        let db = self.loudness(frame);
        let floor = match self.floor {
            None => db.min(HIGHEST_FIRST_FLOOR_DB),
            Some(floor) if db < floor => floor + 0.5 * (db - floor),
            Some(floor) => (floor + FLOOR_RISE_DB).min(db),
        }
        .max(LOWEST_FLOOR_DB);
        self.floor = Some(floor);
        if db < QUIETEST_DB {
            return 0.0;
        }
        1.0 / (1.0 + (-(db - floor - MARGIN_DB) / 1.5).exp())
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

/// Turns scores into a steady yes or no. Speech must last `onset` frames to count.
#[derive(Default)]
pub struct Hysteresis {
    speaking: bool,
    run: u32,
}

const ENTER: f32 = 0.5;
const LEAVE: f32 = 0.35;

impl Hysteresis {
    pub fn speaking(&self) -> bool {
        self.speaking
    }

    pub fn update(&mut self, probability: f32, onset: u32) -> bool {
        if self.speaking {
            self.speaking = probability >= LEAVE;
            self.run = 0;
        } else if probability >= ENTER {
            self.run += 1;
            self.speaking = self.run >= onset;
        } else {
            // One weak frame inside a word should not restart the count.
            self.run = self.run.saturating_sub(1);
        }
        self.speaking
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise in -1..=1.
    fn noise(seed: &mut u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn frame(seed: &mut u32, noise_level: f32, voice: f32) -> Vec<f32> {
        (0..FRAME)
            .map(|i| {
                noise_level * noise(seed) + voice * (TAU * 220.0 * i as f32 / RATE as f32).sin()
            })
            .collect()
    }

    #[test]
    fn finds_speech_in_quiet_and_noisy_rooms() {
        for level in [0.0005, 0.005, 0.02] {
            let (mut vad, mut seed) = (EnergyVad::new(), 7);
            // A noisy room needs time for the floor to settle.
            let settled: Vec<f32> = (0..400)
                .map(|_| vad.probability(&frame(&mut seed, level, 0.0)))
                .collect();
            assert!(
                settled[300..].iter().all(|&p| p < LEAVE),
                "noise {level} counted as speech"
            );
            let speech: Vec<f32> = (0..90)
                .map(|_| vad.probability(&frame(&mut seed, level, level * 10.0 + 0.02)))
                .collect();
            assert!(
                speech.iter().all(|&p| p > ENTER),
                "three seconds of speech must stay speech at noise {level}"
            );
            assert!(vad.probability(&frame(&mut seed, level, 0.0)) < LEAVE);
        }
    }

    #[test]
    fn hears_speech_from_the_very_first_frame() {
        let (mut vad, mut seed) = (EnergyVad::new(), 7);
        assert!(vad.probability(&frame(&mut seed, 0.001, 0.1)) > ENTER);
    }

    #[test]
    fn ignores_rumble_and_digital_silence() {
        let mut vad = EnergyVad::new();
        assert_eq!(vad.probability(&[0.0; FRAME]), 0.0);
        let rumble: Vec<f32> = (0..FRAME * 20)
            .map(|i| 0.003 * (TAU * 25.0 * i as f32 / RATE as f32).sin())
            .collect();
        for frame in rumble.chunks(FRAME).skip(1) {
            assert!(vad.probability(frame) < LEAVE);
        }
    }

    #[test]
    fn hysteresis_needs_a_run_and_does_not_flicker() {
        let mut gate = Hysteresis::default();
        assert!(!gate.update(0.9, 2), "a click is not speech");
        assert!(!gate.update(0.0, 2));
        assert!(!gate.update(0.9, 2));
        assert!(gate.update(0.9, 2));
        assert!(
            gate.update(0.4, 2),
            "between the thresholds nothing changes"
        );
        assert!(!gate.update(0.1, 2));
        assert!(!gate.update(0.4, 2));
    }
}
