//! Microphone, voice activity, speech recognition, end of turn and speech output.
//!
//! [`VoiceSession`] is the front door. Audio stays in memory inside this crate: nothing is written
//! to disk, and only text leaves, as [`contract::voice::VoiceEvent`].
//!
//! Every stage sits behind a trait ([`AudioInput`], [`VoiceActivity`], [`TurnModel`],
//! [`Recognizer`], [`Synthesizer`], [`AudioOutput`]), so a stage can be replaced on its own.

mod capture;
mod devices;
mod echo;
mod endpoint;
mod error;
mod hearing;
mod levels;
#[cfg(feature = "parakeet")]
mod models;
mod name;
mod permission;
mod recognizer;
mod resample;
mod session;
mod speaker;
#[cfg(feature = "recording")]
mod take;
mod vad;
mod wake;

pub use capture::{AudioInput, InputFormat, Microphone};
pub use devices::{
    has_quiet_microphone, is_locked, microphone_users, others_play_aloud, saves_power,
};
pub use endpoint::{Decision, EndReason, Endpoint, EndpointConfig, TextTurn, TurnModel};
pub use error::VoiceError;
pub use hearing::{Hearing, Leave};
pub use levels::LevelMeter;
#[cfg(feature = "parakeet")]
pub use models::{ParakeetRecognizer, SileroVad, SmartTurn, SpeechModels};
pub use name::{AppleNameCheck, NameCheck, NameTrial, Verdict};
pub use permission::{
    Access, microphone_access, request_microphone, request_speech, speech_access,
};
pub use recognizer::{
    AppleRecognizer, Heard, Pair, Recognizer, Transcript, Update, Utterance, fetch_language,
    find_languages, language_of,
};
pub use session::{
    EventSink, FINAL_LIMIT, Languages, Mode, OwnSounds, Parts, SessionConfig, VoiceSession,
};
#[cfg(feature = "phonon")]
pub use speaker::PHONON;
pub use speaker::{
    AppleSynthesizer, AudioOutput, Mixer, Pcm, PlayerSpeaker, Speaker, Speakers, Synthesizer,
};
#[cfg(feature = "recording")]
pub use take::Take;
pub use vad::{EnergyVad, Hysteresis, VoiceActivity};

/// A file to download, pinned to one version of its source.
#[cfg(any(feature = "parakeet", feature = "phonon"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechFile {
    /// Name of the Hugging Face repository.
    pub repo: &'static str,
    pub revision: &'static str,
    pub path: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub licence: &'static str,
}

/// A stage that a downloaded model can take over.
#[cfg(feature = "parakeet")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Recognizer,
    Activity,
    Turn,
}

#[cfg(feature = "parakeet")]
impl Stage {
    pub const ALL: [Self; 3] = [Self::Recognizer, Self::Activity, Self::Turn];
}

/// Everything after capture runs on 16 kHz mono samples in -1..=1.
pub const RATE: u32 = 16_000;
/// Samples per voice-activity decision: 32 ms, the size Silero expects.
pub const FRAME: usize = 512;
/// Samples per echo-cancellation and level step: 10 ms.
pub(crate) const BLOCK: usize = 160;

/// Length of `samples` at [`RATE`].
pub(crate) fn duration(samples: usize) -> std::time::Duration {
    std::time::Duration::from_micros(samples as u64 * 1_000_000 / u64::from(RATE))
}

/// Number of samples in `time` at [`RATE`].
pub(crate) fn samples(time: std::time::Duration) -> usize {
    (time.as_micros() as u64 * u64::from(RATE) / 1_000_000) as usize
}
