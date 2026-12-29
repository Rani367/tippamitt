//! The person's choices, kept in `settings.json`.

use crate::{
    store::{self, Loaded},
    types::Fault,
};
pub use contract::ui::AskMe;
use contract::words::Tongue;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSize {
    #[default]
    Normal,
    Large,
    Larger,
}

impl TextSize {
    /// 1 for normal. The pages have the same, `TEXT_SIZES` in `text-size.ts`, in percent.
    pub fn scale(self) -> f64 {
        match self {
            Self::Normal => 1.0,
            Self::Large => 1.25,
            Self::Larger => 1.5,
        }
    }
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
    pub text_size: TextSize,
    /// Of the interface. `None` is the first language of macOS that we have.
    pub language: Option<Tongue>,
    /// Answer to "Hey Tippamitt". No page shows it until the detector is good enough.
    pub wake_word: bool,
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
            hands_free: false,
            spoken_replies: false,
            sounds: true,
            ask_me: AskMe::Surprises,
            text_size: TextSize::Normal,
            language: None,
            wake_word: false,
            open_at_login: false,
            keep_history: true,
            onboarding_step: 0,
            onboarded: false,
        }
    }
}

/// The languages whose words a native reader has read. The pages have the same list, `OFFERED` in `words.ts`.
const OFFERED: &[Tongue] = &[Tongue::En];

impl Settings {
    /// What the person chose, or else the first of their languages that we have.
    pub fn tongue(&self, languages: &[String]) -> Tongue {
        tongue(self.language, languages, OFFERED)
    }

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

fn tongue(chosen: Option<Tongue>, languages: &[String], offered: &[Tongue]) -> Tongue {
    let one = |code: &String| {
        let tongue = Tongue::of(std::slice::from_ref(code));
        // English also stands for every language that we do not know.
        (tongue != Tongue::En || code.starts_with("en")).then_some(tongue)
    };
    chosen
        .into_iter()
        .chain(languages.iter().filter_map(one))
        .find(|tongue| offered.contains(tongue))
        .unwrap_or_default()
}

pub struct SettingsFile {
    path: PathBuf,
    current: Settings,
}

impl SettingsFile {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let current = match store::read(&path) {
            Ok(Loaded::Read(settings)) => settings,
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
        store::write(&self.path, &next).map_err(|e| {
            Fault::new(format!(
                "Your settings could not be saved: {e}. Check that the disk is not full."
            ))
        })?;
        self.current = next;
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
            .with(patch(json!({ "text_size": "large", "sounds": false })))
            .unwrap();
        assert_eq!(
            after,
            Settings {
                text_size: TextSize::Large,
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
            json!({ "sounds": null }),
            json!({ "onboarding_step": -1 }),
            json!({ "text_size": "enormous" }),
            json!({ "ask_me": "sometimes" }),
            json!({ "language": "klingon" }),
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
    fn a_language_is_used_only_once_somebody_has_read_it() {
        let mac = |list: &[&str]| -> Vec<String> { list.iter().map(|l| l.to_string()).collect() };
        let some = [Tongue::En, Tongue::He, Tongue::De];
        for (chosen, languages, wanted) in [
            (None, mac(&["he-IL", "en-US"]), Tongue::He),
            (None, mac(&["pt-BR", "de-AT", "en-GB"]), Tongue::De),
            (None, mac(&["fr-FR"]), Tongue::En),
            (None, mac(&["fr-FR", "en-FR", "de-DE"]), Tongue::En),
            (Some(Tongue::De), mac(&["he-IL"]), Tongue::De),
            (Some(Tongue::Fr), mac(&["he-IL"]), Tongue::He),
        ] {
            assert_eq!(tongue(chosen, &languages, &some), wanted, "{languages:?}");
        }
        let pages = include_str!("../../../ui/src/shared/words.ts");
        let list = pages
            .lines()
            .find_map(|l| l.strip_prefix("export const OFFERED: readonly Tongue[] = "));
        assert_eq!(
            list.unwrap().replace(", ", ","),
            format!("{};", json!(OFFERED)),
            "the pages and the rest speak the same languages"
        );
    }

    #[test]
    fn text_is_as_large_in_a_drawing_as_on_a_page() {
        let pages = include_str!("../../../ui/src/shared/text-size.ts");
        for (name, size) in [
            ("normal", TextSize::Normal),
            ("large", TextSize::Large),
            ("larger", TextSize::Larger),
        ] {
            let percent = format!("{name}: {}", size.scale() * 100.0);
            assert!(pages.contains(&percent), "{percent}");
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
