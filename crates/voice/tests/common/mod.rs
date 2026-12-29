//! What several tests need. Nothing here plays a sound or opens the microphone.
#![allow(dead_code)] // No test uses all of it.

use std::process::Command;
use std::time::{Duration, Instant};
use voice::RATE;

/// Speaks `text` into a file and returns its samples.
pub fn spoken(text: &str, name: &str, rate: u32) -> Vec<f32> {
    let path = std::env::temp_dir().join(format!("voice-test-{}-{name}.wav", std::process::id()));
    let mut say = Command::new("say");
    say.args(["-v", "Samantha", "--file-format=WAVE", "-o"])
        .args([
            path.as_os_str(),
            format!("--data-format=LEI16@{rate}").as_ref(),
            text.as_ref(),
        ]);
    assert!((0..4).any(|_| patiently(&mut say)), "the say command fails");
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let data = bytes
        .windows(4)
        .position(|w| w == b"data")
        .expect("no audio in the file")
        + 8;
    bytes[data..]
        .as_chunks()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
        .collect()
}

/// Now and then the command hangs for ever, so it gets a while and another chance.
fn patiently(command: &mut Command) -> bool {
    let mut child = command.spawn().unwrap();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        if let Some(status) = child.try_wait().unwrap() {
            return status.success();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Steady noise, the same every time.
pub fn noise(level: f32, seconds: f32) -> Vec<f32> {
    let mut seed = 7_u32;
    (0..(seconds * RATE as f32) as usize)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            level * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0)
        })
        .collect()
}

/// The downloaded models, from `VOICE_MODELS` or the folder used for measurements. `None` where
/// they are missing, since a test must not download them.
#[cfg(feature = "parakeet")]
pub fn models() -> Option<voice::SpeechModels> {
    let root = std::env::var_os("VOICE_MODELS").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.bench/models"),
        Into::into,
    );
    let models = voice::SpeechModels::at(|file| root.join(file.repo).join(file.path));
    let there = models.recognizer.is_file() && models.activity.is_file() && models.turn.is_file();
    if !there {
        eprintln!("skipped: no speech models in {}", root.display());
    }
    there.then_some(models)
}
