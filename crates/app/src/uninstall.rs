//! Taking Tippamitt off the Mac, after a native confirmation.

use crate::{login, shell::Shell, types::Fault};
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

/// Blocking. Stops at the first step that fails, so the person can try again. Only the permissions do not hold up the
/// rest, because trying again would fail in the same way for ever.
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
            Step::LeaveLoginItems => login::set(false)?,
            Step::DeleteFolder(folder) if may_delete(&folder) => {
                match std::fs::remove_dir_all(&folder) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(Fault::new(format!(
                            "Some files could not be deleted: {e}. They are in {}.",
                            folder.display()
                        )));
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
    left.map_or(Ok(()), Err)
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
}
