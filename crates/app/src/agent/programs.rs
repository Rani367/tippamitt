//! Where the engines and the other bundled files are. Outside a bundle, installed copies serve for development.

use engine::select::Programs;
use std::path::{Path, PathBuf};

/// Folders below `Contents/Resources`, put there by `bundle/build.sh`.
const SPLASH: &str = "engines/splash/splash";
const LLAMA: &str = "engines/llama/llama-server";

/// A bundled file or folder. In development, the same thing from the folder that `bundle/fetch.sh` fills.
pub fn resource(name: &str) -> Option<PathBuf> {
    resource_in(&std::env::current_exe().ok()?, name, development())
}

fn development() -> Option<&'static Path> {
    cfg!(debug_assertions).then(|| Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/bundle/vendor")))
}

fn resource_in(program: &Path, name: &str, vendor: Option<&Path>) -> Option<PathBuf> {
    let macos = program.parent()?;
    let bundled = macos
        .ends_with("Contents/MacOS")
        .then(|| macos.with_file_name("Resources").join(name));
    bundled
        .into_iter()
        .chain(vendor.map(|v| v.join(name)))
        .find(|p| p.exists())
}

pub fn find() -> Programs {
    let guard = std::env::current_exe()
        .map(|p| p.with_file_name("engine-guard"))
        .unwrap_or_else(|_| "engine-guard".into());
    let installed = Programs::homebrew(guard.clone());
    let or_installed = |name, installed: Option<PathBuf>| {
        resource(name).or(installed.filter(|_| crate::uninstall::bundle().is_none()))
    };
    Programs {
        guard,
        splash: or_installed(SPLASH, installed.splash),
        llama: or_installed(LLAMA, installed.llama),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_uses_its_own_files_first() {
        let dir = tempfile::tempdir().unwrap();
        let contents = dir.path().join("Tippamitt.app/Contents");
        let vendor = dir.path().join("vendor");
        for folder in [
            contents.join("Resources/voice"),
            vendor.join("voice"),
            vendor.join("engines"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let program = contents.join("MacOS/tippamitt");
        let find = |name, vendor| resource_in(&program, name, vendor);
        assert_eq!(
            find("voice", Some(&vendor)),
            Some(contents.join("Resources/voice"))
        );
        assert_eq!(find("engines", Some(&vendor)), Some(vendor.join("engines")));
        assert_eq!(find("engines", None), None);
        assert_eq!(
            resource_in(Path::new("/x/target/debug/tippamitt"), "voice", None),
            None
        );
    }
}
