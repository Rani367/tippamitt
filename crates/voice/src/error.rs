use contract::{say, voice::VoiceFailure};

/// The text is for the log. [`VoiceError::in_plain_words`] is for the person.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VoiceError {
    #[error("Microphone access has not been granted yet.")]
    MicrophoneUndecided,
    #[error(
        "Microphone access is off. Turn it on in System Settings, Privacy & Security, Microphone."
    )]
    MicrophoneDenied,
    /// Nobody may open a microphone, because the person has chosen to type only.
    #[error("The person only types, so no microphone is opened.")]
    TypingOnly,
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
    /// What happened and what helps, without a word about how it works inside.
    pub fn in_plain_words(&self) -> String {
        match self {
            Self::MicrophoneUndecided | Self::MicrophoneDenied => say!(
                "I may not use the microphone yet. In System Settings, under Privacy & Security and Microphone, turn on Tippamitt."
            ),
            Self::SpeechAccess => say!(
                "I may not turn speech into words yet. In System Settings, under Privacy & Security and Speech Recognition, turn on Tippamitt."
            ),
            Self::TypingOnly => {
                say!("You chose to type only, so my microphone stays off. Type to me.")
            }
            Self::NoMicrophone => {
                say!("I can’t find a microphone. Plug one in, or type to me.")
            }
            Self::DeviceLost => say!("The microphone is gone. Say that again, or type to me."),
            Self::OpenFailed(_) | Self::Format(_) => say!(
                "I can’t get a sound from this microphone. Choose another one in System Settings, under Sound, or type to me."
            ),
            Self::StillOpen => {
                say!("I could not switch the microphone off. Quit me to be sure that it is off.")
            }
            Self::MissingLanguage(_) => say!(
                "I’m still learning to understand your language. Try again in a few minutes, or type to me."
            ),
            Self::UnsupportedLanguage(_) => {
                say!("I don’t understand this language when it is spoken. Type to me instead.")
            }
            Self::Recognition(_) | Self::Playback(_) | Self::Stopped => say!(
                "Listening does not work at the moment. Type to me, or quit me and open me again."
            ),
        }
    }

    /// What the interface can offer to do about it.
    pub fn kind(&self) -> VoiceFailure {
        match self {
            Self::MicrophoneUndecided | Self::MicrophoneDenied => VoiceFailure::MicrophoneAccess,
            Self::SpeechAccess => VoiceFailure::SpeechAccess,
            Self::TypingOnly
            | Self::NoMicrophone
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
