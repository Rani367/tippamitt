//! Remembers a load that took the whole app down.
//!
//! The library ends the process when something is badly wrong with a file or the graphics driver. An
//! app that loads its models at every launch could then never start again. So a note lies beside the
//! file while it is being loaded, and a note that is still there tells of a crash.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Quitting in the middle of a load leaves a note too, so one alone proves nothing.
const CRASHES: u32 = 2;
/// By then an update may have solved it.
const FORGOTTEN: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Dropping it, after a success or an orderly failure, removes the note.
pub(super) struct Trial {
    note: PathBuf,
}

impl Trial {
    /// `None` if loading this very file ended the app before.
    pub fn begin(file: &Path) -> io::Result<Option<Self>> {
        let mut name = file.as_os_str().to_owned();
        name.push(".loading");
        let note = PathBuf::from(name);
        let crashes = if is_current(&note, file)? {
            fs::read_to_string(&note)?.trim().parse().unwrap_or(0)
        } else {
            0
        };
        if crashes >= CRASHES {
            return Ok(None);
        }
        fs::write(&note, (crashes + 1).to_string())?;
        Ok(Some(Self { note }))
    }
}

/// A note counts for a while, and only for the file it was written for.
fn is_current(note: &Path, file: &Path) -> io::Result<bool> {
    let written = match fs::metadata(note) {
        Ok(note) => note.modified()?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let recent = written.elapsed().is_ok_and(|age| age < FORGOTTEN);
    Ok(recent && fs::metadata(file)?.modified()? <= written)
}

impl Drop for Trial {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.note) {
            tracing::warn!(error = %e, "the note about loading a speech model stays behind");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn a_file_that_crashed_the_app_twice_is_left_alone_until_it_changes() {
        let dir = std::env::temp_dir().join(format!("voice-trial-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("model.gguf");
        fs::write(&file, "x").unwrap();
        let begin = || Trial::begin(&file).unwrap();

        // Loads that end in order leave nothing behind, however many there are.
        for _ in 0..5 {
            drop(begin().unwrap());
        }
        // A crash runs no destructors.
        std::mem::forget(begin().unwrap());
        std::mem::forget(begin().expect("once can be bad luck"));
        assert!(begin().is_none());

        let set = |path: &Path, time: SystemTime| {
            let file = fs::File::options().write(true).open(path).unwrap();
            file.set_modified(time).unwrap();
        };
        // Downloaded again.
        set(&file, SystemTime::now() + Duration::from_secs(1));
        drop(begin().expect("a new file deserves a new chance"));

        set(&file, SystemTime::now() - 3 * FORGOTTEN);
        std::mem::forget(begin().unwrap());
        std::mem::forget(begin().unwrap());
        assert!(begin().is_none());
        set(
            &dir.join("model.gguf.loading"),
            SystemTime::now() - FORGOTTEN,
        );
        drop(begin().expect("not for ever"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
