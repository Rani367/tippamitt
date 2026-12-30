//! The package: one folder with packed files and a list that says what a decoder and a player cannot know.

use crate::{Clip, SoundError};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

/// The list beside the files.
pub const LIST: &str = "sounds.json";

/// One file of the package. All times are in samples at 48 kHz.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub length: usize,
    /// So much of the file comes before the sound. A loop is packed with its own end before it and its own beginning
    /// after it, so that the packing leaves no trace at the seam.
    #[serde(default)]
    pub skip: usize,
    /// Until it has fallen by 30 dB for good.
    pub heard: usize,
    /// Music only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<Measure>,
}

/// How a piece of music is counted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    /// The length of a bar, which need not be whole. The first one begins with the piece.
    pub bar: f64,
    /// Where it goes over to the next piece, in bars. What follows is the room that rings on.
    pub bars: u32,
    /// In the leap: when Tip's feet touch the wood.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lands: Option<usize>,
}

impl Measure {
    /// The bar line with this number, from the beginning of the piece.
    pub(crate) fn line(&self, number: u64) -> u64 {
        (self.bar * number as f64).round() as u64
    }
    pub(crate) fn end(&self) -> u64 {
        self.line(self.bars.into())
    }
}

/// Where sounds come from.
#[derive(Clone, Debug, Default)]
pub struct Library {
    folder: PathBuf,
    entries: BTreeMap<String, Entry>,
    /// Those that are in memory from the start.
    clips: HashMap<String, Clip>,
}

impl Library {
    pub fn open(folder: &Path) -> Result<Self, SoundError> {
        let path = folder.join(LIST);
        let text = fs::read(&path).map_err(|e| SoundError::File(path, e))?;
        Ok(Self {
            folder: folder.into(),
            entries: serde_json::from_slice(&text)?,
            clips: HashMap::new(),
        })
    }

    /// Sounds that are in memory already.
    pub fn of(clips: impl IntoIterator<Item = (String, Entry, Clip)>) -> Self {
        let mut library = Self::default();
        for (name, entry, clip) in clips {
            library.entries.insert(name.clone(), entry);
            library.clips.insert(name, clip);
        }
        library
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name)
    }

    pub(crate) fn measure(&self, name: &str) -> Option<Measure> {
        self.entry(name)?.music
    }

    /// It could not be read, so it is as if nobody had made it.
    pub(crate) fn forget(&mut self, name: &str) {
        self.entries.remove(name);
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn load(&self, name: &str) -> Result<Clip, SoundError> {
        if let Some(clip) = self.clips.get(name) {
            return Ok(clip.clone());
        }
        let entry = self
            .entry(name)
            .ok_or_else(|| SoundError::Missing(name.into()))?;
        Clip::read(
            &self.folder.join(format!("{name}.m4a")),
            entry.skip,
            entry.length,
        )
    }
}
