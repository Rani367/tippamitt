//! The person's choices, kept in `settings.json`.

use crate::{
    shortcut,
    store::{self, Loaded},
    types::Fault,
};
pub use contract::ui::AskMe;
use contract::{say, words::Tongue};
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
    /// What woke Tip until something else on this Mac turned out to use it. `None` once the person has picked one.
    pub shortcut_before: Option<String>,
    /// The person typed what they asked for last, and has not pressed the microphone button since. No microphone is opened.
    pub microphone_off: bool,
    /// Counts while they speak.
    pub hands_free: bool,
    pub spoken_replies: bool,
    pub sounds: bool,
    /// In the tour.
    pub music: bool,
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
    /// Tip has said once that he stays when the window closes.
    pub told_where: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: shortcut::CANDIDATES[0].into(),
            shortcut_before: None,
            microphone_off: false,
            hands_free: true,
            spoken_replies: false,
            sounds: true,
            music: true,
            ask_me: AskMe::Surprises,
            text_size: TextSize::Normal,
            language: None,
            wake_word: false,
            open_at_login: false,
            keep_history: true,
            onboarding_step: 0,
            onboarded: false,
            told_where: false,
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
                None => {
                    return Err(Fault::new(say!(
                        "There is no setting called “{name}”.",
                        name = name
                    )));
                }
            }
        }
        serde_json::from_value(whole).map_err(|e| {
            tracing::warn!("a setting was refused: {e}");
            Fault::new(say!("That could not be saved. Try again."))
        })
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

/// Every setting is written down, also those that nobody ever touched. So a new default reaches a file only if the file
/// says which defaults it knows.
///
/// 2: hands-free is on.
const EDITION: u32 = 2;

#[derive(Serialize)]
struct File {
    edition: u32,
    #[serde(flatten)]
    settings: Settings,
}

/// What was a choice between speaking and typing for one day is the state of the microphone now.
const OLD_NAME: (&str, &str) = ("typing_only", "microphone_off");

/// What a file says, with the defaults that changed since it was written. A choice that means nothing here, such as one
/// from a newer version, costs that one choice and not all the others.
fn up_to_date(mut file: Map<String, Value>) -> Settings {
    // Files from before editions have none.
    let edition = file.remove("edition").and_then(|e| e.as_u64()).unwrap_or(0);
    let (old, new) = OLD_NAME;
    if let Some(value) = file.remove(old) {
        file.entry(new).or_insert(value);
    }
    let mut settings = Settings::default();
    for (name, value) in file {
        match settings.with([(name.clone(), value)].into_iter().collect()) {
            Ok(next) => settings = next,
            Err(_) => tracing::warn!("“{name}” in settings.json was left out"),
        }
    }
    if edition < 2 {
        settings.hands_free = Settings::default().hands_free;
    }
    settings
}

pub struct SettingsFile {
    path: PathBuf,
    current: Settings,
}

impl SettingsFile {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let current = match store::read::<Map<String, Value>>(&path) {
            Ok(Loaded::Read(file)) => up_to_date(file),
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

    /// Holds from this moment, also where it cannot be written down: nobody may be heard because a disk is full.
    pub fn turn_microphone(&mut self, off: bool) -> Result<(), Fault> {
        let next = Settings {
            microphone_off: off,
            ..self.current.clone()
        };
        let saved = self.replace(next);
        self.current.microphone_off = off;
        saved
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
            tracing::warn!("settings.json cannot be written: {e}");
            Fault::new(say!(
                "Your settings could not be saved. Your disk may be full: make some room, and try again."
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
            json!({ "shortcut": null }),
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
        // Three that this version cannot read must not bring the tour back.
        let odd = r#"{ "edition": 9, "onboarded": true, "ask_me": "on_mondays", "language": "tlh", "text_size": 7, "sounds": false }"#;
        std::fs::write(&path, odd).unwrap();
        assert_eq!(
            SettingsFile::open(dir.path()).get(),
            &Settings {
                onboarded: true,
                sounds: false,
                ..Settings::default()
            }
        );
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(SettingsFile::open(dir.path()).get(), &Settings::default());
        assert!(dir.path().join("settings.damaged.json").exists());
    }

    /// As the version of 29 December wrote it, with two choices that are gone since then.
    #[test]
    fn an_update_keeps_every_choice() {
        let dir = tempfile::tempdir().unwrap();
        let file = r#"{ "edition": 2, "shortcut": "ctrl+opt+space", "hands_free": false, "spoken_replies": true,
            "sounds": false, "ask_me": "always", "pace": "balanced", "engine_mode": "steady", "text_size": "large",
            "open_at_login": true, "keep_history": false, "onboarding_step": 5, "onboarded": true }"#;
        std::fs::write(dir.path().join("settings.json"), file).unwrap();
        assert_eq!(
            SettingsFile::open(dir.path()).get(),
            &Settings {
                shortcut: "ctrl+opt+space".into(),
                shortcut_before: None,
                microphone_off: false,
                hands_free: false,
                spoken_replies: true,
                sounds: false,
                music: true,
                ask_me: AskMe::Always,
                text_size: TextSize::Large,
                language: None,
                wake_word: false,
                open_at_login: true,
                keep_history: false,
                onboarding_step: 5,
                onboarded: true,
                told_where: false,
            }
        );
        assert!(!dir.path().join("settings.damaged.json").exists());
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

    /// Nobody who speaks loses the microphone over an update, and nobody who types is heard after one.
    #[test]
    fn the_microphone_stays_as_it_was_over_an_update_and_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        for old in [
            r#"{ "hands_free": false }"#,
            r#"{ "edition": 2, "hands_free": true }"#,
            r#"{ "edition": 2, "typing_only": "sometimes" }"#,
            r#"{ "edition": 2, "typing_only": false }"#,
            r#"{ "edition": 2, "typing_only": true, "microphone_off": false }"#,
        ] {
            std::fs::write(&path, old).unwrap();
            let file = SettingsFile::open(dir.path());
            assert!(!file.get().microphone_off, "{old}");
        }
        // As the version of 30 December wrote it for somebody who had chosen to type.
        let old = r#"{ "edition": 2, "typing_only": true, "hands_free": false }"#;
        std::fs::write(&path, old).unwrap();
        let mut file = SettingsFile::open(dir.path());
        assert!(file.get().microphone_off && !file.get().hands_free);
        for off in [false, true] {
            file.turn_microphone(off).unwrap();
            file = SettingsFile::open(dir.path());
            assert_eq!(file.get().microphone_off, off);
            assert!(!file.get().hands_free, "the rest stays");
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("typing_only"), "{text}");
        }
    }

    #[test]
    fn a_full_disk_does_not_keep_the_microphone_on() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = SettingsFile::open(&dir.path().join("a"));
        std::fs::write(dir.path().join("a"), "a file where the folder should be").unwrap();
        assert!(file.turn_microphone(true).is_err());
        assert!(file.get().microphone_off);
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
