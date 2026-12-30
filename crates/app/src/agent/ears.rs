//! Where the voice files are: two come with the app, and the others can be downloaded.

use super::{Core, library::Library, lock, mac, notes::Places, shipped_voice};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};
use voice::{SpeechFile, SpeechModels};

/// What reads speech together with macOS, in the engine's catalogue. It knows only English.
pub const BETTER_EARS: &str = "parakeet-unified-en-0.6b";
/// The better voice for English, in the engine's catalogue.
const BETTER_VOICE: &str = "phonon-31m-en";

/// The names of [`SpeechModels::FILES`] in the engine's catalogue.
fn id_of(file: &SpeechFile) -> &'static str {
    let [recognizer, activity, _] = SpeechModels::FILES;
    if file.path == recognizer.path {
        BETTER_EARS
    } else if file.path == activity.path {
        "silero-vad-v6.2"
    } else {
        "smart-turn-v3.2"
    }
}

pub fn files(library: &Library, places: &Places) -> SpeechModels {
    SpeechModels::at(|file| {
        let home = places.voice.join(file.path);
        if let Some(downloaded) = library.voice_file(id_of(file)) {
            return downloaded;
        }
        // Loading leaves a note beside the file, and inside the app that would break its signature.
        if let Some(shipped) = shipped_voice().map(|dir| dir.join(file.path))
            && let Err(e) = bring(&shipped, &home, file.bytes)
        {
            tracing::warn!("{} is not used: {e}", file.path);
        }
        home
    })
}

/// The folder of the better voice, once all of it is there.
pub fn better_voice(library: &Library) -> Option<PathBuf> {
    let file = library.voice_file(BETTER_VOICE)?;
    file.parent().map(Path::to_path_buf)
}

impl Core {
    /// Whoever wants to hear answers in English gets the better voice, without being asked about it. Until it is there the
    /// Mac speaks. A download that was cut off goes on.
    pub(super) fn fetch_better_voice(self: &Arc<Self>) {
        let speaks_english = mac::locale().to_lowercase().starts_with("en");
        if !lock(&self.settings).spoken_replies || !speaks_english {
            return;
        }
        let library = self.library.clone();
        self.runtime.spawn_blocking(move || {
            if better_voice(&library).is_none()
                && let Err(fault) = library.download(BETTER_VOICE, false)
            {
                tracing::info!("the better voice stays away: {fault}");
            }
        });
    }
}

/// Copies the file unless it is there already. On the same disk that takes no space.
fn bring(from: &Path, to: &PathBuf, bytes: u64) -> io::Result<()> {
    if fs::metadata(to).is_ok_and(|m| m.len() == bytes) || !from.is_file() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from, to).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_and_the_voice_crate_mean_the_same_files() {
        let catalogue = engine::Catalogue::built_in().unwrap();
        let better = catalogue.voice(BETTER_VOICE).unwrap();
        assert_eq!(catalogue.voice.len(), SpeechModels::FILES.len() + 1);
        assert_eq!(better.files().len(), voice::PHONON.len());
        let pairs = better.files().into_iter().zip(&voice::PHONON);
        for (entry, file) in pairs {
            assert_eq!(
                (
                    entry.repo.as_str(),
                    entry.revision.as_str(),
                    entry.path.as_str()
                ),
                (file.repo, file.revision, file.path)
            );
            assert_eq!(
                (entry.bytes, entry.sha256.as_str()),
                (file.bytes, file.sha256)
            );
            assert_eq!(better.licence, file.licence);
        }
        for file in SpeechModels::FILES {
            let entry = catalogue.voice(id_of(&file)).unwrap();
            assert_eq!(
                (
                    entry.file.repo.as_str(),
                    entry.file.revision.as_str(),
                    entry.file.path.as_str(),
                    entry.file.bytes,
                    entry.file.sha256.as_str(),
                    entry.licence.as_str()
                ),
                (
                    file.repo,
                    file.revision,
                    file.path,
                    file.bytes,
                    file.sha256,
                    file.licence
                )
            );
        }
    }

    #[test]
    fn a_shipped_file_is_copied_once_and_replaced_when_it_is_not_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a"), dir.path().join("deep/b"));
        bring(&from, &to, 3).unwrap();
        assert!(!to.exists(), "nothing to copy is no error");
        fs::write(&from, "new").unwrap();
        bring(&from, &to, 3).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        fs::write(&to, "x").unwrap();
        bring(&from, &to, 3).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
    }
}
