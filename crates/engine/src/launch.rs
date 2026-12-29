//! How to start one engine, independent of which one it is.

use crate::EngineKind;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

/// The name every request uses for the loaded model.
pub const MODEL_NAME: &str = "local/agent";
/// Images above this are scaled down by the engine. Below 1024 tokens, Qwen models stop locating things
/// well. One token covers 32x32 pixels, so 1400 tokens keep a 1376x864 screenshot at full size.
pub const MIN_IMAGE_TOKENS: u32 = 1024;
pub const MAX_IMAGE_TOKENS: u32 = 1400;

#[derive(Clone, Debug)]
pub struct Launch {
    pub engine: EngineKind,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    /// Environment variable that carries the key. Arguments would show it to every process.
    pub key_env: &'static str,
    pub socket: PathBuf,
    /// Answers 200 once the model can take requests.
    pub ready_path: &'static str,
    pub ready_within: Duration,
    /// Exit code that means "restarting will not help".
    pub gives_up_with: Option<i32>,
}

/// Folders an engine may write to.
#[derive(Clone, Debug)]
pub struct Folders {
    /// Holds the socket, so it is private to the user. Keep it short: a socket path has at most 103 bytes.
    pub run: PathBuf,
    /// The engine's own prepared files.
    pub data: PathBuf,
    pub log: PathBuf,
}

/// Collects arguments of mixed types.
#[derive(Default)]
pub(crate) struct Args(pub Vec<OsString>);

impl Args {
    pub fn flag(&mut self, name: &str) -> &mut Self {
        self.0.push(name.into());
        self
    }
    pub fn pair(&mut self, name: &str, value: impl Into<OsString>) -> &mut Self {
        self.0.push(name.into());
        self.0.push(value.into());
        self
    }
    pub fn path(&mut self, name: &str, value: Option<&Path>) -> &mut Self {
        if let Some(value) = value {
            self.pair(name, value);
        }
        self
    }
}

pub(crate) fn seconds(duration: Duration) -> String {
    duration.as_secs().max(1).to_string()
}
