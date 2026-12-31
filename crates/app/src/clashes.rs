//! Who else on this Mac uses a shortcut. macOS tells of its own and of those that an app keeps to itself. About the rest
//! it says nothing, so the widespread apps are known here by name.

use crate::shortcut::{is_control_twice, key_number};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string,
};
use std::ffi::c_void;
use tauri_plugin_global_shortcut::{Modifiers, Shortcut};

/// Apps that come with this shortcut, by bundle id.
const WIDESPREAD: &[(&str, &[&str])] = &[
    (
        "opt+space",
        &[
            "com.openai.chat",
            "com.google.GeminiMacOS",
            "com.runningwithcrayons.Alfred",
            "com.raycast.macos",
        ],
    ),
    ("opt+shift+space", &["com.google.GeminiMacOS"]),
    ("cmd+shift+space", &["com.1password.1password"]),
];

const COMMAND: u32 = 0x100;
const SHIFT: u32 = 0x200;
const OPTION: u32 = 0x800;
const CONTROL: u32 = 0x1000;
/// Globe. macOS also sets it for arrows and function keys, where it says nothing.
const GLOBE: u32 = 0x2_0000;
const EXCLUSIVE: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn CopySymbolicHotKeys(out: *mut *mut NSArray<NSDictionary<NSString, NSNumber>>) -> i32;
    fn GetApplicationEventTarget() -> *mut c_void;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: HotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
}

/// Whoever has it, Tip never hears of a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Macos,
    /// It listens to Control twice, and so would Tip.
    Dictation,
    /// It reads the screen aloud, and Control with Option is the beginning of all its commands.
    VoiceOver,
    App,
}

/// Who keeps these keys from everybody else.
pub fn owner(keys: &Shortcut, main: MainThreadMarker) -> Option<Owner> {
    if is_control_twice(keys) && dictation_has_control_twice() {
        return Some(Owner::Dictation);
    }
    let (key, held) = (key_number(keys.key)?, mask(keys.mods));
    if macos_uses().contains(&(key, held)) {
        Some(Owner::Macos)
    } else if held & (CONTROL | OPTION) == CONTROL | OPTION && is_read_aloud() {
        Some(Owner::VoiceOver)
    } else if !is_free(key, held, main) {
        Some(Owner::App)
    } else {
        None
    }
}

/// An app on this Mac comes with this shortcut. Both would hear it.
pub fn is_shared(keys: &Shortcut) -> bool {
    let apps = WIDESPREAD
        .iter()
        .filter(|(text, _)| crate::shortcut::parse(text).is_ok_and(|k| k == *keys))
        .flat_map(|(_, apps)| *apps);
    let workspace = NSWorkspace::sharedWorkspace();
    apps.copied().any(|id| {
        workspace
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(id))
            .is_some()
    })
}

/// Dictation can be set to "Press Control Key Twice". macOS keeps that as shortcut 164, with the modifier alone.
fn dictation_has_control_twice() -> bool {
    const CONTROL_ALONE: i64 = 1 << 18;
    let read = || {
        let all = NSUserDefaults::standardUserDefaults()
            .persistentDomainForName(ns_string!("com.apple.symbolichotkeys"))?
            .objectForKey(ns_string!("AppleSymbolicHotKeys"))?;
        let one = inside(&all, "164")?;
        let is_on = inside(&one, "enabled")?.downcast::<NSNumber>().ok()?;
        let value = inside(&one, "value")?;
        let kind = inside(&value, "type")?.downcast::<NSString>().ok()?;
        let keys = inside(&value, "parameters")?.downcast::<NSArray>().ok()?;
        let first = keys.firstObject()?.downcast::<NSNumber>().ok()?;
        Some(is_on.boolValue() && kind.to_string() == "modifier" && first.as_i64() == CONTROL_ALONE)
    };
    read().unwrap_or(false)
}

fn inside(dictionary: &AnyObject, name: &str) -> Option<Retained<AnyObject>> {
    dictionary
        .downcast_ref::<NSDictionary>()?
        .objectForKey(&NSString::from_str(name))
}

fn is_read_aloud() -> bool {
    NSWorkspace::sharedWorkspace().isVoiceOverEnabled()
}

fn mask(held: Modifiers) -> u32 {
    [
        (Modifiers::SUPER, COMMAND),
        (Modifiers::SHIFT, SHIFT),
        (Modifiers::ALT, OPTION),
        (Modifiers::CONTROL, CONTROL),
    ]
    .iter()
    .filter(|(modifier, _)| held.contains(*modifier))
    .map(|(_, bit)| bit)
    .sum()
}

/// Every shortcut of macOS that is switched on, as key and modifiers.
fn macos_uses() -> Vec<(u32, u32)> {
    let mut all = std::ptr::null_mut();
    // SAFETY: the function writes one retained array of dictionaries, or leaves the null in place. The switch is a
    // boolean, which is a number.
    let all = unsafe {
        let result = CopySymbolicHotKeys(&raw mut all);
        Retained::from_raw(all).filter(|_| result == 0)
    };
    all.iter()
        .flat_map(|all| all.iter())
        .filter_map(|one| {
            let number = |name| Some(one.objectForKey(name)?.unsignedIntValue());
            let (key, held) = (
                number(ns_string!("kHISymbolicHotKeyCode"))?,
                number(ns_string!("kHISymbolicHotKeyModifiers"))?,
            );
            let is_on = number(ns_string!("kHISymbolicHotKeyEnabled"))? != 0;
            let with_globe = held & GLOBE != 0 && key < FIRST_SPECIAL;
            (is_on && !with_globe).then_some((key, held & !GLOBE))
        })
        .collect()
}

/// Arrows and most function keys come after all letters.
const FIRST_SPECIAL: u32 = 0x40;

/// No other app has these keys for itself alone. Takes them for a moment and gives them back.
fn is_free(key: u32, held: u32, _: MainThreadMarker) -> bool {
    let id = HotKeyId {
        signature: u32::from_be_bytes(*b"Tipp"),
        id: 1,
    };
    let mut taken = std::ptr::null_mut();
    // SAFETY: called on the main thread, and whatever was registered is given back at once.
    unsafe {
        let target = GetApplicationEventTarget();
        let result = RegisterEventHotKey(key, held, id, target, EXCLUSIVE, &raw mut taken);
        if result != 0 {
            return false;
        }
        UnregisterEventHotKey(taken);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcut::parse;

    #[test]
    fn macos_tells_of_its_own_shortcuts() {
        let uses = macos_uses();
        assert!(uses.len() > 20, "{uses:?}");
        // Force Quit cannot be switched off.
        assert!(uses.contains(&(0x35, OPTION | COMMAND)), "{uses:?}");
    }

    #[test]
    fn modifiers_are_told_the_way_macos_does() {
        let of = |text| mask(parse(text).unwrap().mods);
        assert_eq!(of("ctrl+shift+space"), CONTROL | SHIFT);
        assert_eq!(of("cmd+opt+k"), COMMAND | OPTION);
        assert_eq!(of("f5"), 0);
    }

    #[test]
    fn the_known_shortcuts_can_be_read_and_the_first_choice_is_none_of_them() {
        let first = parse(crate::shortcut::CANDIDATES[0]).unwrap();
        for (text, apps) in WIDESPREAD {
            assert_ne!(parse(text).unwrap(), first);
            assert!(!apps.is_empty());
        }
        assert!(!is_shared(&first));
    }
}
