//! Somebody who wants to do it with their own hands. They read what the companion says, look at what is marked, and do
//! just that. Nothing here goes through Tip, so the list of his inputs holds only what he did himself.

use crate::sim::{Shown, Sim, Thing, Touch, app::Press};
use contract::{Anchor, MediaAction};

/// How well they follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Learner {
    /// Does each step as it is shown.
    Willing,
    /// Presses something of this name first, and then does as shown.
    Strays(&'static str),
    /// After this many steps they would rather have it done.
    TiresAfter(u32),
}

/// What a line asks for. Menus and drags are told by the drawing.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Press(Press),
    Type { words: String, replaces: bool },
    Keys(String),
    Media(MediaAction),
    Select,
    Slide(u8),
}

/// Between the first and the last quotation mark.
fn quoted(line: &str) -> Option<String> {
    let (_, rest) = line.split_once('“')?;
    let (inner, _) = rest.rsplit_once('”')?;
    Some(inner.into())
}

fn read(line: &str) -> Option<Told> {
    let begins = |words: &[&str]| words.iter().any(|w| line.starts_with(w));
    if let Some(keys) = line.strip_prefix("Press ") {
        return media(keys)
            .map(Told::Media)
            .or(Some(Told::Keys(shortcut(keys)?)));
    }
    if begins(&["Type ", "Replace "]) {
        return Some(Told::Type {
            words: quoted(line)?,
            replaces: begins(&["Replace "]),
        });
    }
    if begins(&["Move ", "Set "]) {
        let (_, to) = line.rsplit_once(' ')?;
        return Some(Told::Slide(to.trim_matches(['%', '.']).parse().ok()?));
    }
    Some(if begins(&["Double-click"]) {
        Told::Press(Press::Twice)
    } else if begins(&["Right-click"]) {
        Told::Press(Press::Right)
    } else if begins(&["Select "]) {
        Told::Select
    } else if begins(&["Click", "Tick ", "Untick "]) {
        Told::Press(Press::Once)
    } else {
        return None;
    })
}

fn media(key: &str) -> Option<MediaAction> {
    let name = key.strip_prefix("the ")?.strip_suffix(" key")?;
    Some(match name {
        "volume-up" => MediaAction::VolumeUp,
        "volume-down" => MediaAction::VolumeDown,
        "mute" => MediaAction::Mute,
        "play" | "play-pause" | "play/pause" => MediaAction::PlayPause,
        "next" | "next-track" => MediaAction::Next,
        "previous" | "previous-track" => MediaAction::Previous,
        _ => return None,
    })
}

/// `⇧⌘N` as `shift+cmd+n`.
fn shortcut(shown: &str) -> Option<String> {
    let mut keys = String::new();
    let mut rest = shown.trim();
    while let Some(c) = rest.chars().next() {
        keys.push_str(match c {
            '⌃' => "ctrl+",
            '⌥' => "opt+",
            '⇧' => "shift+",
            '⌘' => "cmd+",
            _ => break,
        });
        rest = rest[c.len_utf8()..].trim_start();
    }
    let key = match rest {
        "" => return None,
        "↩" | "⏎" | "↵" => "return",
        "⎋" => "escape",
        "⇥" => "tab",
        "⌫" => "delete",
        "↑" => "up",
        "↓" => "down",
        "←" => "left",
        "→" => "right",
        other => &other.to_lowercase().replace(' ', "_"),
    };
    Some(keys + key)
}

/// Do what the line says to what is marked. An error is what the person did not understand.
pub fn follow(sim: &Sim, line: &str) -> Result<(), String> {
    let shown = sim.shown().ok_or("nothing is marked")?;
    match &shown.at {
        Anchor::Menu { path, .. } => {
            let path = path.clone();
            return choose(sim, &path);
        }
        Anchor::Way(..) => return carry(sim, &shown),
        Anchor::Element(_) | Anchor::Window => {}
    }
    let told = read(line).ok_or_else(|| format!("what {line:?} means"))?;
    match told {
        Told::Keys(keys) => return in_front(sim, |m, app, w| m.key(app, w, &keys)),
        Told::Media(action) => {
            sim.by_hand(Touch::Keys, |m| m.media(action));
            return Ok(());
        }
        _ => {}
    }
    let thing = shown.thing.ok_or("the marked thing is gone")?;
    let Thing { app, window, node } = &thing;
    let at = in_view(sim, &thing);
    match told {
        Told::Press(how) => {
            let with = match how {
                Press::Once => Touch::Left(1, at),
                Press::Twice => Touch::Left(2, at),
                Press::Right => Touch::Right(at),
            };
            sim.by_hand(with, |m| m.press(*app, window, &node.key, how))
        }
        Told::Type { words, replaces } => {
            if !node.states.focused {
                sim.by_hand(Touch::Left(1, at), |m| {
                    m.press(*app, window, &node.key, Press::Once)
                })?;
            }
            sim.by_hand(Touch::Keys, |m| {
                let new = if replaces {
                    words
                } else {
                    m.typed_into(*app, window, node, &words)
                };
                m.write(*app, window, &node.key, &new)
            })
        }
        Told::Select => sim
            .by_hand(Touch::Left(1, at), |m| m.select(*app, window, node, ""))
            .map(|_| ()),
        Told::Slide(to) => {
            sim.by_hand(Touch::Left(1, at), |m| m.slide(*app, window, &node.key, to));
            Ok(())
        }
        Told::Keys(_) | Told::Media(_) => Ok(()),
    }
}

/// Something else than what is marked: the first thing of this name in the window in front.
pub fn stray(sim: &Sim, name: &str) -> Result<(), String> {
    let found = sim.with(|m| {
        let v = m.front_view()?;
        let n = v
            .nodes
            .iter()
            .find(|n| n.name == name && !n.key.is_empty())?;
        Some(Thing {
            app: v.app,
            window: v.win.key.clone(),
            node: n.clone(),
        })
    });
    let thing = found.ok_or_else(|| format!("where {name:?} is"))?;
    let at = in_view(sim, &thing);
    sim.by_hand(Touch::Left(1, at), |m| {
        m.press(thing.app, &thing.window, &thing.node.key, Press::Once)
    })
}

/// People scroll until they see it.
fn in_view(sim: &Sim, t: &Thing) -> contract::Point {
    if t.node.key.is_empty() {
        // It leads nowhere, and many things on a page do. Only its place tells it from them.
        return t.node.frame.center();
    }
    let now = sim.with(|m| m.bring_into_view(t.app, &t.window, &t.node.key));
    now.unwrap_or(t.node.frame).center()
}

fn in_front(
    sim: &Sim,
    does: impl FnOnce(&mut crate::sim::Mac, crate::sim::AppId, &str) -> Result<(), String>,
) -> Result<(), String> {
    sim.by_hand(Touch::Keys, |m| {
        let app = m.front();
        let window = m.front_view().map(|v| v.win.key).unwrap_or_default();
        does(m, app, &window)
    })
}

/// The pretend Mac has no open menus, so the item is chosen in one go, with the pointer where the drawing is.
fn choose(sim: &Sim, path: &[String]) -> Result<(), String> {
    use contract::{Draw, Sight};
    let at = sim.sights().into_iter().find_map(|(_, s)| match s {
        Sight::At(frame) => Some(frame.center()),
        _ => None,
    });
    let at = at.ok_or("where the menu is")?;
    sim.by_hand(Touch::Left(1, at), |m| {
        let app = m.front();
        let window = m.front_view().map(|v| v.win.key).unwrap_or_default();
        m.choose(app, &window, path)
    })
}

fn carry(sim: &Sim, shown: &Shown) -> Result<(), String> {
    let (Some(from), Some(to)) = (&shown.thing, &shown.to) else {
        return Err("where to drag it".into());
    };
    let at = in_view(sim, to);
    let done = sim.by_hand(Touch::Left(1, at), |m| {
        m.drag(
            (from.app, &from.window, &from.node.key),
            (to.app, &to.window, &to.node.key),
        )
    });
    if done {
        Ok(())
    } else {
        Err("why it will not go there".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{AppId, Latency, Mac};
    use contract::{Draw, Mark, Perceive, Shape};
    use std::time::Duration;

    #[test]
    fn a_line_is_read_as_a_person_reads_it() {
        let typed = |words: &str, replaces| Told::Type {
            words: words.into(),
            replaces,
        };
        for (line, told) in [
            ("Click “Appearance”", Told::Press(Press::Once)),
            ("Click here", Told::Press(Press::Once)),
            ("Untick “Bluetooth”", Told::Press(Press::Once)),
            ("Double-click “Report.pdf”", Told::Press(Press::Twice)),
            ("Right-click “Report.pdf”", Told::Press(Press::Right)),
            ("Type “Groceries”", typed("Groceries", false)),
            (
                "Type it here, for example “Harbour “A” report”",
                typed("Harbour “A” report", false),
            ),
            ("Replace this with “Lease”", typed("Lease", true)),
            ("Press ⇧⌘N", Told::Keys("shift+cmd+n".into())),
            ("Press ↩", Told::Keys("return".into())),
            ("Press Page Down", Told::Keys("page_down".into())),
            (
                "Press the volume-up key",
                Told::Media(MediaAction::VolumeUp),
            ),
            ("Move “Tracking speed” to 40%", Told::Slide(40)),
        ] {
            assert_eq!(read(line), Some(told), "{line}");
        }
        assert_eq!(read("Have a look around"), None);
        assert_eq!(read("Press ⌘"), None);
    }

    /// A Mac with one step of a lesson drawn on it.
    fn shown(setup: impl FnOnce(&mut Mac), at: impl FnOnce(&contract::Snapshot) -> Anchor) -> Sim {
        let mut mac = Mac::new(chrono::Local::now().date_naive());
        setup(&mut mac);
        let sim = Sim::new(mac, Latency::default());
        let screen = sim.snapshot(Duration::ZERO).unwrap();
        let mark = Mark {
            id: 1,
            at: at(&screen),
            shape: Shape::Circle,
            note: String::new(),
            number: Some(1),
            is_step: true,
        };
        sim.draw(vec![mark]);
        sim
    }

    fn valued(s: &contract::Snapshot, value: &str) -> contract::Ref {
        let mut all = s.elements.iter();
        all.find(|e| e.value.as_deref() == Some(value)).unwrap().r
    }

    #[test]
    fn a_file_is_carried_to_where_the_arrow_ends() {
        let documents = |m: &mut Mac| m.finder.go("~/Documents");
        let sim = shown(documents, |s| {
            Anchor::Way(valued(s, "Recipes.txt"), valued(s, "School"))
        });
        follow(&sim, "Drag “Recipes.txt” to “School”").unwrap();
        assert!(sim.with(|m| m.shared.disk.has("~/Documents/School/Recipes.txt")));
        assert_eq!(sim.entry().left, 1);
        assert!(sim.pressed().is_empty(), "Tip did nothing");
    }

    #[test]
    fn a_slider_is_moved_and_what_makes_no_sense_is_said_so() {
        let trackpad = |m: &mut Mac| {
            m.settings.show("Trackpad");
            m.open_app(AppId::Settings);
        };
        let sim = shown(trackpad, |s| Anchor::Element(valued(s, "0.50")));
        assert!(follow(&sim, "Have a look around").is_err());
        follow(&sim, "Move “Tracking speed” to 40%").unwrap();
        let now = sim.with(|m| m.settings.get("Trackpad", "Tracking speed"));
        assert_eq!(now.as_deref(), Some("0.40"));
    }
}
