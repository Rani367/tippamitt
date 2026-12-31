//! Which keys wake Tip. Turns `"ctrl+shift+space"` into something macOS can listen for, and into the symbols people know.

use crate::{clashes::Owner, types::Fault};
use contract::say;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

/// What Tip listens to unless the person picks something, the best first.
///
/// The first one can be pressed with one hand, held, and said in a sentence, works on every keyboard and before any
/// permission is given, and belongs to nobody. What spoke against the others:
///
/// | | |
/// |---|---|
/// | Option and Space | ChatGPT, Gemini, Alfred and Raycast. Types a space that does not break, which French needs |
/// | Option twice | Claude. Sticky Keys locks a key that is pressed twice. Only heard with a permission |
/// | Right Command twice | Type to Siri. Missing on small keyboards. The rest as above |
/// | Globe and Space | Dictation apps. Many keyboards have no Globe key, and macOS does not offer it for shortcuts |
/// | Control, Option and Space | VoiceOver presses buttons with it, and macOS changes the keyboard language |
pub const CANDIDATES: [&str; 4] = [
    "ctrl+shift+space",
    "opt+shift+space",
    "ctrl+shift+return",
    "opt+space",
];

/// The first choice until the end of 2026. Nobody keeps it, because VoiceOver needs it.
const FORMER: &str = "ctrl+opt+space";

/// What Tip should listen to from now on, if it cannot stay as it is. `is_lost`: he would not hear it. `is_shared`: another
/// app would act on it as well, which the person may want, but he does not choose it by himself.
pub fn instead_of(
    current: &str,
    is_lost: impl Fn(&Shortcut) -> bool,
    is_shared: impl Fn(&Shortcut) -> bool,
) -> Option<&'static str> {
    let mine = parse(current).ok();
    if mine.is_some_and(|keys| !is_former(&keys) && !is_lost(&keys)) {
        return None;
    }
    let is_free = |text: &&str| {
        parse(text).is_ok_and(|keys| Some(keys) != mine && !is_lost(&keys) && !is_shared(&keys))
    };
    CANDIDATES.into_iter().find(is_free)
}

fn is_former(keys: &Shortcut) -> bool {
    parse(FORMER).is_ok_and(|former| former == *keys)
}

/// For keys that the person has just pressed in Settings. Says who has them already.
pub fn refuse(keys: &Shortcut, owner: Option<Owner>) -> Result<(), Fault> {
    let keys_words = symbols(keys);
    let why = match owner {
        Some(Owner::Macos) => say!(
            "macOS already uses {keys}. Try another one.",
            keys = keys_words
        ),
        Some(Owner::Dictation) => {
            say!("Dictation on this Mac already uses Control twice. Try another one.")
        }
        _ if is_former(keys) || owner == Some(Owner::VoiceOver) => {
            say!("VoiceOver uses Control and Option for its own commands. Try something else.")
        }
        Some(Owner::App) => say!(
            "Another app already uses {keys}. Try another one.",
            keys = keys_words
        ),
        _ => return Ok(()),
    };
    Err(Fault::new(why))
}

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
        match (modifier, key_code(&part)) {
            (Some(m), _) => modifiers |= m,
            (None, _) if key.is_some() => {
                return Err(Fault::new(say!(
                    "A shortcut can only have one key besides Control, Option, Shift and Command."
                )));
            }
            (None, Some(code)) => key = Some(code),
            (None, None) => {
                return Err(Fault::new(say!(
                    "“{key}” can’t be part of a shortcut. Try a letter, a number or Space.",
                    key = part
                )));
            }
        }
    }
    let key = key.ok_or_else(|| Fault::new(say!("Add a key to the shortcut, such as Space.")))?;
    let function_key = name(key).is_some_and(|n| n.len() > 1 && n.starts_with('F'));
    if !function_key
        && !modifiers.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err(Fault::new(say!(
            "Add Control, Option or Command, so that normal typing doesn’t start Tip."
        )));
    }
    if key == Code::Space && modifiers == Modifiers::CONTROL {
        return Err(Fault::new(say!(
            "macOS changes the keyboard language with Control and Space. Try another one."
        )));
    }
    if key == Code::Space && modifiers == Modifiers::SUPER {
        return Err(Fault::new(say!(
            "macOS opens Spotlight with Command and Space. Try another one."
        )));
    }
    Ok(Shortcut::new(Some(modifiers), key))
}

/// The one that everybody has at first. Control twice does the same, is shorter, and is what people are told, see `taps`.
pub fn is_control_twice(keys: &Shortcut) -> bool {
    parse(CANDIDATES[0]).is_ok_and(|first| first == *keys)
}

/// In words, for a sentence: `Control twice`, or `Option Shift Space`.
pub fn spoken(text: &str) -> String {
    if parse(text).is_ok_and(|keys| is_control_twice(&keys)) {
        return say!("Control twice");
    }
    let word = |part: &str| match part.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" => "Control".to_owned(),
        "opt" | "option" | "alt" => "Option".to_owned(),
        "shift" => "Shift".to_owned(),
        "cmd" | "command" | "meta" | "super" => "Command".to_owned(),
        key => key_code(key)
            .and_then(name)
            .map_or_else(|| key.to_owned(), str::to_owned),
    };
    text.split('+').map(word).collect::<Vec<_>>().join(" ")
}

/// The way macOS writes it in menus: `⌥⇧Space`. Control twice is `⌃⌃`.
pub fn symbols(shortcut: &Shortcut) -> String {
    if is_control_twice(shortcut) {
        return "⌃⌃".into();
    }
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

/// What we call it, how it is printed, and its place on the keyboard for the web and for macOS.
#[rustfmt::skip]
const KEYS: &[(&str, &str, Code, u32)] = &[
    ("space", "Space", Code::Space, 0x31), ("return", "Return", Code::Enter, 0x24), ("tab", "Tab", Code::Tab, 0x30),
    ("a", "A", Code::KeyA, 0x00), ("b", "B", Code::KeyB, 0x0b), ("c", "C", Code::KeyC, 0x08), ("d", "D", Code::KeyD, 0x02), ("e", "E", Code::KeyE, 0x0e), ("f", "F", Code::KeyF, 0x03),
    ("g", "G", Code::KeyG, 0x05), ("h", "H", Code::KeyH, 0x04), ("i", "I", Code::KeyI, 0x22), ("j", "J", Code::KeyJ, 0x26), ("k", "K", Code::KeyK, 0x28), ("l", "L", Code::KeyL, 0x25),
    ("m", "M", Code::KeyM, 0x2e), ("n", "N", Code::KeyN, 0x2d), ("o", "O", Code::KeyO, 0x1f), ("p", "P", Code::KeyP, 0x23), ("q", "Q", Code::KeyQ, 0x0c), ("r", "R", Code::KeyR, 0x0f),
    ("s", "S", Code::KeyS, 0x01), ("t", "T", Code::KeyT, 0x11), ("u", "U", Code::KeyU, 0x20), ("v", "V", Code::KeyV, 0x09), ("w", "W", Code::KeyW, 0x0d), ("x", "X", Code::KeyX, 0x07),
    ("y", "Y", Code::KeyY, 0x10), ("z", "Z", Code::KeyZ, 0x06),
    ("0", "0", Code::Digit0, 0x1d), ("1", "1", Code::Digit1, 0x12), ("2", "2", Code::Digit2, 0x13), ("3", "3", Code::Digit3, 0x14), ("4", "4", Code::Digit4, 0x15),
    ("5", "5", Code::Digit5, 0x17), ("6", "6", Code::Digit6, 0x16), ("7", "7", Code::Digit7, 0x1a), ("8", "8", Code::Digit8, 0x1c), ("9", "9", Code::Digit9, 0x19),
    ("`", "`", Code::Backquote, 0x32), ("-", "-", Code::Minus, 0x1b), ("=", "=", Code::Equal, 0x18), ("[", "[", Code::BracketLeft, 0x21), ("]", "]", Code::BracketRight, 0x1e),
    (";", ";", Code::Semicolon, 0x29), ("'", "'", Code::Quote, 0x27), (",", ",", Code::Comma, 0x2b), (".", ".", Code::Period, 0x2f), ("/", "/", Code::Slash, 0x2c), ("\\", "\\", Code::Backslash, 0x2a),
    ("left", "←", Code::ArrowLeft, 0x7b), ("right", "→", Code::ArrowRight, 0x7c), ("up", "↑", Code::ArrowUp, 0x7e), ("down", "↓", Code::ArrowDown, 0x7d),
    ("f1", "F1", Code::F1, 0x7a), ("f2", "F2", Code::F2, 0x78), ("f3", "F3", Code::F3, 0x63), ("f4", "F4", Code::F4, 0x76), ("f5", "F5", Code::F5, 0x60), ("f6", "F6", Code::F6, 0x61),
    ("f7", "F7", Code::F7, 0x62), ("f8", "F8", Code::F8, 0x64), ("f9", "F9", Code::F9, 0x65), ("f10", "F10", Code::F10, 0x6d), ("f11", "F11", Code::F11, 0x67), ("f12", "F12", Code::F12, 0x6f),
    ("f13", "F13", Code::F13, 0x69), ("f14", "F14", Code::F14, 0x6b), ("f15", "F15", Code::F15, 0x71), ("f16", "F16", Code::F16, 0x6a), ("f17", "F17", Code::F17, 0x40), ("f18", "F18", Code::F18, 0x4f), ("f19", "F19", Code::F19, 0x50),
];

fn key_code(text: &str) -> Option<Code> {
    KEYS.iter()
        .find(|(id, ..)| *id == text)
        .map(|(_, _, code, _)| *code)
}

fn name(code: Code) -> Option<&'static str> {
    KEYS.iter()
        .find(|(_, _, c, _)| *c == code)
        .map(|(_, name, ..)| *name)
}

/// How macOS counts it.
pub fn key_number(code: Code) -> Option<u32> {
    KEYS.iter()
        .find(|(_, _, c, _)| *c == code)
        .map(|(.., number)| *number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_works_and_reads_well() {
        let text = crate::settings::Settings::default().shortcut;
        assert_eq!(symbols(&parse(&text).unwrap()), "⌃⌃");
        assert_eq!(spoken(&text), "Control twice");
        assert_eq!(spoken("Command+ return"), "Command Return");
    }

    const NOBODY: fn(&Shortcut) -> bool = |_| false;
    /// These, and nothing else.
    fn only(texts: &'static [&str]) -> impl Fn(&Shortcut) -> bool {
        move |keys| texts.iter().any(|t| parse(t).unwrap() == *keys)
    }

    #[test]
    fn the_former_default_moves_on_and_what_somebody_chose_stays() {
        for former in ["ctrl+opt+space", "Control+Option+Space"] {
            assert_eq!(instead_of(former, NOBODY, NOBODY), Some(CANDIDATES[0]));
        }
        for own in ["Command+Shift+J", "f5", "opt+space", "ctrl+opt+k"] {
            assert_eq!(instead_of(own, NOBODY, only(&["opt+space"])), None, "{own}");
        }
    }

    #[test]
    fn a_shortcut_that_is_taken_gives_way_to_the_next_best() {
        const FIRST: &str = CANDIDATES[0];
        assert_eq!(instead_of(FIRST, NOBODY, NOBODY), None);
        assert_eq!(
            instead_of(FIRST, only(&[FIRST]), NOBODY),
            Some(CANDIDATES[1])
        );
        let gemini = only(&["opt+shift+space", "opt+space"]);
        assert_eq!(
            instead_of(FIRST, only(&[FIRST]), gemini),
            Some(CANDIDATES[2])
        );
        assert_eq!(instead_of("cmd+j", only(&["cmd+j"]), NOBODY), Some(FIRST));
        // Nothing is better than what there is.
        assert_eq!(instead_of(FIRST, |_| true, NOBODY), None);
        assert_eq!(instead_of("what?", NOBODY, NOBODY), Some(FIRST));
    }

    #[test]
    fn whoever_picks_one_that_is_taken_hears_who_has_it() {
        let says = |text: &str, owner| refuse(&parse(text).unwrap(), owner).unwrap_err().0;
        assert!(says("cmd+opt+space", Some(Owner::Macos)).contains("macOS already uses ⌥⌘Space"));
        assert!(says("cmd+j", Some(Owner::App)).contains("Another app"));
        assert_eq!(
            says(CANDIDATES[0], Some(Owner::Dictation)),
            "Dictation on this Mac already uses Control twice. Try another one."
        );
        assert!(says("ctrl+opt+j", Some(Owner::VoiceOver)).contains("VoiceOver"));
        assert!(says(FORMER, None).contains("VoiceOver"));
        assert!(refuse(&parse("ctrl+opt+j").unwrap(), None).is_ok());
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
            ("", "can’t"),
            ("ctrl+a+b", "one key"),
            ("ctrl+esc", "can’t"),
        ] {
            let fault = parse(text).unwrap_err().0;
            assert!(fault.contains(says), "{text}: {fault}");
        }
    }
}
