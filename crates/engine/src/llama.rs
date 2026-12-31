//! llama-server, the fallback engine. Flags checked against `llama-server --help`, version 1.2.0 (b13368).

use crate::{
    EngineKind, ModelPaths,
    catalogue::Profile,
    launch::{Args, Folders, Launch, MAX_IMAGE_TOKENS, MIN_IMAGE_TOKENS, MODEL_NAME, seconds},
};
use std::{path::Path, time::Duration};

pub const READY_WITHIN: Duration = Duration::from_secs(180);

pub fn launch(
    program: &Path,
    model: &ModelPaths,
    profile: &Profile,
    folders: &Folders,
    idle_release: Duration,
) -> Launch {
    let socket = folders.run.join("llama.sock");
    let profile = &profile.llama;
    let mut args = Args::default();
    args.pair("--model", &model.weights)
        .path("--mmproj", model.projector.as_deref())
        .pair("--alias", MODEL_NAME)
        .pair("--host", &socket)
        .flag("--offline")
        .flag("--no-ui")
        .flag("--no-slots")
        .pair("--cors-origins", "localhost")
        // One slot: several slots split the context, and Qwen4 has an open bug with them.
        .pair("--parallel", "1")
        .pair("--ctx-size", profile.context_tokens.to_string())
        .pair("--n-gpu-layers", "all")
        .pair("--flash-attn", "on")
        .pair("--cache-type-k", &profile.cache_type)
        .pair("--cache-type-v", &profile.cache_type)
        .pair("--load-mode", "mmap")
        .pair("--lazy-mode", "on")
        .pair("--batch-size", "2048")
        .pair("--ubatch-size", profile.micro_batch.to_string())
        .pair("--cache-ram", profile.prompt_cache_mib.to_string())
        .pair("--ctx-checkpoints", "16")
        .flag("--jinja")
        .flag("--no-chat-input-special")
        // Warnings and errors only.
        .pair("--log-verbosity", "2")
        .pair("--sleep-idle-seconds", seconds(idle_release));
    if model.projector.is_some() {
        args.pair("--image-min-tokens", MIN_IMAGE_TOKENS.to_string())
            .pair("--image-max-tokens", MAX_IMAGE_TOKENS.to_string());
    }
    Launch {
        engine: EngineKind::Llama,
        program: program.into(),
        args: args.0,
        env: vec![],
        key_env: "LLAMA_API_KEY",
        socket,
        ready_path: "/health",
        ready_within: READY_WITHIN,
        gives_up_with: None,
    }
}
