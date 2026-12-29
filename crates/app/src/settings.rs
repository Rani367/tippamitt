//! The person's choices, kept in `settings.json`.

use crate::{
    store::{self, Loaded},
    types::Fault,
};
pub use contract::ui::AskMe;
pub use engine::Mode as EngineMode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    Deliberate,
    #[default]
    Balanced,
    Fast,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSize {
    #[default]
    Normal,
    Large,
    Larger,
}

/// Missing fields take their default, so an older file keeps working after an update.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shortcut: String,
    pub hands_free: bool,
    pub spoken_replies: bool,
    pub sounds: bool,
    /// When Tip asks before it acts.
    pub ask_me: AskMe,
    pub pace: Pace,
    /// Only for the Macs that `Hardware::engine_modes` is about.
    pub engine_mode: EngineMode,
    pub text_size: TextSize,
    pub open_at_login: bool,
    pub keep_history: bool,
    pub onboarding_step: u32,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // ctrl+space belongs to the input source switcher.
            shortcut: "ctrl+opt+space".into(),
            hands_free: true,
            spoken_replies: false,
            sounds: true,
            ask_me: AskMe::Surprises,
            pace: Pace::Balanced,
            engine_mode: EngineMode::Steady,
            text_size: TextSize::Normal,
            open_at_login: false,
            keep_history: true,
            onboarding_step: 0,
            onboarded: false,
        }
    }
}

impl Settings {
    /// A copy with the given fields replaced. Unknown names and wrong types are refused, and nothing changes.
    pub fn with(&self, patch: Map<String, Value>) -> Result<Settings, Fault> {
        let mut whole = serde_json::to_value(self).expect("settings are plain data");
        for (name, value) in patch {
            match whole.get_mut(&name) {
                Some(slot) => *slot = value,
                None => return Err(Fault::new(format!("There is no setting called “{name}”."))),
            }
        }
        serde_json::from_value(whole)
            .map_err(|e| Fault::new(format!("That setting could not be saved: {e}.")))
    }
}

/// Every setting is written down, also those that nobody ever touched. So a new default reaches a file only if the file
/// says which defaults it knows.
///
/// 2: hands-free is on.
const EDITION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct File {
    /// Files from before editions have none.
    #[serde(default)]
    edition: u32,
    #[serde(flatten)]
    settings: Settings,
}

impl File {
    /// Brings in the defaults that changed since the file was written.
    fn up_to_date(self) -> Settings {
        let mut settings = self.settings;
        if self.edition < 2 {
            settings.hands_free = Settings::default().hands_free;
        }
        settings
    }
}

pub struct SettingsFile {
    path: PathBuf,
    current: Settings,
}

impl SettingsFile {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let current = match store::read::<File>(&path) {
            Ok(Loaded::Read(file)) => file.up_to_date(),
            Ok(Loaded::Missing) => Settings::default(),
            Ok(Loaded::Damaged(_)) => {
                tracing::warn!("settings.json was damaged and has been set aside");
                Settings::default()
            }
            Err(e) => {
                tracing::warn!("cannot read settings.json: {e}");
                Settings::default()
            }
        };
        Self { path, current }
    }

    pub fn get(&self) -> &Settings {
        &self.current
    }

    /// Changes memory only after the file is safely written.
    pub fn replace(&mut self, next: Settings) -> Result<(), Fault> {
        if next == self.current {
            return Ok(());
        }
        let file = File {
            edition: EDITION,
            settings: next,
        };
        store::write(&self.path, &file).map_err(|e| {
            Fault::new(format!(
                "Your settings could not be saved: {e}. Check that the disk is not full."
            ))
        })?;
        self.current = file.settings;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn patch(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let before = Settings::default();
        let after = before
            .with(patch(json!({ "pace": "fast", "sounds": false })))
            .unwrap();
        assert_eq!(
            after,
            Settings {
                pace: Pace::Fast,
                sounds: false,
                ..before
            }
        );
    }

    #[test]
    fn a_wrong_patch_is_refused_whole() {
        let settings = Settings::default();
        for bad in [
            json!({ "sounds": false, "nope": 1 }),
            json!({ "pace": "reckless" }),
            json!({ "sounds": null }),
            json!({ "onboarding_step": -1 }),
            json!({ "text_size": "enormous" }),
            json!({ "ask_me": "sometimes" }),
        ] {
            assert!(settings.with(patch(bad)).is_err());
        }
    }

    /// The browser stand-in starts from the same choices, so that what is reviewed there is what people get.
    #[test]
    fn the_mock_has_the_same_defaults() {
        let mock = include_str!("../../../ui/src/shared/bridge-mock.ts");
        let start = mock.find("let settings: Settings = {").unwrap();
        let theirs = &mock[start..start + mock[start..].find("};").unwrap()];
        let ours = serde_json::to_value(Settings::default()).unwrap();
        for (name, value) in ours.as_object().unwrap() {
            // Which part of the tour is shown depends on the scene.
            if name != "onboarded" {
                let start = theirs.find(&format!("{name}: ")).unwrap_or(theirs.len());
                let said = theirs[start..].split(',').next().unwrap_or_default();
                // Some can be set in the address of the page, and then the usual value comes last.
                assert!(said.ends_with(&format!(" {value}")), "{name}: {said}");
            }
        }
    }

    #[test]
    fn choices_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = SettingsFile::open(dir.path());
        assert_eq!(file.get(), &Settings::default());
        file.replace(Settings {
            onboarding_step: 4,
            ..Settings::default()
        })
        .unwrap();
        assert_eq!(SettingsFile::open(dir.path()).get().onboarding_step, 4);
    }

    #[test]
    fn old_and_damaged_files_fall_back_field_by_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{ "sounds": false, "from_the_future": 3 }"#).unwrap();
        assert_eq!(
            SettingsFile::open(dir.path()).get(),
            &Settings {
                sounds: false,
                ..Settings::default()
            }
        );
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(SettingsFile::open(dir.path()).get(), &Settings::default());
        assert!(dir.path().join("settings.damaged.json").exists());
    }

    #[test]
    fn hands_free_comes_on_once_and_then_the_person_decides() {
        assert!(Settings::default().hands_free);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // As the first version wrote it, whether or not anybody had chosen this.
        std::fs::write(&path, r#"{ "hands_free": false, "sounds": false }"#).unwrap();
        let mut file = SettingsFile::open(dir.path());
        assert!(file.get().hands_free && !file.get().sounds);
        file.replace(Settings {
            hands_free: false,
            ..file.get().clone()
        })
        .unwrap();
        assert!(!SettingsFile::open(dir.path()).get().hands_free);
    }

    #[test]
    fn a_failed_save_leaves_memory_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = SettingsFile::open(&dir.path().join("a"));
        std::fs::write(dir.path().join("a"), "a file where the folder should be").unwrap();
        assert!(
            file.replace(Settings {
                sounds: false,
                ..Settings::default()
            })
            .is_err()
        );
        assert!(file.get().sounds);
    }
}
