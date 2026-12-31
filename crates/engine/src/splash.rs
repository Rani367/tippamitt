//! Splash, the primary engine. Flags checked against `splash serve --help`, versions 1.9.0 and 1.9.3.

use crate::{
    EngineKind, ModelPaths,
    catalogue::{Mode, Profile},
    launch::{Args, Folders, Launch, MAX_IMAGE_TOKENS, MODEL_NAME, seconds},
};
use std::{ffi::OsString, path::Path, time::Duration};

/// Only names Splash's lock and record files, because it listens on a socket.
pub const RECORD_PORT: &str = "48731";
/// The first start after an update compiles GPU programs, which can take minutes.
pub const READY_WITHIN: Duration = Duration::from_secs(420);
/// Splash restarts its own engine process, and exits with this once it has given up on it.
const EX_UNAVAILABLE: i32 = 69;

pub fn launch(
    program: &Path,
    model: &ModelPaths,
    profile: &Profile,
    mode: Mode,
    folders: &Folders,
    idle_release: Duration,
) -> Launch {
    let socket = folders.run.join("splash.sock");
    let mut host = OsString::from("unix:");
    host.push(&socket);
    let profile = &profile.splash;
    let mut args = Args::default();
    args.flag("serve")
        .pair("--model", MODEL_NAME)
        .pair("--model-dir", &model.weights)
        .path("--mmproj", model.projector.as_deref())
        .path("--draft-model", model.draft_dir.as_deref())
        .flag("--offline")
        .flag("--no-webui")
        .pair("--host", host)
        .pair("--port", RECORD_PORT)
        .pair("--max-memory", &profile.max_memory)
        .pair("--max-context", profile.context_tokens.to_string())
        .pair(
            "--max-image-pixels",
            (MAX_IMAGE_TOKENS * 32 * 32).to_string(),
        )
        .pair("--max-concurrent-requests", "2")
        // On a full Mac this is the only place where the conversation survives between two steps. The files have no name
        // and are gone with the process, however it ends. The second number spares the disk.
        .pair("--max-cache-disk", "4G")
        .pair("--max-cache-disk-writes", "100G")
        .pair("--idle-release", seconds(idle_release))
        .pair("--shutdown-timeout", "0")
        .flag("--allow-idle-sleep");
    args.0
        .extend(profile.flags.of(mode).iter().map(OsString::from));
    Launch {
        engine: EngineKind::Splash,
        program: program.into(),
        args: args.0,
        env: vec![("SPLASH_DATA_DIR".into(), folders.data.join("splash").into())],
        key_env: "SPLASH_API_KEY",
        socket,
        ready_path: "/ready",
        ready_within: READY_WITHIN,
        gives_up_with: Some(EX_UNAVAILABLE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Catalogue;

    #[test]
    fn the_profile_decides_memory_and_context_and_the_mode_the_rest() {
        let model = ModelPaths {
            id: "x".into(),
            weights: "/m/x.gguf".into(),
            projector: None,
            draft_dir: None,
            coordinate_max: 1000,
            engines: vec![EngineKind::Splash],
            resident_bytes: 1,
        };
        let folders = Folders {
            run: "/r".into(),
            data: "/d".into(),
            log: "/l".into(),
        };
        for profile in Catalogue::built_in().unwrap().profiles {
            let idle = Duration::from_secs(600);
            let args = |mode| {
                let launch = launch(Path::new("/splash"), &model, &profile, mode, &folders, idle);
                let args: Vec<_> = launch.args.iter().map(|a| a.to_string_lossy()).collect();
                args.join(" ")
            };
            let (args, fast) = (args(Mode::Steady), args(Mode::Fast));
            let splash = &profile.splash;
            assert!(args.contains(&format!("--max-memory {}", splash.max_memory)));
            assert!(args.contains(&format!("--max-context {}", splash.context_tokens)));
            assert_eq!(args, format!("{fast} {}", splash.flags.steady.join(" ")));
            assert!(args.contains("--max-cache-disk 4G") && args.contains("--host unix:"));
        }
    }
}
