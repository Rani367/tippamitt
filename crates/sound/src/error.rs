use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum SoundError {
    #[error("{0} cannot be read as sound (macOS says {1})")]
    Unreadable(PathBuf, i32),
    #[error("{file} holds {found} samples and not {wanted}")]
    Length {
        file: PathBuf,
        wanted: usize,
        found: usize,
    },
    #[error("there is no sound called {0}")]
    Missing(String),
    #[error("the list of sounds cannot be read: {0}")]
    List(#[from] serde_json::Error),
    #[error("{0}: {1}")]
    File(PathBuf, std::io::Error),
    #[error("the loudspeaker does not start: {0}")]
    Loudspeaker(#[from] coreaudio::Error),
}
