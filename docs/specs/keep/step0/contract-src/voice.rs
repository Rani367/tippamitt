//! Speech events. Audio itself never leaves the voice crate.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VoiceEvent {
    /// The microphone is really open or really closed.
    Mic {
        open: bool,
    },
    Partial {
        committed: String,
        tentative: String,
    },
    /// The person paused and may go on. A chance to start thinking early, but never to act. Sent again if the
    /// recogniser corrects the text during the pause.
    Paused {
        text: String,
    },
    /// Speech came back after `Paused`.
    Resumed,
    /// The person finished a turn. The only event that allows an action.
    Final {
        text: String,
    },
    /// Speech was detected while the app was talking.
    BargeIn,
    Failed {
        kind: VoiceFailure,
        message: String,
    },
    /// The microphone is open only to hear Tip's name, or no longer. Sent before `Mic`.
    NameWatch {
        on: bool,
    },
    /// The name was heard, and the person goes on speaking.
    Called,
    /// The language of the words that follow, such as `he-IL`. Before the first `Partial` in it, and before typed words.
    Language {
        code: String,
    },
    /// Speech output started or ended.
    Talking {
        on: bool,
    },
    /// The last event of listening: the microphone is closed and no text is owed any more.
    Ended {
        reason: EndedReason,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceFailure {
    /// macOS has not allowed the microphone.
    MicrophoneAccess,
    /// macOS has not allowed speech recognition.
    SpeechAccess,
    /// There is no usable microphone, or it could not be opened or closed.
    Microphone,
    /// The language is not installed or not supported.
    Language,
    /// The person said nothing that could be recognised.
    NothingHeard,
    /// They were still speaking at the time limit.
    TooLong,
    /// They were speaking when the microphone or the recogniser failed.
    WordsLost,
    /// The recogniser does not work.
    Recognition,
    /// A bug on our side.
    Internal,
}

impl VoiceFailure {
    /// Something was said and never understood, so whatever was asked before may no longer be wanted.
    pub fn loses_words(self) -> bool {
        matches!(
            self,
            Self::TooLong | Self::WordsLost | Self::Recognition | Self::Internal
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndedReason {
    /// The person let go of the key.
    Finished,
    /// Whoever runs the session closed it.
    Stopped,
    /// Nobody spoke for a while.
    Idle,
    Failed,
}

/// Written by the voice worker every 10 ms, sampled by the UI ticker. All values are 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Levels {
    pub level: f32,
    pub speaking: bool,
    pub bands: [f32; 16],
}
