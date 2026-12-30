//! Recordings made by the `say` command, and noise to put under them. Nothing is played.

use std::process::Command;
use std::time::{Duration, Instant};
use voice::{AudioInput, InputFormat, Leave, RATE, VoiceError};

/// Silence before the first word and after the last one.
const LEAD: usize = RATE as usize * 6 / 10;
const TAIL: usize = RATE as usize * 28 / 10;

pub fn spoken(voice: &str, text: &str) -> Vec<f32> {
    let path = std::env::temp_dir().join(format!("voice-compare-{}.wav", std::process::id()));
    let mut say = Command::new("say");
    say.args(["-v", voice, "--file-format=WAVE"])
        .arg(format!("--data-format=LEI16@{RATE}"))
        .arg("-o")
        .args([path.as_os_str(), text.as_ref()]);
    let done = (0..5).any(|_| patiently(&mut say));
    assert!(done, "no voice called {voice}");
    let samples = read_wav(&path);
    let _ = std::fs::remove_file(&path);
    samples
}

/// Runs `command`, which now and then hangs for ever, and gives up on it after a while.
fn patiently(command: &mut Command) -> bool {
    let mut child = command.spawn().expect("the say command is missing");
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        if let Some(status) = child.try_wait().expect("the say command") {
            return status.success();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// 16-bit mono at 16 kHz.
pub fn read_wav(path: &std::path::Path) -> Vec<f32> {
    let bytes = std::fs::read(path).expect("the recording cannot be read");
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        let end = (at + 8 + size as usize).min(bytes.len());
        let body = &bytes[at + 8..end];
        match &bytes[at..at + 4] {
            b"fmt " => assert_eq!(
                (
                    body[2],
                    u32::from_le_bytes([body[4], body[5], body[6], body[7]]),
                    body[14]
                ),
                (1, RATE, 16),
                "{} must be 16-bit mono at 16 kHz",
                path.display()
            ),
            b"data" => {
                return body
                    .as_chunks()
                    .0
                    .iter()
                    .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
                    .collect();
            }
            _ => {}
        }
        at = end + size as usize % 2;
    }
    panic!("no audio in {}", path.display())
}

/// The counterpart of [`read_wav`].
pub fn write_wav(path: &std::path::Path, samples: &[f32]) {
    let size = 2 * samples.len() as u32;
    let mut bytes = Vec::with_capacity(44 + size as usize);
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    // Uncompressed, one channel.
    bytes.extend([1, 0, 1, 0]);
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((2 * RATE).to_le_bytes());
    bytes.extend([2, 0, 16, 0]);
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        bytes.extend(value.to_le_bytes());
    }
    std::fs::write(path, bytes).expect("the recording cannot be written");
}

/// A recording with silence around it.
#[derive(Clone)]
pub struct Clip {
    pub samples: Vec<f32>,
    /// Where the last word ends.
    pub speech_end: usize,
    /// Loudness of the speech itself.
    level: f32,
}

impl Clip {
    pub fn new(speech: &[f32]) -> Self {
        let loud = |s: &f32| s.abs() > 0.01;
        let first = speech.iter().position(loud).unwrap_or(0);
        let last = speech.iter().rposition(loud).map_or(0, |i| i + 1);
        let speech = &speech[first..last.max(first)];
        let voiced: Vec<f32> = speech.iter().copied().filter(loud).collect();
        let mut samples = vec![0.0; LEAD];
        samples.extend_from_slice(speech);
        samples.resize(samples.len() + TAIL, 0.0);
        Self {
            speech_end: LEAD + speech.len(),
            samples,
            level: loudness(&voiced),
        }
    }

    /// The same words with `noise` under them, `decibels` quieter than the speech.
    pub fn with(&self, noise: &[f32], decibels: f32) -> Self {
        let gain = self.level / loudness(noise) * 10f32.powf(-decibels / 20.0);
        let samples = self
            .samples
            .iter()
            .zip(noise.iter().cycle())
            .map(|(s, n)| s + n * gain)
            .collect();
        Self { samples, ..*self }
    }
}

fn loudness(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32)
        .sqrt()
        .max(1e-6)
}

/// Like a fan or a distant road: deep sounds are louder than high ones.
pub fn fan() -> Vec<f32> {
    let (mut seed, mut low) = (0x2545_F491_u32, [0.0_f32; 3]);
    (0..30 * RATE)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            low[0] = 0.997 * low[0] + 0.029 * white;
            low[1] = 0.963 * low[1] + 0.075 * white;
            low[2] = 0.570 * low[2] + 0.267 * white;
            low[0] + low[1] + low[2] + 0.18 * white
        })
        .collect()
}

/// Several people talking at once in the background.
pub fn crowd() -> Vec<f32> {
    let talk = "Well, I told him that the train was late again, and he said it is always like this in the winter, \
                so next time we should simply take the car, or stay another night and leave in the morning.";
    let mut mix = vec![0.0; 25 * RATE as usize];
    for (i, voice) in ["Fred", "Kathy", "Ralph", "Junior", "Daniel", "Karen"]
        .iter()
        .enumerate()
    {
        let speech = spoken(voice, talk);
        let gain = 0.1 / loudness(&speech);
        for (at, sample) in mix.iter_mut().enumerate() {
            *sample += gain * speech[(at + i * 23_000) % speech.len()];
        }
    }
    mix
}

/// Delivers a clip at the speed of a real microphone, and then room noise for as long as asked.
pub struct Tape {
    pub samples: Vec<f32>,
    pub started: Option<std::time::Instant>,
    pub sent: usize,
}

impl AudioInput for Tape {
    fn open(&mut self, _: Leave) -> Result<InputFormat, VoiceError> {
        (self.started, self.sent) = (Some(std::time::Instant::now()), 0);
        Ok(InputFormat {
            rate: RATE,
            channels: 1,
        })
    }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<(), VoiceError> {
        let elapsed = self.started.map_or(Duration::ZERO, |at| at.elapsed());
        let due = (elapsed.as_secs_f64() * f64::from(RATE)) as usize;
        out.extend((self.sent..due).map(|i| self.samples[i % self.samples.len()]));
        self.sent = due;
        Ok(())
    }
    fn moved(&mut self) -> bool {
        false
    }
    fn close(&mut self) -> Result<(), VoiceError> {
        self.started = None;
        Ok(())
    }
    fn is_open(&self) -> bool {
        self.started.is_some()
    }
}
