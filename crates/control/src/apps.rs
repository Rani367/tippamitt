//! Running and installed applications.

use crate::text;
use crate::windows::{self, Listed};
use contract::{AppInfo, ControlError};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSFileManager, NSLocale, NSString, NSURL};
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
    let running = running();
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

fn running() -> HashMap<String, i32> {
    autoreleasepool(|_| {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        apps.iter()
            .filter_map(|a| Some((a.bundleIdentifier()?.to_string(), a.processIdentifier())))
            .collect()
    })
}

/// The same apps once more, under the names that they have in the person's other languages. Reads a small file or two for
/// each app, so call it once and off the main thread.
pub(crate) fn other_names() -> Vec<AppInfo> {
    let mut languages: Vec<String> = NSLocale::preferredLanguages()
        .iter()
        .map(|l| l.to_string())
        .collect();
    // Commands in English work on every Mac, and so should the names that go with them.
    if !languages.iter().any(|l| primary(l) == "en") {
        languages.push("en".into());
    }
    names_in(&languages)
}

fn names_in(languages: &[String]) -> Vec<AppInfo> {
    let running = running();
    let mut seen = std::collections::HashSet::new();
    let mut found = vec![];
    for path in bundles() {
        let Some(app) = autoreleasepool(|_| read_bundle(&path, &running)) else {
            continue;
        };
        // Only the copy that opens, as in `installed`.
        if !seen.insert(app.bundle_id.clone()) {
            continue;
        }
        let mut names = vec![app.name.clone()];
        for name in autoreleasepool(|_| translated(&path, languages)) {
            if !names.contains(&name) {
                names.push(name.clone());
                found.push(AppInfo {
                    name,
                    ..app.clone()
                });
            }
        }
    }
    found
}

/// The language without its region: `he` for `he-IL`.
fn primary(language: &str) -> &str {
    language.split(['-', '_']).next().unwrap_or_default()
}

/// What the app calls itself in each of these languages, if it says so.
fn translated(app: &Path, languages: &[String]) -> Vec<String> {
    let resources = app.join("Contents/Resources");
    // Apple's own apps keep all languages in one file, and most others have a folder for each.
    let table = dictionary(&resources.join("InfoPlist.loctable"));
    let known: Vec<String> = match &table {
        Some(all) => all.allKeys().iter().map(|k| k.to_string()).collect(),
        None => entries(&resources)
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "lproj"))
            .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
            .collect(),
    };
    let name = |language: &String| {
        let best = nearest(&known, language)?;
        let strings = match &table {
            Some(all) => strings(all.objectForKey(&NSString::from_str(&best))?)?,
            None => dictionary(&resources.join(format!("{best}.lproj/InfoPlist.strings")))?,
        };
        ["CFBundleDisplayName", "CFBundleName"]
            .iter()
            .find_map(|key| {
                let name = strings.objectForKey(&NSString::from_str(key))?;
                let name = tidy(&name.downcast::<NSString>().ok()?.to_string());
                (!name.is_empty()).then_some(name)
            })
    };
    languages.iter().filter_map(name).collect()
}

/// The one of `known` that macOS would choose for this language. It chooses another language if it has to, and we do not.
fn nearest(known: &[String], language: &str) -> Option<String> {
    let known: Vec<_> = known.iter().map(|k| NSString::from_str(k)).collect();
    let best = NSBundle::preferredLocalizationsFromArray_forPreferences(
        &NSArray::from_retained_slice(&known),
        Some(&NSArray::from_retained_slice(&[NSString::from_str(
            language,
        )])),
    );
    let best = best.firstObject()?.to_string();
    (primary(&best) == primary(language)).then_some(best)
}

type Strings = NSDictionary<NSString, AnyObject>;

fn dictionary(path: &Path) -> Option<Retained<Strings>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    // SAFETY: every key of a property list is a string, and nothing is assumed about the values.
    unsafe { NSDictionary::dictionaryWithContentsOfURL_error(&url) }.ok()
}

fn strings(value: Retained<AnyObject>) -> Option<Retained<Strings>> {
    let any = value.downcast::<NSDictionary>().ok()?;
    // SAFETY: as above. It is a part of a property list.
    Some(unsafe { Retained::cast_unchecked(any) })
}

/// Without the marks that only tell where a long name may be broken.
fn tidy(name: &str) -> String {
    text::line(&name.replace('\u{AD}', ""), text::MAX_NAME)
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
    fn apples_apps_are_known_by_their_names_in_other_languages() {
        let languages =
            ["he-IL", "de-AT", "ja-JP", "zh-Hans-CN", "pt-BR", "en-IL"].map(String::from);
        let all = names_in(&languages);
        let has = |id: &str, name: &str| all.iter().any(|a| a.bundle_id == id && a.name == name);
        for (id, name) in [
            ("com.apple.Notes", "פתקים"),
            ("com.apple.Notes", "Notizen"),
            ("com.apple.Notes", "メモ"),
            ("com.apple.Notes", "备忘录"),
            ("com.apple.Notes", "Notas"),
            ("com.apple.iCal", "לוח שנה"),
            ("com.apple.systempreferences", "Systemeinstellungen"),
        ] {
            assert!(has(id, name), "{id}: {name}");
        }
        assert!(all.iter().all(|a| !a.name.contains(['\u{AD}', '\u{A0}'])));
        let shown = installed();
        let again = |a: &AppInfo| {
            shown
                .iter()
                .any(|s| s.bundle_id == a.bundle_id && s.name == a.name)
        };
        assert!(!all.iter().any(again), "only names that are new");
    }

    #[test]
    fn a_language_that_an_app_does_not_have_gives_no_name() {
        let known = ["en", "de", "zh_CN", "es_419"].map(String::from);
        assert_eq!(nearest(&known, "de-CH").as_deref(), Some("de"));
        assert_eq!(nearest(&known, "zh-Hans-SG").as_deref(), Some("zh_CN"));
        assert_eq!(nearest(&known, "es-MX").as_deref(), Some("es_419"));
        assert_eq!(nearest(&known, "he-IL"), None);
        assert_eq!(nearest(&[], "he-IL"), None);
        assert_eq!(tidy("System\u{AD}einstellungen"), "Systemeinstellungen");
        assert_eq!(tidy("לוח\u{A0}שנה"), "לוח שנה");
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
