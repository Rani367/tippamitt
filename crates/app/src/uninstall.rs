//! Taking Tippamitt off the Mac, after a native confirmation.

use crate::{login, shell::Shell, system, types::Fault};
use contract::say;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

pub const BUNDLE_ID: &str = "app.tippamitt.mac";

/// What the person is asked before anything goes.
pub fn question(demo: bool) -> (String, String) {
    let text = if demo {
        "This is the demo, so only the demo's own settings and history are deleted. The app and your permissions stay as they are.".to_owned()
    } else {
        say!(
            "This deletes what Tip downloaded, your settings, everything Tip remembers and has learnt, and your history, and takes back the macOS permissions you gave. The app moves to the Trash. What is deleted cannot be brought back."
        )
    };
    (say!("Remove Tippamitt from this Mac?"), text)
}

/// The `.app` this process runs from, if any.
pub fn bundle() -> Option<PathBuf> {
    bundle_of(&std::env::current_exe().ok()?)
}

fn bundle_of(program: &Path) -> Option<PathBuf> {
    let bundle = program.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app" && program.parent()?.ends_with("Contents/MacOS"))
        .then(|| bundle.to_owned())
}

#[derive(Debug, PartialEq)]
enum Step {
    EraseAgentFiles,
    LeaveLoginItems,
    DeleteFolder(PathBuf),
    /// What WebKit and macOS keep for every app.
    DeleteTraces,
    ResetPermissions,
    TrashApp(PathBuf),
}

fn plan(demo: bool, data: &Path, bundle: Option<PathBuf>) -> Vec<Step> {
    if demo {
        return vec![Step::DeleteFolder(data.to_owned())];
    }
    let mut steps = vec![
        Step::EraseAgentFiles,
        Step::LeaveLoginItems,
        Step::DeleteFolder(data.to_owned()),
        Step::DeleteTraces,
        Step::ResetPermissions,
    ];
    steps.extend(bundle.map(Step::TrashApp));
    steps
}

/// Only ever our own folder, whatever went wrong before.
fn may_delete(folder: &Path) -> bool {
    folder.is_absolute()
        && (folder.ends_with(BUNDLE_ID) || folder.ends_with(Path::new(BUNDLE_ID).join("demo")))
}

fn traces(home: &Path) -> [PathBuf; 5] {
    let library = home.join("Library");
    [
        library.join("WebKit").join(BUNDLE_ID),
        library.join("Caches").join(BUNDLE_ID),
        library.join("HTTPStorages").join(BUNDLE_ID),
        library
            .join("Preferences")
            .join(format!("{BUNDLE_ID}.plist")),
        library
            .join("Saved Application State")
            .join(format!("{BUNDLE_ID}.savedState")),
    ]
}

/// The engine keeps a few notes beside those of every other copy of it, under its own name and not in our folder. Only ours
/// go, and the folders only if nothing else is in them.
fn forget_engine(home: &Path) {
    let folder = home.join("Library/Application Support/Splash");
    let runtime = folder.join("runtime");
    let ours = format!("serve-{}", engine::splash::RECORD_PORT);
    for end in ["lock", "json"] {
        let _ = std::fs::remove_file(runtime.join(format!("{ours}.{end}")));
    }
    let others = std::fs::read_dir(&runtime)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("serve-"));
    if !others {
        let _ = std::fs::remove_file(runtime.join("serve.lock"));
    }
    for folder in [runtime, folder] {
        let _ = std::fs::remove_dir(folder);
    }
}

/// Blocking. Stops at the first step that fails, so the person can try again. Only what macOS has to do does not hold up
/// the rest, because trying again could fail in the same way for ever.
pub fn run(shell: &Arc<Shell>) -> Result<(), Fault> {
    shell.keep_no_history(true);
    let result = remove(shell);
    if result.is_err() {
        shell.keep_no_history(false);
    }
    result
}

fn remove(shell: &Arc<Shell>) -> Result<(), Fault> {
    let demo = shell.backend.is_demo();
    let mut left = None;
    for step in plan(demo, &shell.data_dir, bundle()) {
        match step {
            Step::EraseAgentFiles => shell.backend.erase()?,
            // Without the app there is nothing left that macOS could open.
            Step::LeaveLoginItems => {
                if let Err(fault) = login::set(false) {
                    tracing::warn!("{fault}");
                }
            }
            Step::DeleteFolder(folder) if may_delete(&folder) => {
                match std::fs::remove_dir_all(&folder) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        tracing::warn!("cannot delete {}: {e}", folder.display());
                        return Err(Fault::new("Some files could not be deleted. Try again."));
                    }
                    _ => {}
                }
            }
            Step::DeleteFolder(folder) => tracing::warn!(
                "left {} alone, because it is not Tippamitt's own folder",
                folder.display()
            ),
            Step::DeleteTraces => {
                if let Some(home) = std::env::home_dir() {
                    for trace in traces(&home) {
                        // Small leftovers. Not worth stopping for.
                        let _ = if trace.is_dir() {
                            std::fs::remove_dir_all(trace)
                        } else {
                            std::fs::remove_file(trace)
                        };
                    }
                    forget_engine(&home);
                }
            }
            Step::ResetPermissions => {
                let reset = Command::new("/usr/bin/tccutil")
                    .args(["reset", "All", BUNDLE_ID])
                    .output();
                if !reset.is_ok_and(|r| r.status.success()) {
                    left = Some(Fault::new(
                        "Tippamitt is gone, but macOS did not take back the permissions. Remove it from the lists under Privacy & Security in System Settings, then quit it.",
                    ));
                }
            }
            Step::TrashApp(app) => {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&app.to_string_lossy()));
                NSFileManager::defaultManager()
                    .trashItemAtURL_resultingItemURL_error(&url, None)
                    .map_err(|e| Fault::new(format!("Everything else is gone, but the app could not be moved: {} Drag it to the Trash yourself.", e.localizedDescription())))?;
            }
        }
    }
    if !demo {
        // The windows are still open, and whatever they write until we have quit has to go as well.
        let again = written_until_the_end(std::env::home_dir().as_deref(), &shell.data_dir);
        if let Err(e) = system::delete_afterwards(&again) {
            tracing::warn!("some traces may stay: {e}");
        }
    }
    left.map_or(Ok(()), Err)
}

fn written_until_the_end(home: Option<&Path>, data: &Path) -> Vec<PathBuf> {
    let own = Some(data).filter(|d| may_delete(d)).map(Path::to_owned);
    home.map(traces).into_iter().flatten().chain(own).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_demo_only_deletes_its_own_folder() {
        let data = Path::new("/Users/x/Library/Application Support/app.tippamitt.mac/demo");
        assert_eq!(
            plan(true, data, Some("/Applications/Tippamitt.app".into())),
            [Step::DeleteFolder(data.to_owned())]
        );
    }

    #[test]
    fn models_go_before_the_app_does() {
        let steps = plan(
            false,
            Path::new("/data"),
            Some("/Applications/Tippamitt.app".into()),
        );
        assert_eq!(steps.first(), Some(&Step::EraseAgentFiles));
        assert_eq!(
            steps.last(),
            Some(&Step::TrashApp("/Applications/Tippamitt.app".into()))
        );
        assert_eq!(plan(false, Path::new("/data"), None).len(), 5);
    }

    #[test]
    fn no_other_folder_can_be_deleted() {
        assert!(may_delete(Path::new(
            "/Users/x/Library/Application Support/app.tippamitt.mac"
        )));
        assert!(may_delete(Path::new(
            "/Users/x/Library/Application Support/app.tippamitt.mac/demo"
        )));
        for path in [
            "/",
            "/Users/x",
            "/Users/x/Library/Application Support",
            "app.tippamitt.mac",
            "/x/app.tippamitt.mac/models",
            "/x/not-app.tippamitt.mac",
        ] {
            assert!(!may_delete(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn what_comes_back_while_we_quit_goes_as_well_and_nothing_else_does() {
        let home = Path::new("/Users/x");
        let data = home.join("Library/Application Support").join(BUNDLE_ID);
        let all = written_until_the_end(Some(home), &data);
        assert_eq!(all.len(), 6);
        assert!(all.contains(&data) && all.contains(&home.join("Library/WebKit").join(BUNDLE_ID)));
        for place in &all {
            let name = place.file_name().unwrap().to_string_lossy();
            assert!(place.starts_with("/Users/x/Library") && name.starts_with(BUNDLE_ID));
        }
        assert_eq!(written_until_the_end(Some(home), home).len(), 5);
        assert!(written_until_the_end(None, home).is_empty());
    }

    #[test]
    fn what_the_engine_wrote_elsewhere_goes_and_what_others_wrote_stays() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("Library/Application Support/Splash");
        let runtime = folder.join("runtime");
        let write = |names: &[&str]| {
            std::fs::create_dir_all(&runtime).unwrap();
            for name in names {
                std::fs::write(runtime.join(name), "").unwrap();
            }
        };
        let ours = ["serve-48731.lock", "serve-48731.json", "serve.lock"];
        write(&ours);
        forget_engine(home.path());
        assert!(!folder.exists());
        forget_engine(home.path());

        // Somebody who uses Splash on their own.
        write(&ours);
        write(&["serve-8000.lock"]);
        std::fs::create_dir(folder.join("models")).unwrap();
        forget_engine(home.path());
        assert!(!runtime.join(ours[0]).exists() && !runtime.join(ours[1]).exists());
        assert!(runtime.join("serve-8000.lock").exists() && runtime.join("serve.lock").exists());
        assert!(folder.join("models").exists());
    }

    #[test]
    fn the_bundle_is_only_found_in_the_right_place() {
        assert_eq!(
            bundle_of(Path::new(
                "/Applications/Tippamitt.app/Contents/MacOS/tippamitt"
            )),
            Some("/Applications/Tippamitt.app".into())
        );
        for program in [
            "/x/target/debug/tippamitt",
            "/x/Some.app/Contents/Helpers/tippamitt",
            "/tippamitt",
        ] {
            assert_eq!(bundle_of(Path::new(program)), None);
        }
    }

    #[test]
    fn the_id_matches_the_bundle() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], BUNDLE_ID);
    }

    /// A disk image from Tauri would be packed before `bundle/build.sh` has put the engines, the voice, the sounds and the
    /// licences into the app.
    #[test]
    fn tauri_makes_the_app_and_no_disk_image() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["bundle"]["targets"], serde_json::json!(["app"]));
    }
}
