//! Small errands with macOS: opening Tippamitt again, showing the person where the room on their disk went, and opening
//! the licences.

use crate::{agent, types::Fault, uninstall};
use contract::say;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Waits for the first process to end, and then runs the rest. It must not be our child, because those end with us.
const AFTERWARDS: &str =
    r#"(while /bin/kill -0 "$1" 2>/dev/null; do /bin/sleep 0.1; done; shift; exec "$@") &"#;

/// Has macOS open Tippamitt again as soon as it has quit. A new process of its own would not do: macOS gives permissions
/// to what it has opened itself.
pub fn open_again_later() -> Result<(), Fault> {
    let again = || Fault::new(say!("That did not work. Quit me, and open me again."));
    let bundle = uninstall::bundle().ok_or_else(again)?;
    after(std::process::id(), Path::new("/usr/bin/open"), &[bundle]).map_err(|e| {
        tracing::warn!("cannot arrange to be opened again: {e}");
        again()
    })
}

/// Deletes these once we have quit. macOS writes some of them anew at the very end.
pub fn delete_afterwards(places: &[PathBuf]) -> std::io::Result<()> {
    let arguments: Vec<PathBuf> = [PathBuf::from("-rf"), PathBuf::from("--")]
        .into_iter()
        .chain(places.iter().cloned())
        .collect();
    after(std::process::id(), Path::new("/bin/rm"), &arguments)
}

fn after(pid: u32, program: &Path, arguments: &[PathBuf]) -> std::io::Result<()> {
    let status = Command::new("/bin/sh")
        .args(["-c", AFTERWARDS, "sh"])
        .arg(pid.to_string())
        .arg(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(status.to_string()))
    }
}

/// The page of System Settings that says what fills the disk, with a button for each thing.
pub fn open_storage() -> Result<(), Fault> {
    let place = "x-apple.systempreferences:com.apple.settings.Storage";
    let is_open = NSURL::URLWithString(&NSString::from_str(place))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url));
    is_open.then_some(()).ok_or_else(|| {
        Fault::new(say!(
            "System Settings did not open. Open it yourself, then choose General and Storage."
        ))
    })
}

/// The text with the licences of everything in the app, which `bundle/notices.mjs` writes. macOS picks the app for it.
pub fn open_licences() -> Result<(), Fault> {
    let is_open = agent::resource("licences/THIRD-PARTY-NOTICES.txt").is_some_and(|text| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&text.to_string_lossy()));
        NSWorkspace::sharedWorkspace().openURL(&url)
    });
    is_open
        .then_some(())
        .ok_or_else(|| Fault::new(say!("The licences did not open. Try again.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread, time::Duration};

    #[test]
    fn it_runs_once_the_other_has_ended_and_is_no_child_of_ours() {
        let dir = tempfile::tempdir().unwrap();
        let trace = dir.path().join("a name with spaces");
        let mut first = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let traces = [trace.clone(), dir.path().join("another")];
        after(first.id(), Path::new("/usr/bin/touch"), &traces).unwrap();
        thread::sleep(Duration::from_millis(400));
        assert!(!trace.exists(), "it did not wait");
        first.kill().unwrap();
        first.wait().unwrap();
        for _ in 0..100 {
            if traces.iter().all(|t| t.exists()) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("it never ran");
    }
}
