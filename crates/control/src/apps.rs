//! Running and installed applications.

use crate::windows::{self, Listed};
use contract::{AppInfo, ControlError};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSFileManager, NSString};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub(crate) fn bundle_id(pid: i32) -> Option<String> {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?
            .bundleIdentifier()
            .map(|s| s.to_string())
    })
}

pub(crate) fn info(pid: i32) -> Option<AppInfo> {
    autoreleasepool(|_| {
        describe(&*NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?)
    })
}

/// An app on disk. `pid` is 0 when it is not running.
pub(crate) fn with_id(bundle_id: &str, path: &NSString) -> AppInfo {
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(
        &NSString::from_str(bundle_id),
    );
    AppInfo {
        bundle_id: bundle_id.to_owned(),
        name: shown_name(path),
        pid: running.iter().next().map_or(0, |a| a.processIdentifier()),
    }
}

fn shown_name(path: &NSString) -> String {
    let shown = NSFileManager::defaultManager()
        .displayNameAtPath(path)
        .to_string();
    shown.strip_suffix(".app").unwrap_or(&shown).to_owned()
}

fn describe(app: &NSRunningApplication) -> Option<AppInfo> {
    let bundle_id = app
        .bundleIdentifier()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let name = app
        .localizedName()
        .map(|s| s.to_string())
        .unwrap_or_else(|| bundle_id.clone());
    (!name.is_empty()).then(|| AppInfo {
        bundle_id,
        name,
        pid: app.processIdentifier(),
    })
}

/// The app the person is working in. AppKit keeps this current only while the main run loop
/// runs, which it does inside the app shell.
///
/// Our own panel does not count: with it in front, the answer is the app right behind it.
pub(crate) fn frontmost(own_pid: i32) -> Result<AppInfo, ControlError> {
    let front = autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|a| describe(&a))
    });
    front
        .filter(|a| a.pid != own_pid)
        .or_else(|| first_other_app(&windows::on_screen(), own_pid).and_then(info))
        .ok_or_else(|| ControlError::NotFound {
            what: "an app in front".into(),
        })
}

/// Whether macOS sends keys to this process now.
pub(crate) fn is_active(pid: i32) -> bool {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|a| a.processIdentifier() == pid)
    })
}

/// Owner of the frontmost ordinary window that is not ours. The list is ordered front to back.
fn first_other_app(windows: &[Listed], own_pid: i32) -> Option<i32> {
    windows
        .iter()
        .find(|w| w.layer == 0 && w.pid != own_pid)
        .map(|w| w.pid)
}

/// Every app in the usual folders, plus one folder level below for suites. `pid` is 0 for apps
/// that are not running.
pub(crate) fn installed() -> Vec<AppInfo> {
    let running: HashMap<String, i32> = autoreleasepool(|_| {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        apps.iter()
            .filter_map(|a| Some((a.bundleIdentifier()?.to_string(), a.processIdentifier())))
            .collect()
    });
    let mut found: Vec<AppInfo> = bundles()
        .iter()
        .filter_map(|p| autoreleasepool(|_| read_bundle(p, &running)))
        .collect();
    // A copy in /Applications sorts before the system one and is the one that opens.
    let mut seen = std::collections::HashSet::new();
    found.retain(|a| seen.insert(a.bundle_id.clone()));
    found.sort_by_cached_key(|a| a.name.to_lowercase());
    found
}

fn bundles() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    roots.extend(std::env::var_os("HOME").map(|h| Path::new(&h).join("Applications")));
    roots.extend(
        [
            "/System/Applications",
            "/System/Cryptexes/App/System/Applications",
        ]
        .map(PathBuf::from),
    );
    let mut apps = vec![];
    for root in roots {
        for entry in entries(&root) {
            if is_app(&entry) {
                apps.push(entry);
            } else if entry.is_dir() {
                apps.extend(entries(&entry).into_iter().filter(|p| is_app(p)));
            }
        }
    }
    apps.push("/System/Library/CoreServices/Finder.app".into());
    apps
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut paths: Vec<_> = read.flatten().map(|e| e.path()).collect();
    paths.sort();
    paths
}

fn is_app(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "app")
}

fn read_bundle(path: &Path, running: &HashMap<String, i32>) -> Option<AppInfo> {
    let ns_path = NSString::from_str(path.to_str()?);
    let bundle_id = NSBundle::bundleWithPath(&ns_path)?
        .bundleIdentifier()?
        .to_string();
    let name = shown_name(&ns_path);
    let pid = running.get(&bundle_id).copied().unwrap_or(0);
    Some(AppInfo {
        bundle_id,
        name,
        pid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Rect;

    #[test]
    fn our_own_panel_and_floating_windows_are_not_the_front_app() {
        let window = |pid, layer| Listed {
            id: 1,
            pid,
            layer,
            title: String::new(),
            frame: Rect::default(),
            alpha: 1.0,
        };
        assert_eq!(
            first_other_app(&[window(7, 25), window(9, 0), window(8, 0)], 9),
            Some(8)
        );
        assert_eq!(first_other_app(&[window(9, 0)], 9), None);
    }

    #[test]
    fn installed_apps_have_ids_and_appear_once() {
        let apps = installed();
        assert!(apps.iter().any(|a| a.bundle_id == "com.apple.finder"));
        assert!(
            apps.iter()
                .any(|a| a.bundle_id == "com.apple.TextEdit" && !a.name.ends_with(".app"))
        );
        let mut ids: Vec<_> = apps.iter().map(|a| &a.bundle_id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), apps.len());
    }
}
