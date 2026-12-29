//! Downloaded models that improve on what macOS brings along.

mod parakeet;
mod runtime;
mod silero;
mod smart_turn;
mod trial;

pub use parakeet::ParakeetRecognizer;
pub use silero::SileroVad;
pub use smart_turn::SmartTurn;

use crate::recognizer::Backed;
use crate::{
    AppleRecognizer, EnergyVad, Recognizer, Stage, TextTurn, TurnModel, VoiceActivity, VoiceError,
};
use std::path::{Path, PathBuf};
use trial::Trial;

/// A file to download, pinned to one version of its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechFile {
    /// Name of the Hugging Face repository.
    pub repo: &'static str,
    pub revision: &'static str,
    pub path: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub licence: &'static str,
}

const RECOGNIZER: SpeechFile = SpeechFile {
    repo: "handy-computer/parakeet-unified-en-0.6b-gguf",
    revision: "843b1b175ace04f5a89d379c79e2518c0d065b25",
    path: "parakeet-unified-en-0.6b-Q8_0.gguf",
    bytes: 731_357_568,
    sha256: "4b50b6dd862bf6e346929aaf4f5eaacec003bfa3f56462d6c874b41ef2f38795",
    licence: "NVIDIA Open Model License",
};
const ACTIVITY: SpeechFile = SpeechFile {
    repo: "handy-computer/silero-vad-v6.2-gguf",
    revision: "a9b2d61c20ae4ddf3644edb34969e8185a485448",
    path: "silero-vad-v6.2-F32.gguf",
    bytes: 1_241_056,
    sha256: "0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6",
    licence: "MIT",
};
const TURN: SpeechFile = SpeechFile {
    repo: "handy-computer/smart-turn-v3.2-gguf",
    revision: "c298dfe77553dc2f15a2b2ffee6d256abf96e82a",
    path: "smart-turn-v3.2-Q8_0.gguf",
    bytes: 10_658_336,
    sha256: "23ff4cde7f41b2466cfe39ef273ef67d84c00fe203a732b808eafceecdb25982",
    licence: "BSD-2-Clause",
};

/// Where the downloaded files are, or will be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechModels {
    pub recognizer: PathBuf,
    pub activity: PathBuf,
    pub turn: PathBuf,
}

impl SpeechModels {
    pub const FILES: [SpeechFile; 3] = [RECOGNIZER, ACTIVITY, TURN];

    /// Asks `place` where each file belongs.
    pub fn at(place: impl Fn(&SpeechFile) -> PathBuf) -> Self {
        Self {
            recognizer: place(&RECOGNIZER),
            activity: place(&ACTIVITY),
            turn: place(&TURN),
        }
    }
}

/// One stage, ready to take the place of the one in use.
pub(crate) enum Part {
    Recognizer(Box<dyn Recognizer>),
    Activity(Box<dyn VoiceActivity>),
    Turn(Box<dyn TurnModel>),
}

impl SpeechModels {
    /// The file for `stage`, if it is there. One of another size has not arrived completely, or is
    /// not the version this was tested with. The content was checked when it was downloaded.
    pub(crate) fn file(&self, stage: Stage, locale: &str) -> Option<&Path> {
        let (path, file) = match stage {
            // It knows no other language.
            Stage::Recognizer if !is_english(locale) => return None,
            Stage::Recognizer => (&self.recognizer, &RECOGNIZER),
            Stage::Activity => (&self.activity, &ACTIVITY),
            Stage::Turn => (&self.turn, &TURN),
        };
        let whole = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == file.bytes);
        whole.then_some(path)
    }
}

fn is_english(locale: &str) -> bool {
    let language = locale.split(['-', '_']).next().unwrap_or_default();
    language.eq_ignore_ascii_case("en")
}

/// What macOS and this crate bring along.
pub(crate) fn built_in(stage: Stage, locale: &str) -> Part {
    match stage {
        Stage::Recognizer => Part::Recognizer(Box::new(AppleRecognizer::new(locale))),
        Stage::Activity => Part::Activity(Box::new(EnergyVad::new())),
        Stage::Turn => Part::Turn(Box::new(TextTurn)),
    }
}

/// Loads a stage and tries it out. Takes seconds at worst, so call it off the voice worker.
pub(crate) fn load(stage: Stage, file: &Path, locale: &str) -> Result<Part, VoiceError> {
    let trial = Trial::begin(file)
        .map_err(|e| VoiceError::Recognition(format!("{}: {e}", file.display())))?;
    let Some(_trial) = trial else {
        return Err(VoiceError::Recognition(
            "loading this model ended the app before".into(),
        ));
    };
    Ok(match stage {
        Stage::Recognizer => {
            let first = Box::new(ParakeetRecognizer::new(file));
            let second = Box::new(AppleRecognizer::new(locale));
            let mut pair = Backed::new(first, second);
            pair.prepare()?;
            Part::Recognizer(Box::new(pair))
        }
        Stage::Activity => Part::Activity(Box::new(SileroVad::load(file)?)),
        Stage::Turn => Part::Turn(Box::new(SmartTurn::load(file)?)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parakeet_is_only_for_english() {
        let path = std::env::temp_dir().join(format!("voice-english-{}", std::process::id()));
        // Takes no space on the disk.
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(RECOGNIZER.bytes).unwrap();
        let models = SpeechModels::at(|_| path.clone());
        let found = ["en-US", "en_GB", "EN", "de-DE", "eng", ""]
            .map(|locale| models.file(Stage::Recognizer, locale).is_some());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(found, [true, true, true, false, false, false]);
    }
}
