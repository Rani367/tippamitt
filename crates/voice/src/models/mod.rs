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
use crate::session::Part;
use crate::speaker::is_english;
use crate::{AppleRecognizer, EnergyVad, Recognizer, SpeechFile, Stage, TextTurn, VoiceError};
use std::path::{Path, PathBuf};
use trial::Trial;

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

impl SpeechModels {
    /// The file for `stage`, if it is there. One of another size has not arrived completely, or is
    /// not the version this was tested with. The content was checked when it was downloaded.
    pub(crate) fn file(&self, stage: Stage, languages: &[String]) -> Option<&Path> {
        let (path, file) = match stage {
            // It knows no other language, and would write English words for all of them.
            Stage::Recognizer if !matches!(languages, [only] if is_english(only)) => return None,
            Stage::Recognizer => (&self.recognizer, &RECOGNIZER),
            Stage::Activity => (&self.activity, &ACTIVITY),
            Stage::Turn => (&self.turn, &TURN),
        };
        let whole = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == file.bytes);
        whole.then_some(path)
    }
}

/// What macOS and this crate bring along.
pub(crate) fn built_in(stage: Stage, languages: &[String]) -> Part {
    match stage {
        Stage::Recognizer => Part::Recognizer(Box::new(AppleRecognizer::new(languages.to_vec()))),
        Stage::Activity => Part::Activity(Box::new(EnergyVad::new())),
        Stage::Turn => Part::Turn(Box::new(TextTurn)),
    }
}

/// Loads a stage and tries it out. Takes seconds at worst, so call it off the voice worker.
pub(crate) fn load(stage: Stage, file: &Path, languages: &[String]) -> Result<Part, VoiceError> {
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
            let second = Box::new(AppleRecognizer::new(languages.to_vec()));
            let mut pair = Backed::new(first, second, languages.first().cloned());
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
            .map(|locale| models.file(Stage::Recognizer, &[locale.into()]).is_some());
        let both = ["en-US".to_owned(), "he-IL".to_owned()];
        let with_another = models.file(Stage::Recognizer, &both).is_some();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(found, [true, true, true, false, false, false]);
        assert!(!with_another, "it would write English words for Hebrew");
    }
}
