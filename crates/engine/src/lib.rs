//! Runs the vision-language model in a child process and implements [`contract::Planner`] over it.
//!
//! The engine (Splash or llama-server) listens only on a UNIX socket in a private directory and needs a
//! random key that changes at every launch. The only outbound traffic in this crate is
//! [`download`], which fetches files pinned to a revision and a SHA-256.

pub mod catalogue;
pub mod client;
pub mod download;
pub mod exchange;
pub mod hardware;
pub mod launch;
pub mod llama;
pub mod net;
pub mod process;
pub mod select;
pub mod selftest;
pub mod splash;
mod sse;
mod wire;

pub use catalogue::{Catalogue, Mode, Model, ModelFile, ModelPaths, Profile, VoiceModel};
pub use client::Client;
pub use download::Downloader;
pub use hardware::Hardware;
pub use process::Status;
pub use select::{Engine, EngineError, Setup};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    Splash,
    Llama,
}

impl std::fmt::Display for EngineKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            EngineKind::Splash => "Splash",
            EngineKind::Llama => "llama-server",
        })
    }
}
