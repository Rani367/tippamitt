//! Which key types which character on the active keyboard layout.
//!
//! Reading the layout with `UCKeyTranslate` for each modifier state follows cua-driver's
//! `platform-macos` crate (MIT, Copyright (c) 2026 Cua AI, Inc., github.com/trycua/cua).

use objc2::MainThreadMarker;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use std::{collections::HashMap, ptr::NonNull};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct KeyMap {
    plain: HashMap<char, u16>,
    shifted: HashMap<char, u16>,
    /// Some layouts switch while Command is down, for example Dvorak-QWERTY and Hebrew.
    command: HashMap<char, u16>,
}

/// Keys that type characters. Higher codes are the keypad and function keys.
const TYPING_KEYS: std::ops::RangeInclusive<u16> = 0..=50;

// `EventModifiers >> 8`, as `UCKeyTranslate` expects.
const NO_MODIFIERS: u32 = 0;
const COMMAND: u32 = 0x01;
const SHIFT: u32 = 0x02;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: NonNull<CFType>, key: &CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        capacity: usize,
        length: *mut usize,
        out: *mut u16,
    ) -> i32;
}

impl KeyMap {
    /// Text Input Sources aborts the process when called off the main thread, hence the marker.
    pub fn read(_: MainThreadMarker) -> Self {
        // SAFETY: on the main thread. Both functions return a +1 reference or null.
        let (current, ascii) = unsafe {
            (
                TISCopyCurrentKeyboardLayoutInputSource(),
                TISCopyCurrentASCIICapableKeyboardLayoutInputSource(),
            )
        };
        // SAFETY: as above, each reference is owned exactly once.
        let [current, ascii] =
            [current, ascii].map(|s| s.map(|s| unsafe { CFRetained::from_raw(s) }));
        let mut map = current.map(|s| Self::from_source(&s)).unwrap_or_default();
        // A layout without Latin letters still has to find the S in cmd+s.
        let fallback = ascii.map(|s| Self::from_source(&s)).unwrap_or_default();
        for (own, other) in [
            (&mut map.plain, fallback.plain),
            (&mut map.shifted, fallback.shifted),
            (&mut map.command, fallback.command),
        ] {
            for (c, code) in other {
                own.entry(c).or_insert(code);
            }
        }
        map
    }

    fn from_source(source: &CFRetained<CFType>) -> Self {
        // SAFETY: `source` is alive, and the property is a CFData or null that it owns.
        let data = unsafe {
            TISGetInputSourceProperty(CFRetained::as_ptr(source), kTISPropertyUnicodeKeyLayoutData)
                .as_ref()
        };
        let Some(data) = data else {
            return Self::default();
        };
        let layer = |modifiers| {
            TYPING_KEYS
                .rev()
                .filter_map(|key| Some((translate(data, key, modifiers)?, key)))
                .collect()
        };
        Self {
            plain: layer(NO_MODIFIERS),
            shifted: layer(SHIFT),
            command: layer(COMMAND),
        }
    }

    /// Key code, and whether Shift is needed to type `c`.
    pub fn find(&self, c: char, with_command: bool) -> Option<(u16, bool)> {
        let first = if with_command {
            &self.command
        } else {
            &self.plain
        };
        first
            .get(&c)
            .or_else(|| self.plain.get(&c))
            .map(|k| (*k, false))
            .or_else(|| self.shifted.get(&c).map(|k| (*k, true)))
    }

    #[cfg(test)]
    pub fn from_layers(
        plain: &[(char, u16)],
        shifted: &[(char, u16)],
        command: &[(char, u16)],
    ) -> Self {
        let map = |l: &[(char, u16)]| l.iter().copied().collect();
        Self {
            plain: map(plain),
            shifted: map(shifted),
            command: map(command),
        }
    }
}

fn translate(layout: &CFData, key: u16, modifiers: u32) -> Option<char> {
    const DISPLAY: u16 = 3;
    const NO_DEAD_KEYS: u32 = 1;
    let (mut dead, mut length, mut out) = (0u32, 0usize, [0u16; 4]);
    // SAFETY: `layout` holds a `UCKeyboardLayout` and outlives the call. The out pointers are valid
    // and `out` has the capacity that is passed.
    let status = unsafe {
        UCKeyTranslate(
            layout.byte_ptr(),
            key,
            DISPLAY,
            modifiers,
            LMGetKbdType().into(),
            NO_DEAD_KEYS,
            &mut dead,
            out.len(),
            &mut length,
            out.as_mut_ptr(),
        )
    };
    let mut typed = char::decode_utf16(out[..length.min(4)].iter().copied());
    match (status, typed.next(), typed.next()) {
        (0, Some(Ok(c)), None) if !c.is_control() => Some(c),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_layer_wins_only_with_command() {
        let dvorak_qwerty = KeyMap::from_layers(&[('s', 41)], &[], &[('s', 1)]);
        assert_eq!(dvorak_qwerty.find('s', true), Some((1, false)));
        assert_eq!(dvorak_qwerty.find('s', false), Some((41, false)));
    }
}
