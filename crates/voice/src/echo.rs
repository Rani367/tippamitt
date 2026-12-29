//! Removes our own voice from the microphone, so that only the person can interrupt.

use crate::{BLOCK, RATE};
use sonora::{AudioProcessing, Config, StreamConfig, config};

/// If less than this share of the power is left, the block held little but echo.
const ECHO_ONLY: f32 = 0.1;

/// WebRTC echo cancellation. It learns the path from speaker to microphone while running.
/// Music or video from other apps is not removed.
pub(crate) struct EchoCanceller {
    processor: AudioProcessing,
    clean: [f32; BLOCK],
}

impl EchoCanceller {
    pub fn new() -> Self {
        let config = Config {
            echo_canceller: Some(config::EchoCanceller::default()),
            ..Config::default()
        };
        let format = StreamConfig::new(RATE, 1);
        let processor = AudioProcessing::builder()
            .config(config)
            .capture_config(format)
            .render_config(format)
            .build();
        Self {
            processor,
            clean: [0.0; BLOCK],
        }
    }

    /// 10 ms that the speakers played.
    pub fn played(&mut self, block: &[f32]) {
        if let Err(e) = self
            .processor
            .process_render_f32(&[block], &mut [&mut self.clean])
        {
            tracing::debug!(error = ?e, "echo reference was skipped");
        }
    }

    /// 10 ms from the microphone, cleaned in place. Left as it is if cancellation fails.
    pub fn clean(&mut self, block: &mut [f32]) {
        match self
            .processor
            .process_capture_f32(&[block], &mut [&mut self.clean])
        {
            Ok(()) => {
                let (before, after) = (power(block), power(&self.clean));
                // What the canceller leaves while it is still learning can pass for quiet speech, and
                // its comfort noise can be louder than the room. The person interrupting is neither.
                let gain = if after < ECHO_ONLY * before {
                    0.0
                } else {
                    (before / after.max(f32::MIN_POSITIVE)).sqrt().min(1.0)
                };
                for (sample, clean) in block.iter_mut().zip(&self.clean) {
                    *sample = clean * gain;
                }
            }
            Err(e) => tracing::debug!(error = ?e, "echo cancellation was skipped"),
        }
    }
}

fn power(block: &[f32]) -> f32 {
    block.iter().map(|s| s * s).sum()
}
