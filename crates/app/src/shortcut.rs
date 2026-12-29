//! Turns `"ctrl+opt+space"` into something macOS can listen for, and into the symbols people know.

use crate::types::Fault;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

pub fn parse(text: &str) -> Result<Shortcut, Fault> {
    let mut modifiers = Modifiers::empty();
    let mut key = None;
    for part in text.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        let modifier = match part.as_str() {
            "ctrl" | "control" => Some(Modifiers::CONTROL),
            "opt" | "option" | "alt" => Some(Modifiers::ALT),
            "shift" => Some(Modifiers::SHIFT),
            "cmd" | "command" | "meta" | "super" => Some(Modifiers::SUPER),
            _ => None,
        };
        match modifier {
            Some(m) => modifiers |= m,
            None if key.is_some() => return Err(Fault::new("A shortcut can only have one key besides Control, Option, Shift and Command.")),
            None => key = Some(key_code(&part).ok_or_else(|| Fault::new(format!("“{part}” cannot be used in a shortcut. Try a letter, a number, Space or a function key.")))?),
        }
    }
    let key = key.ok_or_else(|| Fault::new("Add a key to the shortcut, such as Space."))?;
    let function_key = name(key).is_some_and(|n| n.len() > 1 && n.starts_with('F'));
    if !function_key
        && !modifiers.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err(Fault::new(
            "Add Control, Option or Command, so that the shortcut does not get in the way of typing.",
        ));
    }
    if key == Code::Space && modifiers == Modifiers::CONTROL {
        return Err(Fault::new(
            "macOS uses Control and Space to switch the keyboard language. Add Option, or choose another key.",
        ));
    }
    if key == Code::Space && modifiers == Modifiers::SUPER {
        return Err(Fault::new(
            "macOS uses Command and Space for Spotlight. Choose another key.",
        ));
    }
    Ok(Shortcut::new(Some(modifiers), key))
}

/// The way macOS writes it in menus: `⌃⌥Space`.
pub fn symbols(shortcut: &Shortcut) -> String {
    let mut out = String::new();
    for (modifier, symbol) in [
        (Modifiers::CONTROL, '⌃'),
        (Modifiers::ALT, '⌥'),
        (Modifiers::SHIFT, '⇧'),
        (Modifiers::SUPER, '⌘'),
    ] {
        if shortcut.mods.contains(modifier) {
            out.push(symbol);
        }
    }
    out + name(shortcut.key).unwrap_or("?")
}

#[rustfmt::skip]
const KEYS: &[(&str, &str, Code)] = &[
    ("space", "Space", Code::Space), ("return", "Return", Code::Enter), ("tab", "Tab", Code::Tab),
    ("a", "A", Code::KeyA), ("b", "B", Code::KeyB), ("c", "C", Code::KeyC), ("d", "D", Code::KeyD), ("e", "E", Code::KeyE), ("f", "F", Code::KeyF),
    ("g", "G", Code::KeyG), ("h", "H", Code::KeyH), ("i", "I", Code::KeyI), ("j", "J", Code::KeyJ), ("k", "K", Code::KeyK), ("l", "L", Code::KeyL),
    ("m", "M", Code::KeyM), ("n", "N", Code::KeyN), ("o", "O", Code::KeyO), ("p", "P", Code::KeyP), ("q", "Q", Code::KeyQ), ("r", "R", Code::KeyR),
    ("s", "S", Code::KeyS), ("t", "T", Code::KeyT), ("u", "U", Code::KeyU), ("v", "V", Code::KeyV), ("w", "W", Code::KeyW), ("x", "X", Code::KeyX),
    ("y", "Y", Code::KeyY), ("z", "Z", Code::KeyZ),
    ("0", "0", Code::Digit0), ("1", "1", Code::Digit1), ("2", "2", Code::Digit2), ("3", "3", Code::Digit3), ("4", "4", Code::Digit4),
    ("5", "5", Code::Digit5), ("6", "6", Code::Digit6), ("7", "7", Code::Digit7), ("8", "8", Code::Digit8), ("9", "9", Code::Digit9),
    ("`", "`", Code::Backquote), ("-", "-", Code::Minus), ("=", "=", Code::Equal), ("[", "[", Code::BracketLeft), ("]", "]", Code::BracketRight),
    (";", ";", Code::Semicolon), ("'", "'", Code::Quote), (",", ",", Code::Comma), (".", ".", Code::Period), ("/", "/", Code::Slash), ("\\", "\\", Code::Backslash),
    ("left", "←", Code::ArrowLeft), ("right", "→", Code::ArrowRight), ("up", "↑", Code::ArrowUp), ("down", "↓", Code::ArrowDown),
    ("f1", "F1", Code::F1), ("f2", "F2", Code::F2), ("f3", "F3", Code::F3), ("f4", "F4", Code::F4), ("f5", "F5", Code::F5), ("f6", "F6", Code::F6),
    ("f7", "F7", Code::F7), ("f8", "F8", Code::F8), ("f9", "F9", Code::F9), ("f10", "F10", Code::F10), ("f11", "F11", Code::F11), ("f12", "F12", Code::F12),
    ("f13", "F13", Code::F13), ("f14", "F14", Code::F14), ("f15", "F15", Code::F15), ("f16", "F16", Code::F16), ("f17", "F17", Code::F17), ("f18", "F18", Code::F18), ("f19", "F19", Code::F19),
];

fn key_code(text: &str) -> Option<Code> {
    KEYS.iter()
        .find(|(id, ..)| *id == text)
        .map(|(.., code)| *code)
}

fn name(code: Code) -> Option<&'static str> {
    KEYS.iter()
        .find(|(.., c)| *c == code)
        .map(|(_, name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_works_and_reads_well() {
        let shortcut = parse(&crate::settings::Settings::default().shortcut).unwrap();
        assert_eq!(symbols(&shortcut), "⌃⌥Space");
    }

    #[test]
    fn spelling_and_order_do_not_matter() {
        assert_eq!(
            parse("Option + CONTROL+space").unwrap(),
            parse("ctrl+alt+space").unwrap()
        );
        assert_eq!(symbols(&parse("cmd+shift+j").unwrap()), "⇧⌘J");
        assert_eq!(symbols(&parse("f13").unwrap()), "F13");
    }

    #[test]
    fn shortcuts_that_would_hurt_are_refused_with_a_reason() {
        for (text, says) in [
            ("ctrl+space", "keyboard language"),
            ("cmd+space", "Spotlight"),
            ("space", "typing"),
            ("shift+a", "typing"),
            ("f", "typing"),
            ("ctrl+opt", "Add a key"),
            ("", "cannot"),
            ("ctrl+a+b", "one key"),
            ("ctrl+esc", "cannot"),
        ] {
            let fault = parse(text).unwrap_err().0;
            assert!(fault.contains(says), "{text}: {fault}");
        }
    }
}
