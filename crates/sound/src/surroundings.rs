//! What goes on around Tip, and asks for silence.

/// What the Mac says at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Another app uses a microphone.
    pub in_call: bool,
    /// The person has turned on a Focus.
    pub in_focus: bool,
    /// Somebody else sees the screen, or it is being recorded.
    pub is_shared: bool,
    /// VoiceOver reads everything out that a sound could say.
    pub voice_over: bool,
}

impl Facts {
    pub(crate) fn is_quiet(&self) -> bool {
        self.in_call || self.in_focus || self.is_shared || self.voice_over
    }
}

/// Looks around. Is asked only while something may be heard, and may take some milliseconds.
pub trait Surroundings: Send + Sync {
    fn look(&self) -> Facts;
}
