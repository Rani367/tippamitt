//! Compares our flags with the programs' own help. Starts no server and loads no model.
//!
//! Set `ENGINE_SPLASH` and `ENGINE_LLAMA` to check other copies than the ones from Homebrew, such as those in the app.

use engine::{
    Catalogue, EngineKind, Mode, ModelPaths,
    launch::{Folders, Launch},
    llama, splash,
};
use std::{path::Path, process::Command, time::Duration};

fn check(program: &Path, subcommand: &[&str], launches: &[Launch]) {
    let output = Command::new(program)
        .args(subcommand)
        .arg("--help")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    let words: Vec<&str> = help
        .split(|c: char| c.is_whitespace() || "[],".contains(c))
        .collect();
    for arg in launches.iter().flat_map(|l| &l.args) {
        let arg = arg.to_string_lossy();
        assert!(
            !arg.starts_with("--") || words.contains(&arg.as_ref()),
            "{} has no {arg}",
            program.display()
        );
    }
}

#[test]
#[ignore = "needs Splash and llama-server"]
fn the_engines_know_every_flag() {
    let model = ModelPaths {
        id: "x".into(),
        weights: "/m/x.gguf".into(),
        projector: Some("/m/p.gguf".into()),
        draft_dir: Some("/m/draft".into()),
        coordinate_max: 1000,
        engines: vec![EngineKind::Splash, EngineKind::Llama],
        resident_bytes: 1,
    };
    let folders = Folders {
        run: "/r".into(),
        data: "/d".into(),
        log: "/l".into(),
    };
    let program = |name, installed: &str| {
        std::env::var_os(name).map_or_else(|| installed.into(), std::path::PathBuf::from)
    };
    let (splash, llama) = (
        program("ENGINE_SPLASH", "/opt/homebrew/bin/splash"),
        program("ENGINE_LLAMA", "/opt/homebrew/bin/llama-server"),
    );
    let idle = Duration::from_secs(600);
    let profiles = Catalogue::built_in().unwrap().profiles;
    let of_splash: Vec<Launch> = profiles
        .iter()
        .flat_map(|p| [Mode::Steady, Mode::Fast].map(|mode| (p, mode)))
        .map(|(p, mode)| splash::launch(&splash, &model, p, mode, &folders, idle))
        .collect();
    let of_llama: Vec<Launch> = profiles
        .iter()
        .map(|p| llama::launch(&llama, &model, p, &folders, idle))
        .collect();
    check(&splash, &["serve"], &of_splash);
    check(&llama, &[], &of_llama);
}
