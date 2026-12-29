use contract::voice::VoiceFailure;

/// The text is shown to the person, so each message says what to do next where it can.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VoiceError {
    #[error("Microphone access has not been granted yet.")]
    MicrophoneUndecided,
    #[error(
        "Microphone access is off. Turn it on in System Settings, Privacy & Security, Microphone."
    )]
    MicrophoneDenied,
    #[error("No microphone was found.")]
    NoMicrophone,
    #[error("The microphone disconnected.")]
    DeviceLost,
    #[error("The microphone could not be opened: {0}")]
    OpenFailed(String),
    /// The system still holds our audio callback, so the microphone must be assumed open.
    #[error("The microphone could not be closed. Quit the app to be sure it is off.")]
    StillOpen,
    #[error("The audio format is not supported: {0}")]
    Format(String),
    #[error(
        "Speech recognition is not installed for {0}. Add the language under System Settings, Keyboard, Dictation."
    )]
    MissingLanguage(String),
    #[error("Speech recognition does not support {0} on this Mac.")]
    UnsupportedLanguage(String),
    #[error(
        "Speech recognition access is needed. Turn it on in System Settings, Privacy & Security, Speech Recognition."
    )]
    SpeechAccess,
    #[error("Speech recognition failed: {0}")]
    Recognition(String),
    #[error("Speech output failed: {0}")]
    Playback(String),
    #[error("The voice session has stopped.")]
    Stopped,
}

impl VoiceError {
    /// What the interface can offer to do about it.
    pub fn kind(&self) -> VoiceFailure {
        match self {
            Self::MicrophoneUndecided | Self::MicrophoneDenied => VoiceFailure::MicrophoneAccess,
            Self::SpeechAccess => VoiceFailure::SpeechAccess,
            Self::NoMicrophone
            | Self::DeviceLost
            | Self::OpenFailed(_)
            | Self::StillOpen
            | Self::Format(_) => VoiceFailure::Microphone,
            Self::MissingLanguage(_) | Self::UnsupportedLanguage(_) => VoiceFailure::Language,
            Self::Recognition(_) => VoiceFailure::Recognition,
            Self::Playback(_) | Self::Stopped => VoiceFailure::Internal,
        }
    }
}
