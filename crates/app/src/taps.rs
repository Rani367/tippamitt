//! Four short wooden taps, made from numbers. The build script writes them as WAV files into the program.
//!
//! Wood that is struck rings for a few hundredths of a second in a few tones that do not belong to one scale, after a
//! very short click. Nothing here sustains, and there is no echo.

use std::f32::consts::TAU;

pub const RATE: u32 = 48_000;
/// Room for the last tap to die away.
const TAIL: f32 = 0.055;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tap {
    /// Two, rising.
    Listening,
    /// Two, apart.
    NeedsYou,
    /// One, low.
    Done,
    /// One, muted.
    Stopped,
}

impl Tap {
    pub const ALL: [Tap; 4] = [Tap::Listening, Tap::NeedsYou, Tap::Done, Tap::Stopped];

    pub fn name(self) -> &'static str {
        match self {
            Tap::Listening => "listening",
            Tap::NeedsYou => "needs-you",
            Tap::Done => "done",
            Tap::Stopped => "stopped",
        }
    }

    /// Start in seconds, pitch in hertz, loudness, and how fast it dies away.
    fn strikes(self) -> &'static [(f32, f32, f32, f32)] {
        match self {
            Tap::Listening => &[(0.0, 620.0, 0.55, 95.0), (0.052, 830.0, 0.62, 95.0)],
            Tap::NeedsYou => &[(0.0, 700.0, 0.7, 80.0), (0.115, 700.0, 0.7, 80.0)],
            Tap::Done => &[(0.0, 392.0, 0.75, 62.0)],
            Tap::Stopped => &[(0.0, 300.0, 0.45, 150.0)],
        }
    }

    pub fn samples(self) -> Vec<f32> {
        let strikes = self.strikes();
        let last = strikes.last().map_or(0.0, |s| s.0);
        let mut out = vec![0.0; ((last + TAIL) * RATE as f32) as usize];
        for &(start, pitch, loudness, decay) in strikes {
            let first = (start * RATE as f32) as usize;
            for (i, slot) in out[first..].iter_mut().enumerate() {
                *slot += loudness * strike(i, pitch, decay);
            }
        }
        // The cut at the end must not click.
        let fade = RATE as usize / 100;
        let from = out.len() - fade;
        for (i, slot) in out[from..].iter_mut().enumerate() {
            *slot *= 1.0 - i as f32 / fade as f32;
        }
        out
    }

    /// 16-bit mono.
    pub fn wav(self) -> Vec<u8> {
        let data: Vec<u8> = self
            .samples()
            .iter()
            .flat_map(|s| ((s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).to_le_bytes())
            .collect();
        let length = data.len() as u32;
        let mut out = Vec::with_capacity(44 + data.len());
        out.extend(b"RIFF");
        out.extend((36 + length).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        // PCM, one channel.
        out.extend([1, 0, 1, 0]);
        out.extend(RATE.to_le_bytes());
        out.extend((RATE * 2).to_le_bytes());
        // Two bytes a frame, sixteen bits a sample.
        out.extend([2, 0, 16, 0]);
        out.extend(b"data");
        out.extend(length.to_le_bytes());
        out.extend(data);
        out
    }
}

/// One knock, `i` samples after it. The higher tones of a wooden bar die away first.
fn strike(i: usize, pitch: f32, decay: f32) -> f32 {
    const TONES: [(f32, f32, f32); 3] = [(1.0, 1.0, 1.0), (2.76, 0.32, 1.9), (5.4, 0.12, 3.2)];
    let t = i as f32 / RATE as f32;
    let rise = (t / 0.0008).min(1.0);
    let body: f32 = TONES
        .iter()
        .map(|(ratio, share, faster)| {
            share * (TAU * pitch * ratio * t).sin() * (-decay * faster * t).exp()
        })
        .sum();
    rise * (0.72 * body + 0.18 * noise(i) * (-1_400.0 * t).exp())
}

/// The same grain every time, so that every build has the same sounds.
fn noise(i: usize) -> f32 {
    let x = (i as u32).wrapping_mul(0x9E37_79B9);
    let x = (x ^ (x >> 15)).wrapping_mul(0x85EB_CA6B);
    ((x >> 16) as f32 / 32_768.0) - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudness(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn every_tap_is_short_dry_and_within_range() {
        for tap in Tap::ALL {
            let samples = tap.samples();
            let ms = samples.len() as u32 * 1_000 / RATE;
            assert!((40..180).contains(&ms), "{tap:?} takes {ms} ms");
            assert!(samples.iter().all(|s| s.is_finite() && s.abs() < 0.95));
            let end = &samples[samples.len() - 240..];
            assert!(
                loudness(end) < loudness(&samples) / 20.0,
                "{tap:?} rings on"
            );
            assert!(samples[0].abs() < 0.01);
        }
    }

    /// Upward crossings of zero in the ringing part tell the pitch.
    fn pitch(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count()
    }

    #[test]
    fn listening_rises_and_the_others_are_told_apart() {
        let part = |tap: Tap, from: f32| {
            let start = (from * RATE as f32) as usize;
            tap.samples()[start..start + RATE as usize / 50].to_vec()
        };
        assert!(pitch(&part(Tap::Listening, 0.066)) > pitch(&part(Tap::Listening, 0.014)));
        assert!(pitch(&part(Tap::Done, 0.014)) < pitch(&part(Tap::NeedsYou, 0.014)));
        assert!(loudness(&Tap::Stopped.samples()) < loudness(&Tap::Done.samples()) / 1.5);
    }

    #[test]
    fn the_file_says_what_it_holds() {
        let (wav, samples) = (Tap::Done.wav(), Tap::Done.samples().len());
        assert_eq!((&wav[..4], &wav[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
        assert_eq!(wav.len(), 44 + samples * 2);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), RATE);
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
    }
}
