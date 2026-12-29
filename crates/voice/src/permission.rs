//! macOS privacy status for the microphone and speech recognition.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// The person has not been asked yet.
    Undecided,
    Granted,
    Denied,
}

impl Access {
    /// Values come from swift/Permissions.swift.
    fn from_code(code: i32) -> Self {
        match code {
            0 => Self::Undecided,
            1 => Self::Granted,
            _ => Self::Denied,
        }
    }
}

unsafe extern "C" {
    safe fn sky_microphone_access() -> i32;
    safe fn sky_speech_access() -> i32;
    safe fn sky_request_microphone() -> i32;
    safe fn sky_request_speech() -> i32;
}

/// Reads the status. Never shows a prompt.
pub fn microphone_access() -> Access {
    Access::from_code(sky_microphone_access())
}

/// Reads the status. Never shows a prompt. Only the recogniser used before macOS 26 needs it.
pub fn speech_access() -> Access {
    Access::from_code(sky_speech_access())
}

/// Shows the system prompt if the person is undecided, and blocks until they answer.
/// The app needs `NSMicrophoneUsageDescription`, or macOS ends the process.
pub fn request_microphone() -> Access {
    Access::from_code(sky_request_microphone())
}

/// Shows the system prompt if the person is undecided, and blocks until they answer.
/// The app needs `NSSpeechRecognitionUsageDescription`, or macOS ends the process.
pub fn request_speech() -> Access {
    Access::from_code(sky_request_speech())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_codes_count_as_denied() {
        let codes = [0, 1, 2, -1].map(Access::from_code);
        assert_eq!(
            codes,
            [
                Access::Undecided,
                Access::Granted,
                Access::Denied,
                Access::Denied
            ]
        );
        // Only reads the status. The answer depends on the Mac.
        eprintln!(
            "microphone {:?}, speech {:?}",
            microphone_access(),
            speech_access()
        );
    }
}
