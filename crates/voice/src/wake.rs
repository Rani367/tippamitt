//! Hears one phrase in a stream of 16 kHz samples. Plain arithmetic on one thread, with no model runtime.
//!
//! 32 mel bands every 10 ms, a level that follows slowly, one convolution that halves the rate and six separable ones.
//! Everything is causal, so each stage keeps only the few frames it still needs. The weights are one flat file of
//! little-endian f32, in the order in which [`Wake::load`] takes them.
//!
//! The voices it learned from are all made by Phonon 31M (Apache-2.0). None is Apple's, and none is a person's.

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;

/// 98 KB. How they were made was in docs/specs/keep/voice/training until commit 4688a11.
const WEIGHTS: &[u8] = include_bytes!("../assets/hey-tippamitt.bin");
/// Above this it might be the name, and a recogniser takes a closer look. In prose read aloud that is 28 times an hour.
pub(crate) const MIGHT: f32 = -2.0;
const HOP: usize = crate::BLOCK;
const WINDOW: usize = 400;
const FFT: usize = 512;
const BANDS: usize = 32;

struct Mel {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// First bin and weights of each band.
    bands: Vec<(usize, Vec<f32>)>,
    tail: Vec<f32>,
    input: Vec<f32>,
    bins: Vec<Complex32>,
    scratch: Vec<Complex32>,
    level: Option<f32>,
}

impl Mel {
    fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT);
        let window = (0..WINDOW)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (WINDOW - 1) as f32).cos())
            .collect();
        let hz = |m: f64| 700.0 * (10f64.powf(m / 2595.0) - 1.0);
        let mel = |h: f64| 2595.0 * (1.0 + h / 700.0).log10();
        let (low, high) = (mel(100.0), mel(7600.0));
        let edges: Vec<f64> = (0..BANDS + 2)
            .map(|i| hz(low + (high - low) * i as f64 / (BANDS + 1) as f64))
            .collect();
        let bands = (0..BANDS).map(|i| {
            let (a, b, c) = (edges[i], edges[i + 1], edges[i + 2]);
            let all: Vec<f64> = (0..=FFT / 2)
                .map(|k| {
                    let f = k as f64 * 16_000.0 / FFT as f64;
                    ((f - a) / (b - a)).min((c - f) / (c - b)).max(0.0)
                })
                .collect();
            let sum: f64 = all.iter().sum();
            let from = all.iter().position(|w| *w > 0.0).unwrap_or(0);
            let weights = all[from..]
                .iter()
                .take_while(|w| **w > 0.0)
                .map(|w| (*w / sum) as f32)
                .collect();
            (from, weights)
        });
        Self {
            window,
            bands: bands.collect(),
            tail: Vec::new(),
            input: fft.make_input_vec(),
            bins: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            level: None,
        }
    }

    /// One frame for every hop, once the first window is full.
    fn hop(&mut self, samples: &[f32], out: &mut [f32; BANDS]) -> bool {
        self.tail.extend_from_slice(samples);
        if self.tail.len() < WINDOW {
            return false;
        }
        self.input.fill(0.0);
        for ((x, s), w) in self.input.iter_mut().zip(&self.tail).zip(&self.window) {
            *x = s * w;
        }
        self.tail.drain(..HOP);
        let _ = self
            .fft
            .process_with_scratch(&mut self.input, &mut self.bins, &mut self.scratch);
        for (o, (from, weights)) in out.iter_mut().zip(&self.bands) {
            let power: f32 = self.bins[*from..]
                .iter()
                .zip(weights)
                .map(|(b, w)| b.norm_sqr() * w)
                .sum();
            *o = (power + 1e-7).ln();
        }
        let now = out.iter().sum::<f32>() / BANDS as f32;
        // Follows slowly, about a second behind, so that loudness and distance do not matter.
        let level = self.level.map_or(now, |l| l + 0.01 * (now - l));
        self.level = Some(level);
        out.iter_mut().for_each(|o| *o = (*o - level) / 4.0);
        true
    }
}

/// Depthwise over time, then a mix of the channels, with batch norm folded into the mix.
struct Block {
    channels: usize,
    kernel: usize,
    dilation: usize,
    depth: Vec<f32>,
    mix: Vec<f32>,
    bias: Vec<f32>,
    /// Ring of past inputs, one row for each frame.
    past: Vec<f32>,
    at: usize,
    middle: Vec<f32>,
}

impl Block {
    fn step(&mut self, x: &mut [f32]) {
        let (c, rows) = (self.channels, (self.kernel - 1) * self.dilation + 1);
        self.past[self.at * c..][..c].copy_from_slice(x);
        self.middle.fill(0.0);
        for k in 0..self.kernel {
            let row = (self.at + rows - (self.kernel - 1 - k) * self.dilation) % rows;
            let past = &self.past[row * c..][..c];
            for ((m, p), w) in self
                .middle
                .iter_mut()
                .zip(past)
                .zip(&self.depth[k * c..][..c])
            {
                *m += p * w;
            }
        }
        self.at = (self.at + 1) % rows;
        for ((x, w), b) in x.iter_mut().zip(self.mix.chunks_exact(c)).zip(&self.bias) {
            *x += (dot(w, &self.middle) + b).max(0.0);
        }
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0f32; 8];
    // Every length here is a multiple of eight.
    let (a, b) = (a.as_chunks::<8>().0, b.as_chunks::<8>().0);
    for (a, b) in a.iter().zip(b) {
        for ((lane, a), b) in lanes.iter_mut().zip(a).zip(b) {
            *lane += a * b;
        }
    }
    lanes.iter().sum()
}

pub(crate) struct Wake {
    mel: Mel,
    /// The last five mel frames.
    frames: Vec<[f32; BANDS]>,
    count: usize,
    first: Vec<f32>,
    first_bias: Vec<f32>,
    blocks: Vec<Block>,
    out: Vec<f32>,
    out_bias: f32,
    x: Vec<f32>,
    recent: [f32; 3],
}

impl Wake {
    /// `None` only if the program was built with a broken file, which a test would have noticed.
    pub fn new() -> Option<Self> {
        Self::load(WEIGHTS)
    }

    fn load(bytes: &[u8]) -> Option<Self> {
        let mut all = bytes.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b));
        let c = Some(all.next()? as usize)
            .filter(|c| (8..=1_024).contains(c) && c.is_multiple_of(8))?;
        let mut take = |n: usize| -> Option<Vec<f32>> {
            let v: Vec<f32> = all.by_ref().take(n).collect();
            (v.len() == n).then_some(v)
        };
        let (first, first_bias) = (take(c * 5 * BANDS)?, take(c)?);
        let blocks = [1, 1, 2, 2, 4, 1].iter().map(|&dilation| {
            let kernel = 9;
            Some(Block {
                channels: c,
                kernel,
                dilation,
                depth: take(kernel * c)?,
                mix: take(c * c)?,
                bias: take(c)?,
                past: vec![0.0; ((kernel - 1) * dilation + 1) * c],
                at: 0,
                middle: vec![0.0; c],
            })
        });
        let blocks = blocks.collect::<Option<Vec<_>>>()?;
        // It was also trained on a shorter name, which is not used.
        let (mut out, out_bias) = (take(2 * c)?, take(2)?);
        out.truncate(c);
        if all.next().is_some() {
            return None;
        }
        Some(Self {
            mel: Mel::new(),
            frames: vec![[0.0; BANDS]; 5],
            count: 0,
            first,
            first_bias,
            blocks,
            out,
            out_bias: out_bias[0],
            x: vec![0.0; c],
            recent: [-20.0; 3],
        })
    }

    /// Takes 10 ms of audio. Every other time it answers how sure it is, averaged over 60 ms.
    pub fn hear(&mut self, samples: &[f32; HOP]) -> Option<f32> {
        let mut frame = [0.0; BANDS];
        if !self.mel.hop(samples, &mut frame) {
            return None;
        }
        self.frames.rotate_left(1);
        self.frames[4] = frame;
        self.count += 1;
        if self.count.is_multiple_of(2) {
            return None;
        }
        for (i, x) in self.x.iter_mut().enumerate() {
            let w = &self.first[i * 5 * BANDS..][..5 * BANDS];
            let sum: f32 = self
                .frames
                .iter()
                .zip(w.as_chunks::<BANDS>().0)
                .map(|(f, w)| dot(f, w))
                .sum();
            *x = (sum + self.first_bias[i]).max(0.0);
        }
        self.blocks.iter_mut().for_each(|b| b.step(&mut self.x));
        self.recent.rotate_left(1);
        self.recent[2] = dot(&self.out, &self.x) + self.out_bias;
        Some(self.recent.iter().sum::<f32>() / 3.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Phonon's default voice: eleven seconds of prose, then "Hey Tippamitt, empty the trash."
    const CLIP: &[u8] = include_bytes!("../tests/data/hey-tippamitt.wav");
    /// What the net says about it in PyTorch, where it was trained.
    const EXPECTED: &str = include_str!("../tests/data/hey-tippamitt.txt");

    fn clip() -> Vec<f32> {
        let data = CLIP.windows(4).position(|w| w == b"data").unwrap() + 8;
        let (samples, _) = CLIP[data..].as_chunks::<2>();
        samples
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
            .collect()
    }

    fn hear(wake: &mut Wake, audio: &[f32]) -> Vec<f32> {
        let (hops, _) = audio.as_chunks::<HOP>();
        hops.iter().filter_map(|hop| wake.hear(hop)).collect()
    }

    #[test]
    fn it_says_the_same_as_where_it_was_trained() {
        let said = hear(&mut Wake::new().unwrap(), &clip());
        let expected: Vec<f32> = EXPECTED.lines().map(|l| l.parse().unwrap()).collect();
        assert!(said.len().abs_diff(expected.len()) <= 1);
        // The level begins differently there, and has settled after ten seconds.
        let settled = 500;
        for (i, (a, b)) in said.iter().zip(&expected).enumerate().skip(settled) {
            assert!((a - b).abs() < 0.001, "{i}: {a} and {b}");
        }
        assert!(said[..settled].iter().all(|s| *s < MIGHT), "prose");
        let hit = said.iter().position(|s| *s > MIGHT).unwrap();
        assert!((560..610).contains(&hit), "it was heard at {hit}");
    }

    #[test]
    fn silence_and_noise_are_not_the_name() {
        let mut wake = Wake::new().unwrap();
        // Five minutes of nothing, which is far longer than anything in it remembers, and then it still works.
        for _ in 0..30_000 {
            let said = wake.hear(&[0.0; HOP]);
            assert!(said.is_none_or(|s| s.is_finite() && s < MIGHT));
        }
        let mut seed = 7_u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let loud: Vec<f32> = (0..30 * crate::RATE).map(|_| noise()).collect();
        assert!(hear(&mut wake, &loud).iter().all(|s| *s < MIGHT));
        let hum: Vec<f32> = (0..60 * crate::RATE)
            .map(|i| (i as f32 * 0.07).sin() * 0.5)
            .collect();
        assert!(hear(&mut wake, &hum).iter().all(|s| *s < MIGHT));
        assert!(hear(&mut wake, &clip()).iter().any(|s| *s > MIGHT));
    }

    #[test]
    fn a_broken_file_is_refused() {
        assert!(Wake::load(&WEIGHTS[..WEIGHTS.len() - 4]).is_none());
        assert!(Wake::load(&[WEIGHTS, &[0; 4]].concat()).is_none());
        assert!(Wake::load(&[]).is_none());
        assert!(Wake::load(&f32::MAX.to_le_bytes()).is_none());
    }
}
