//! Parsing shortcuts such as `cmd+shift+s`.

use super::KeyMap;
use contract::ControlError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    pub cmd: bool,
    pub shift: bool,
    pub opt: bool,
    pub ctrl: bool,
    /// The key with the globe, also called fn.
    pub globe: bool,
}

/// Virtual key codes that are the same on every layout.
pub(crate) mod codes {
    pub const RETURN: u16 = 36;
    pub const TAB: u16 = 48;
    pub const SPACE: u16 = 49;
    pub const ESCAPE: u16 = 53;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// Same position on every keyboard.
    Fixed(u16),
    /// Depends on the active layout.
    Char(char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Chord {
    pub mods: Mods,
    pub key: Key,
}

impl Chord {
    pub fn parse(keys: &str) -> Result<Self, ControlError> {
        let bad = || ControlError::Failed {
            message: format!("{keys:?} is not a shortcut I know"),
        };
        let lower = keys.trim().to_lowercase();
        let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
        let key = parts.pop().and_then(named).ok_or_else(bad)?;
        let mut mods = Mods::default();
        for part in parts {
            let slot = match part {
                "cmd" | "command" => &mut mods.cmd,
                "shift" => &mut mods.shift,
                "opt" | "option" | "alt" => &mut mods.opt,
                "ctrl" | "control" => &mut mods.ctrl,
                "fn" | "globe" => &mut mods.globe,
                _ => return Err(bad()),
            };
            *slot = true;
        }
        let key = match key {
            Key::Fixed(code) if mods.globe => Key::Fixed(with_globe(code)),
            key => key,
        };
        Ok(Self { mods, key })
    }

    /// Key code on the active layout. Shift is added when the layout needs it for the character.
    pub fn resolve(self, map: &KeyMap) -> Result<(u16, Mods), ControlError> {
        match self.key {
            Key::Fixed(code) => Ok((code, self.mods)),
            Key::Char(c) => map
                .find(c, self.mods.cmd)
                .map(|(code, shift)| {
                    (
                        code,
                        Mods {
                            shift: self.mods.shift || shift,
                            ..self.mods
                        },
                    )
                })
                .ok_or_else(|| ControlError::NotFound {
                    what: format!("the {c} key on this keyboard layout"),
                }),
        }
    }

    /// Shortcuts macOS handles itself. An app never sees them, so posting to one does nothing.
    pub fn is_system_wide(self) -> bool {
        let Mods {
            cmd, ctrl, globe, ..
        } = self.mods;
        match self.key {
            // Fill, centre and halves of the screen, whatever the menus are called.
            _ if globe && ctrl => true,
            Key::Fixed(codes::TAB) => cmd,
            Key::Fixed(codes::SPACE) => cmd || ctrl,
            // Mission Control and Spaces.
            Key::Fixed(123..=126) => ctrl,
            Key::Char('3'..='5') => cmd && self.mods.shift,
            Key::Char('q') => cmd && ctrl,
            Key::Char('`') => cmd,
            _ => false,
        }
    }
}

/// What a keyboard sends for a key together with fn. It has no arrows of its own then, so that `fn+ctrl+left` is told
/// from `ctrl+left`, which goes to another desktop.
fn with_globe(code: u16) -> u16 {
    match code {
        123 => 115,
        124 => 119,
        125 => 121,
        126 => 116,
        51 => 117,
        other => other,
    }
}

fn named(name: &str) -> Option<Key> {
    let fixed = match name {
        "return" | "enter" => codes::RETURN,
        "tab" => codes::TAB,
        "space" => codes::SPACE,
        "escape" | "esc" => codes::ESCAPE,
        "delete" | "backspace" => 51,
        "forward_delete" | "forwarddelete" | "del" => 117,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        "home" => 115,
        "end" => 119,
        "page_up" | "pageup" => 116,
        "page_down" | "pagedown" => 121,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        "f12" => 111,
        _ => return character(name).map(Key::Char),
    };
    Some(Key::Fixed(fixed))
}

fn character(name: &str) -> Option<char> {
    Some(match name {
        "comma" => ',',
        "period" | "dot" => '.',
        "slash" => '/',
        "backslash" => '\\',
        "minus" | "hyphen" => '-',
        "equal" | "equals" => '=',
        "plus" => '+',
        "semicolon" => ';',
        "quote" => '\'',
        "grave" | "backtick" => '`',
        "left_bracket" => '[',
        "right_bracket" => ']',
        "question" => '?',
        _ => {
            let mut chars = name.chars();
            return chars
                .next()
                .filter(|c| chars.next().is_none() && !c.is_whitespace() && !c.is_control());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_the_schema_allows() {
        let chord = Chord::parse("cmd+shift+s").unwrap();
        assert_eq!(
            chord,
            Chord {
                mods: Mods {
                    cmd: true,
                    shift: true,
                    ..Mods::default()
                },
                key: Key::Char('s')
            }
        );
        assert_eq!(
            Chord::parse("return").unwrap().key,
            Key::Fixed(codes::RETURN)
        );
        assert_eq!(Chord::parse("ctrl+opt+f5").unwrap().key, Key::Fixed(96));
        assert_eq!(Chord::parse("cmd+comma").unwrap().key, Key::Char(','));
        assert_eq!(
            Chord::parse("Option+Left").unwrap(),
            Chord {
                mods: Mods {
                    opt: true,
                    ..Mods::default()
                },
                key: Key::Fixed(123)
            }
        );
    }

    #[test]
    fn fn_changes_the_key_as_a_keyboard_does() {
        let left = Chord::parse("fn+ctrl+left").unwrap();
        assert_eq!(left.key, Key::Fixed(115));
        assert!(left.mods.globe && left.mods.ctrl);
        assert_ne!(left.key, Chord::parse("ctrl+left").unwrap().key);
        let fill = Chord::parse("globe+ctrl+f").unwrap();
        assert_eq!(fill.key, Key::Char('f'));
        assert!(left.is_system_wide() && fill.is_system_wide());
        assert!(!Chord::parse("ctrl+f").unwrap().is_system_wide());
        assert!(!Chord::parse("fn+left").unwrap().is_system_wide());
    }

    #[test]
    fn rejects_guesses() {
        for bad in [
            "",
            "cmd+",
            "cmd",
            "hyper+a",
            "cmd+shift",
            "s+cmd",
            "cmd+foo",
            "cmd++",
        ] {
            assert!(Chord::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn knows_which_shortcuts_never_reach_an_app() {
        for keys in [
            "cmd+tab",
            "cmd+space",
            "ctrl+left",
            "cmd+shift+4",
            "cmd+shift+tab",
        ] {
            assert!(Chord::parse(keys).unwrap().is_system_wide(), "{keys}");
        }
        for keys in [
            "cmd+s", "tab", "space", "left", "cmd+left", "cmd+4", "ctrl+tab",
        ] {
            assert!(!Chord::parse(keys).unwrap().is_system_wide(), "{keys}");
        }
    }

    #[test]
    fn shortcuts_follow_the_layout_and_not_us_positions() {
        // AZERTY: A is where a US keyboard has Q (12), and digits need Shift.
        let azerty = KeyMap::from_layers(&[('a', 12), ('&', 18)], &[('1', 18)], &[('a', 12)]);
        let (code, mods) = Chord::parse("cmd+a").unwrap().resolve(&azerty).unwrap();
        assert_eq!((code, mods.shift), (12, false));
        let (code, mods) = Chord::parse("cmd+1").unwrap().resolve(&azerty).unwrap();
        assert_eq!((code, mods.shift), (18, true));
        assert!(
            Chord::parse("cmd+z").unwrap().resolve(&azerty).is_err(),
            "never guess a key"
        );
    }
}
