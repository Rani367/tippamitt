//! What this side remembers between launches, in two small private files.

use super::lock;
use crate::{
    store::{self, Loaded},
    types::{AppRule, Fault},
};
use contract::say;
use engine::ModelPaths;
use objc2_foundation::{NSNumber, NSString, NSURL, NSURLIsExcludedFromBackupKey};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// A model file of the person's own. Only the path is ours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModel {
    pub name: String,
    pub bytes: u64,
    pub paths: ModelPaths,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// The id of the model in use.
    pub active: Option<String>,
    pub local: Vec<LocalModel>,
    /// macOS shows its question about the screen only once, and does not say whether it did.
    pub asked_for_screen: bool,
    pub asked_for_control: bool,
}

/// A value that is on disk before anyone can see it in memory.
pub struct Kept<T> {
    path: PathBuf,
    value: Mutex<Value<T>>,
}

struct Value<T> {
    now: Arc<T>,
    /// Tippamitt is being removed, so nothing may come back.
    closed: bool,
}

impl<T: Clone + Default + PartialEq + Serialize + DeserializeOwned> Kept<T> {
    pub fn open(path: PathBuf) -> Self {
        let value = match store::read(&path) {
            Ok(Loaded::Read(value)) => value,
            Ok(Loaded::Missing) => T::default(),
            Ok(Loaded::Damaged(aside)) => {
                tracing::warn!("a damaged file was set aside as {}", aside.display());
                T::default()
            }
            Err(e) => {
                tracing::warn!("cannot read {}: {e}", path.display());
                T::default()
            }
        };
        Self {
            path,
            value: Mutex::new(Value {
                now: Arc::new(value),
                closed: false,
            }),
        }
    }

    pub fn get(&self) -> T {
        (*self.share()).clone()
    }

    /// For reading often.
    pub fn share(&self) -> Arc<T> {
        lock(&self.value).now.clone()
    }

    pub fn change(&self, change: impl FnOnce(&mut T)) -> Result<(), Fault> {
        self.try_change(|value| {
            change(value);
            Ok(())
        })
    }

    /// Like [`Self::change`], and `change` can refuse. Then nothing has changed.
    pub fn try_change<R>(
        &self,
        change: impl FnOnce(&mut T) -> Result<R, Fault>,
    ) -> Result<R, Fault> {
        let mut value = lock(&self.value);
        let mut next = (*value.now).clone();
        let result = change(&mut next)?;
        if next == *value.now {
            return Ok(result);
        }
        if value.closed {
            return Err(Fault::new(say!("Tippamitt is being removed.")));
        }
        store::write(&self.path, &next).map_err(|e| {
            tracing::warn!("cannot write {}: {e}", self.path.display());
            Fault::new(say!(
                "That could not be saved. Check that the disk is not full."
            ))
        })?;
        value.now = Arc::new(next);
        Ok(result)
    }

    /// From here on nothing is written, or it is again if Tippamitt stays after all.
    pub fn close(&self, closed: bool) {
        lock(&self.value).closed = closed;
    }
}

/// Exceptions by bundle id. Every other app may be used.
pub type Rules = BTreeMap<String, AppRule>;

/// Where everything of this side is, inside the app's own folder.
#[derive(Clone, Debug)]
pub struct Places {
    pub models: PathBuf,
    pub voice: PathBuf,
    /// Holds the engine's socket. Its path has to stay short.
    pub run: PathBuf,
    pub engine_data: PathBuf,
    pub log: PathBuf,
    pub notes: PathBuf,
    pub rules: PathBuf,
    /// What the person told Tip about themselves, and what he can do again.
    pub memory: PathBuf,
    pub routines: PathBuf,
}

impl Places {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            models: data_dir.join("models"),
            voice: data_dir.join("voice"),
            run: data_dir.join("run"),
            engine_data: data_dir.join("engine"),
            log: data_dir.join("logs/engine.log"),
            notes: data_dir.join("agent.json"),
            rules: data_dir.join("apps.json"),
            memory: data_dir.join("memory.json"),
            routines: data_dir.join("routines.json"),
        }
    }

    /// Whatever can be fetched or made again stays out of Time Machine, which would copy up to 60 GB of it, and keep what
    /// was deleted on this disk for a while.
    pub fn keep_out_of_backups(&self) {
        for folder in [&self.models, &self.engine_data] {
            if let Err(e) = keep_out_of_backups(folder) {
                tracing::warn!("{} goes into backups: {e}", folder.display());
            }
        }
    }

    /// Everything, for good.
    pub fn erase(&self) -> std::io::Result<()> {
        let logs = self.log.parent().unwrap_or(&self.log);
        for folder in [
            &self.models,
            &self.voice,
            &self.run,
            &self.engine_data,
            logs,
        ] {
            gone(fs::remove_dir_all(folder))?;
        }
        for file in [&self.notes, &self.rules, &self.memory, &self.routines] {
            gone(fs::remove_file(file))?;
            // Set aside once because it could not be read, and just as private.
            gone(fs::remove_file(store::aside(file)))?;
        }
        Ok(())
    }
}

fn keep_out_of_backups(folder: &Path) -> std::io::Result<()> {
    fs::create_dir_all(folder)?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    // SAFETY: the key is a constant of macOS that takes a truth value.
    unsafe {
        url.setResourceValue_forKey_error(
            Some(&NSNumber::new_bool(true)),
            NSURLIsExcludedFromBackupKey,
        )
    }
    .map_err(|e| std::io::Error::other(e.localizedDescription().to_string()))
}

fn gone(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_and_notes_survive_a_restart_and_are_erased_for_good() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(dir.path());
        let rules = Kept::<Rules>::open(places.rules.clone());
        rules
            .change(|r| r.extend([("com.apple.mail".into(), AppRule::Never)]))
            .unwrap();
        let notes = Kept::<Notes>::open(places.notes.clone());
        notes.change(|n| n.active = Some("x".into())).unwrap();
        fs::create_dir_all(places.models.join("a__b")).unwrap();

        assert_eq!(
            Kept::<Rules>::open(places.rules.clone()).get()["com.apple.mail"],
            AppRule::Never
        );
        assert_eq!(
            Kept::<Notes>::open(places.notes.clone())
                .get()
                .active
                .as_deref(),
            Some("x")
        );
        places.erase().unwrap();
        places.erase().unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn only_what_can_be_fetched_again_stays_out_of_backups() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(dir.path());
        fs::create_dir_all(&places.voice).unwrap();
        // Also at every later start.
        places.keep_out_of_backups();
        places.keep_out_of_backups();
        let is_marked = |path: &Path| {
            let marks = std::process::Command::new("/usr/bin/xattr")
                .arg(path)
                .output()
                .unwrap();
            String::from_utf8_lossy(&marks.stdout).contains("com_apple_backup_excludeItem")
        };
        assert!(is_marked(&places.models) && is_marked(&places.engine_data));
        assert!(!is_marked(dir.path()) && !is_marked(&places.voice));
    }

    #[test]
    fn a_refused_change_and_one_after_the_end_leave_no_trace() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(dir.path());
        let rules = Kept::<Rules>::open(places.rules.clone());
        let no = rules.try_change(|r| {
            r.insert("a".into(), AppRule::Never);
            Err::<(), _>(Fault::new("no"))
        });
        assert_eq!(no, Err(Fault::new("no")));
        assert!(rules.get().is_empty());
        let add = |r: &mut Rules| r.extend([("a".into(), AppRule::Never)]);
        rules.close(true);
        assert!(rules.change(add).is_err());
        assert!(!places.rules.exists());
        rules.close(false);
        rules.change(add).unwrap();
        assert!(places.rules.exists());
    }

    #[test]
    fn a_damaged_file_that_was_set_aside_is_erased_as_well() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::new(dir.path());
        fs::write(&places.memory, "{ my secrets").unwrap();
        let _ = Kept::<Notes>::open(places.memory.clone());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        places.erase().unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_save_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("file"), "").unwrap();
        let rules = Kept::<Rules>::open(dir.path().join("file/apps.json"));
        assert!(
            rules
                .change(|r| r.extend([("a".into(), AppRule::Allow)]))
                .is_err()
        );
        assert!(rules.get().is_empty());
    }
}
