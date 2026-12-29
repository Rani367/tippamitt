//! What this side remembers between launches, in two small private files.

use super::lock;
use crate::{
    store::{self, Loaded},
    types::{AppRule, Fault},
};
use engine::ModelPaths;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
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
    value: Mutex<T>,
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
            value: Mutex::new(value),
        }
    }

    pub fn get(&self) -> T {
        lock(&self.value).clone()
    }

    pub fn change(&self, change: impl FnOnce(&mut T)) -> Result<(), Fault> {
        let mut value = lock(&self.value);
        let mut next = value.clone();
        change(&mut next);
        if next == *value {
            return Ok(());
        }
        store::write(&self.path, &next).map_err(|e| {
            Fault::new(format!(
                "That could not be saved: {e}. Check that the disk is not full."
            ))
        })?;
        *value = next;
        Ok(())
    }
}

/// Rules by bundle id. Apps without one are asked about.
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
        for file in [&self.notes, &self.rules] {
            gone(fs::remove_file(file))?;
        }
        Ok(())
    }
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
