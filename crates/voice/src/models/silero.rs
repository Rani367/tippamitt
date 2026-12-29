//! Silero voice activity detection, which tells speech from other sounds.

use super::runtime::{failed, load};
use crate::{EnergyVad, FRAME, VoiceActivity, VoiceError};
use std::path::Path;
use transcribe_cpp::{VadSession, VadSessionOptions};

/// Counts a frame as speech if it sounds like speech and also stands out from the room.
///
/// The model alone hears people in the background too, so a turn did not end in 36 of 52 recordings
/// with voices 10 dB below the speaker. Loudness alone failed in 43 of 52 with a fan 3 dB below.
/// Together they failed in 13 and in none.
///
/// Runs on the processor, in well under a tenth of a millisecond per frame.
pub struct SileroVad {
    session: VadSession,
    loudness: EnergyVad,
    failed: bool,
    /// Frames in a row that may be speech, however quiet.
    run: u32,
    heard_somebody: bool,
}

/// Two frames above this are enough to believe the recogniser. It is meant to be easy to reach.
const MAYBE: f32 = 0.35;

impl SileroVad {
    pub fn load(file: &Path) -> Result<Self, VoiceError> {
        let model = load(file)?;
        let mut session = model
            .vad_session_with(&VadSessionOptions { n_threads: 1 })
            .map_err(failed)?;
        // One score per frame is what the session counts on.
        let scores = session.stream_feed(&[0.0; FRAME]).map_err(failed)?.probs;
        session.stream_reset();
        if scores.len() != 1 {
            return Err(VoiceError::Recognition(
                "the voice activity model does not fit".into(),
            ));
        }
        Ok(Self {
            session,
            loudness: EnergyVad::new(),
            failed: false,
            run: 0,
            heard_somebody: false,
        })
    }
}

impl VoiceActivity for SileroVad {
    fn probability(&mut self, frame: &[f32]) -> f32 {
        let loud = self.loudness.probability(frame);
        match self.session.stream_feed(frame) {
            Ok(scores) => {
                let speech = scores.probs.last().copied().unwrap_or(1.0);
                self.run = if speech >= MAYBE { self.run + 1 } else { 0 };
                self.heard_somebody |= self.run >= 2;
                speech.min(loud)
            }
            Err(e) => {
                self.heard_somebody = true;
                if !std::mem::replace(&mut self.failed, true) {
                    tracing::warn!(error = %e, "voice activity goes by loudness for now");
                }
                loud
            }
        }
    }

    fn reset(&mut self) {
        self.session.stream_reset();
        self.loudness.reset();
        (self.failed, self.run, self.heard_somebody) = (false, 0, false);
    }

    fn heard_nobody(&self) -> bool {
        !self.heard_somebody
    }
}
