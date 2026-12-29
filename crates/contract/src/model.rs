//! Model access. Both supported engines speak the same small interface.

use serde::{Deserialize, Serialize};
use std::{future::Future, pin::Pin};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    System,
    User,
    Assistant,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub speaker: Speaker,
    pub text: String,
    pub image_png: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Request {
    /// Append-only between calls, so that the engine can reuse its prefix cache.
    pub messages: Vec<Message>,
    pub schema: Option<serde_json::Value>,
    pub max_tokens: u32,
    pub think: bool,
    /// Process the prompt to warm the cache and generate nothing useful.
    pub prefill_only: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    pub prompt_tokens: u32,
    pub cached_tokens: u32,
    pub output_tokens: u32,
    pub first_token_ms: f32,
    pub total_ms: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub timing: Timing,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    /// Not running, or being started again. The same request may work a little later.
    #[error("the engine is not running")]
    NotReady,
    #[error("the engine rejected the request: {0}")]
    Rejected(String),
    #[error("the engine stopped unexpectedly: {0}")]
    Crashed(String),
    #[error("timed out")]
    Timeout,
    /// The text received so far was already passed to `on_text`. Ask for less, not for the same again.
    #[error("the reply did not fit in {max_tokens} tokens")]
    Truncated { max_tokens: u32 },
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Dropping the returned future must cancel generation in the engine.
pub trait Planner: Send + Sync {
    /// `on_text` receives decoded text as it arrives.
    fn run<'a>(
        &'a self,
        request: Request,
        on_text: &'a (dyn Fn(&str) + Send + Sync),
    ) -> BoxFuture<'a, Result<Reply, ModelError>>;
}
