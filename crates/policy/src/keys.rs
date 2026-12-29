//! Judges a key press by what it would do in the current window. A key must never get past a
//! check that a click on the matching button would have to face.

use crate::apps;
use crate::finding::Finding;
use crate::lexicon::{self, Kind};
use crate::place::texts_in;
use crate::scene::{Control, Scene, is_editable};
use crate::text::shorten;
use crate::url;
use contract::{Element, ui::Risk};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chord {
    pub cmd: bool,
    pub shift: bool,
    pub opt: bool,
    pub ctrl: bool,
    pub key: String,
}

impl Chord {
    pub fn parse(keys: &str) -> Option<Self> {
        let mut chord = Self::default();
        let lower = keys.trim().to_ascii_lowercase();
        let mut parts = lower.split('+').map(str::trim).peekable();
        while let Some(part) = parts.next() {
            let last = parts.peek().is_none();
            match part {
                "cmd" | "command" | "meta" | "super" if !last => chord.cmd = true,
                "shift" if !last => chord.shift = true,
                "opt" | "option" | "alt" if !last => chord.opt = true,
                "ctrl" | "control" if !last => chord.ctrl = true,
                key if last && !key.is_empty() => chord.key = canonical(key).to_string(),
                _ => return None,
            }
        }
        // Control characters that terminals and text fields treat as Return.
        if chord.ctrl && !chord.cmd && matches!(chord.key.as_str(), "m" | "j") {
            chord = Self {
                key: "return".into(),
                ..Self::default()
            };
        }
        (!chord.key.is_empty()).then_some(chord)
    }

    fn modified(&self) -> bool {
        self.cmd || self.ctrl || self.opt
    }
}

fn canonical(key: &str) -> &str {
    match key {
        "enter" | "return" | "ret" | "kp_enter" | "keypad_enter" | "numpad_enter" | "num_enter"
        | "newline" | "linefeed" => "return",
        "backspace" | "delete" | "del" | "forward_delete" | "forwarddelete" => "delete",
        "esc" => "escape",
        "spacebar" => "space",
        "pgup" | "pageup" => "page_up",
        "pgdn" | "pagedown" => "page_down",
        other => other,
    }
}

pub(crate) fn judge(scene: &Scene<'_>, keys: &str) -> Finding {
    let Some(chord) = Chord::parse(keys) else {
        return Finding::new(Kind::Unclear, keys, scene.task)
            .because("I do not recognise this key.");
    };
    let focus = scene.focus();
    if let Some(e) = focus
        && chord.key != "escape"
        && let Some(f) = scene.hands_off(e.into())
    {
        return f;
    }
    let mut finding = match chord.key.as_str() {
        "return" => submit(scene, focus, chord.modified()),
        "space" if !chord.modified() => space(scene, focus),
        "delete" => delete(scene, &chord, focus),
        "escape" if chord.cmd && chord.opt => effect(scene, Kind::Power),
        "escape" | "tab" | "up" | "down" | "left" | "right" | "home" | "end" | "page_up"
        | "page_down" => navigate(scene, &chord),
        "power" | "eject" | "sleep" => effect(scene, Kind::Power),
        key if key.len() >= 2
            && key.starts_with('f')
            && key[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            if apps::is_developer_tool(&scene.app.bundle_id) {
                effect(scene, Kind::Run)
            } else {
                Finding::plain("")
            }
        }
        _ if chord.modified() => shortcut(scene, &chord),
        _ => letter(scene, focus),
    };
    // The card must name the key, and say where it would land.
    finding.target = match (finding.target.is_empty(), focus) {
        (false, _) => format!("{} ({keys})", finding.target),
        (true, Some(e)) if !e.name.is_empty() => format!("{keys} in “{}”", shorten(&e.name, 80)),
        (true, _) => keys.to_string(),
    };
    finding
}

fn effect(scene: &Scene<'_>, kind: Kind) -> Finding {
    Finding::new(kind, "", scene.task)
}

/// Return, on its own or with modifiers.
pub(crate) fn submit(scene: &Scene<'_>, focus: Option<&Element>, modified: bool) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let focused: Option<Control<'_>> = focus.map(Into::into);
    if scene.is_terminal(focused) {
        let command = focus
            .and_then(|e| e.value.as_deref())
            .and_then(|v| v.lines().rev().find(|l| !l.trim().is_empty()));
        let f = effect(scene, Kind::Run);
        return match command {
            Some(line) => f.detail("Command line", shorten(line, 500)),
            None => f,
        };
    }
    let mut finding = field_submit(scene, focus, modified);
    if scene.modal() && !focus.is_some_and(|e| is_multiline(e) && !modified) {
        // Return presses the default button, whichever that is.
        let commit = effect(scene, Kind::Commit);
        finding = finding.worst(
            scene
                .worst_button()
                .map_or(commit.clone(), |b| b.worst(commit)),
        );
    }
    if modified && apps::is_developer_tool(app) {
        finding = finding.worst(effect(scene, Kind::Run));
    }
    finding
}

/// Return adds a line here instead of submitting.
pub(crate) fn is_multiline(e: &Element) -> bool {
    e.multiline || matches!(e.role.as_str(), "text" | "textarea" | "editor")
}

/// Whether this key press puts something into the field that has the focus.
pub(crate) fn enters_text(keys: &str) -> bool {
    Chord::parse(keys).is_some_and(|c| {
        let types = !c.cmd && !c.ctrl && (c.key.chars().count() == 1 || c.key == "space");
        types || (c.cmd && !c.ctrl && c.key == "v")
    })
}

/// Return in such a field needs no card, so what goes into it has to be checked instead.
pub(crate) fn searches_the_web(scene: &Scene<'_>, e: &Element) -> bool {
    scene.is_web() && (lexicon::ADDRESS_BAR.names(e) || lexicon::SEARCH_FIELD.names(e))
}

fn field_submit(scene: &Scene<'_>, focus: Option<&Element>, modified: bool) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let (chat, mail, web) = (apps::is_chat(app), apps::is_mail(app), scene.is_web());
    let submits = |kind| effect(scene, kind);
    let list_has_keys = focus.is_none_or(|e| !is_editable(&e.role))
        && !scene.modal()
        && scene
            .snapshot
            .elements
            .iter()
            .any(|e| e.role == "row" && e.states.selected);
    if apps::is_finder(app) && list_has_keys && !modified && !scene.snapshot.partial {
        // In a list Return only opens the name of what is selected, so that a new one can be typed.
        return Finding::plain("");
    }
    let outbound = if chat || scene.composing() {
        Kind::Send
    } else {
        Kind::Submit
    };
    let Some(e) = focus else {
        let risky = chat || web || (mail && modified) || scene.composing();
        return if risky {
            submits(outbound)
        } else {
            submits(Kind::Commit)
        };
    };
    if !is_editable(&e.role) {
        return scene.press(e.into());
    }
    let typed = e.value.as_deref().unwrap_or_default().trim();
    if web && !modified && lexicon::ADDRESS_BAR.names(e) {
        return if opens_address(typed) {
            url::judge(scene, typed)
        } else {
            Finding::observe("")
        };
    }
    let only_searches = lexicon::SEARCH_FIELD.names(e)
        && lexicon::effect(&e.name, lexicon::Match::Anywhere)
            .is_none_or(|k| k.risk() < Risk::External);
    if !modified && !scene.composing() && only_searches {
        return Finding::observe("");
    }
    // In a native mail window Return only starts a new line or accepts an address.
    if mail && !modified && !scene.modal() {
        return Finding::plain("");
    }
    if web && !modified && scene.only_looks_up(e) {
        return Finding::observe("");
    }
    if chat || web || mail || scene.composing() {
        return submits(outbound);
    }
    if is_multiline(e) && !modified {
        return Finding::plain("");
    }
    // A name that is edited in its list has no button that Return could press.
    let own = apps::keeps_to_itself(app);
    let danger = if own && scene.edits_in_place(e) {
        None
    } else {
        scene.danger_near(e.into())
    };
    let mut finding = match danger {
        Some(kind) => return submits(kind),
        None if apps::is_finder(app) => submits(Kind::Move),
        None => submits(Kind::Commit),
    };
    finding.named |= own && !modified && !scene.tells_guests() && is_wanted(scene, typed);
    finding
}

/// Whether the person asked for what this field holds. A time or a number says nothing by itself, so there it counts
/// that they named the app they want it changed in.
fn is_wanted(scene: &Scene<'_>, typed: &str) -> bool {
    let foreign = scene.memory.foreign_in(typed, scene.task, false);
    !typed.is_empty()
        && foreign.is_empty()
        && scene
            .task
            .asked_to_enter(typed)
            .unwrap_or_else(|| scene.task.names_app(scene.app))
}

/// Whether a browser would open this text rather than search for it. Browsers accept spaces after
/// the first part, as in `javascript:a = 1; b()` or `site.example/?q=two words`.
fn opens_address(typed: &str) -> bool {
    let first = typed.split_whitespace().next().unwrap_or_default();
    let more = first.len() < typed.len();
    first.contains(':') || (first.contains('.') && (!more || first.contains(['/', '?', '#'])))
}

fn space(scene: &Scene<'_>, focus: Option<&Element>) -> Finding {
    match focus {
        Some(e) if is_editable(&e.role) => Finding::plain(""),
        Some(e) => scene.press(e.into()),
        None if scene.modal() => scene.worst_button().unwrap_or_else(|| Finding::plain("")),
        None => Finding::plain(""),
    }
}

fn delete(scene: &Scene<'_>, chord: &Chord, focus: Option<&Element>) -> Finding {
    let strong = chord.cmd && (chord.shift || chord.opt);
    if strong {
        return effect(scene, Kind::Delete);
    }
    if focus.is_some_and(|e| is_editable(&e.role)) && !scene.modal() {
        return Finding::plain("");
    }
    if scene.modal() {
        if focus.is_some_and(|e| is_editable(&e.role)) && !chord.cmd {
            return Finding::plain("");
        }
        // In a save dialog this shortcut means "Don't Save".
        return effect(scene, Kind::Discard);
    }
    if apps::is_finder(&scene.app.bundle_id) {
        return if chord.cmd {
            effect(scene, Kind::Trash)
        } else {
            Finding::plain("")
        };
    }
    effect(scene, Kind::Delete)
}

fn navigate(scene: &Scene<'_>, chord: &Chord) -> Finding {
    // Command+Down opens the selection in Finder.
    if chord.cmd && chord.key == "down" {
        open_selection(scene).unwrap_or_else(|| Finding::observe(""))
    } else {
        Finding::observe("")
    }
}

/// A plain letter types when a text field has focus. Anywhere else it is a shortcut the app
/// chose, such as `l` for like, so we cannot vouch for it.
fn letter(scene: &Scene<'_>, focus: Option<&Element>) -> Finding {
    match focus {
        Some(e) if is_editable(&e.role) => Finding::plain(""),
        _ if scene.is_terminal(None) => Finding::plain(""),
        Some(e) if scene.danger_near(e.into()).is_none() && !scene.is_web() => {
            effect(scene, Kind::Unlabelled).because("I cannot tell what this shortcut does here.")
        }
        None if !scene.is_web() && !scene.modal() => {
            effect(scene, Kind::Unlabelled).because("I cannot tell what this shortcut does here.")
        }
        _ => effect(scene, Kind::Unclear).because("I cannot tell what this shortcut does here."),
    }
}

/// Opening a selected program runs it.
pub(crate) fn open_selection(scene: &Scene<'_>) -> Option<Finding> {
    let in_finder = apps::is_finder(&scene.app.bundle_id);
    scene
        .snapshot
        .elements
        .iter()
        .filter(|e| e.states.selected)
        .filter(|e| in_finder || apps::is_executable_name(&e.name))
        .map(|e| open_item(scene, e.r, &e.name))
        .reduce(Finding::worst)
}

/// What opening a file, folder or program from a list does.
pub(crate) fn open_item(scene: &Scene<'_>, r: contract::Ref, name: &str) -> Finding {
    let mut texts = texts_in(&scene.snapshot.elements, r);
    texts.push(name);
    match apps::item_kind(&texts) {
        apps::Item::Program => Finding::new(Kind::Run, name, scene.task),
        apps::Item::Plain => Finding::plain(name),
        apps::Item::Unclear => {
            let mut f = Finding::new(Kind::Unlabelled, name, scene.task)
                .because("I cannot tell whether this is a folder or a program.");
            f.named = texts.iter().any(|t| scene.task.mentions(t));
            f
        }
    }
}

fn shortcut(scene: &Scene<'_>, c: &Chord) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let focused = scene.focus().map(Control::from);
    let key = c.key.as_str();
    let mods = (c.cmd, c.shift, c.opt, c.ctrl);
    const CMD: (bool, bool, bool, bool) = (true, false, false, false);
    const CMD_SHIFT: (bool, bool, bool, bool) = (true, true, false, false);
    const CTRL: (bool, bool, bool, bool) = (false, false, false, true);

    if scene.is_terminal(focused) {
        return match (mods, key) {
            (CTRL, "a" | "b" | "c" | "e" | "f" | "g" | "k" | "l" | "n" | "p" | "r" | "u" | "w") => {
                Finding::plain("")
            }
            (CMD, "c" | "a" | "f" | "k" | "n" | "t" | "0" | "minus" | "equal") => {
                Finding::plain("")
            }
            (CMD, "w" | "q") | (CTRL, "d") => effect(scene, Kind::Close),
            _ => effect(scene, Kind::Run).because("In a terminal this can run a command."),
        };
    }
    if key == "q" && (c.ctrl || c.shift) {
        return effect(scene, Kind::Power);
    }
    if scene.modal() && c.cmd && !matches!(key, "a" | "c" | "x" | "v" | "z") {
        // Dialog buttons have their own shortcuts, for example Command+D for "Don't Save".
        return scene
            .worst_button()
            .unwrap_or_else(|| effect(scene, Kind::Commit));
    }
    match (mods, key) {
        ((true, true, _, _), "d") if apps::is_mail(app) => effect(scene, Kind::Send),
        (CMD, "s") | (CMD_SHIFT, "s") => effect(scene, Kind::Save),
        (CMD, "w") | ((true, false, true, false), "w") | (CMD_SHIFT, "w") | (CMD, "q") => {
            effect(scene, Kind::Close)
        }
        (CMD, "p") => Finding::plain(""),
        (CMD, "o") => open_selection(scene).unwrap_or_else(|| Finding::plain("")),
        (CMD, "space") | ((true, false, true, false), "space") => effect(scene, Kind::Unclear)
            .because("This opens a system-wide launcher that I cannot check."),
        (_, "r" | "b" | "u" | "f5") if c.cmd && apps::is_developer_tool(app) => {
            effect(scene, Kind::Run)
        }
        (CMD_SHIFT, "3" | "4" | "5" | "6") => {
            effect(scene, Kind::Save).because("This saves a picture of the screen.")
        }
        (CMD_SHIFT, "a" | "u") if apps::is_mail(app) => Finding::plain(""),
        ((true, true, _, _), "v") => Finding::plain(""),
        (CMD, "e") if apps::is_finder(app) => {
            effect(scene, Kind::Close).because("This ejects a disk.")
        }
        ((true, false, true, false), "v") if apps::is_finder(app) => effect(scene, Kind::Move),
        (CMD, "d") if apps::is_finder(app) => {
            effect(scene, Kind::Save).because("This duplicates a file.")
        }
        _ => familiar(c).unwrap_or_else(|| unfamiliar(scene)),
    }
}

/// Shortcuts that mean the same harmless thing nearly everywhere.
fn familiar(c: &Chord) -> Option<Finding> {
    let key = c.key.as_str();
    let ok = match (c.cmd, c.shift, c.opt, c.ctrl) {
        (true, false, false, false) => {
            matches!(
                key,
                "a" | "b"
                    | "c"
                    | "d"
                    | "e"
                    | "f"
                    | "g"
                    | "h"
                    | "i"
                    | "j"
                    | "k"
                    | "l"
                    | "m"
                    | "n"
                    | "r"
                    | "t"
                    | "u"
                    | "v"
                    | "x"
                    | "z"
                    | "tab"
                    | "comma"
                    | "period"
                    | "slash"
                    | "minus"
                    | "equal"
                    | "plus"
                    | "backtick"
                    | "grave"
                    | "left_bracket"
                    | "right_bracket"
                    | "lbracket"
                    | "rbracket"
            ) || (key.len() == 1 && key.as_bytes()[0].is_ascii_digit())
        }
        (true, true, false, false) => matches!(
            key,
            "z" | "t"
                | "n"
                | "g"
                | "f"
                | "h"
                | "o"
                | "l"
                | "r"
                | "c"
                | "i"
                | "j"
                | "k"
                | "b"
                | "x"
                | "7"
                | "8"
                | "9"
                | "slash"
                | "backtick"
                | "left_bracket"
                | "right_bracket"
        ),
        (true, false, true, false) => matches!(
            key,
            "f" | "h" | "i" | "s" | "t" | "u" | "v" | "c" | "d" | "l" | "m" | "1" | "2" | "3" | "0"
        ),
        (false, false, false, true) => matches!(
            key,
            "a" | "b" | "d" | "e" | "f" | "h" | "k" | "n" | "p" | "t" | "y" | "v" | "l"
        ),
        (true, false, false, true) => matches!(key, "f" | "space"),
        // Option types accented letters and symbols.
        (false, _, true, false) => key.chars().count() == 1,
        _ => false,
    };
    ok.then(|| Finding::plain(""))
}

fn unfamiliar(scene: &Scene<'_>) -> Finding {
    let near = scene.composing()
        || scene.focus().is_some_and(|e| {
            scene
                .danger_near(e.into())
                .is_some_and(|k| k.risk() >= Risk::External)
        });
    let kind = if near || scene.is_web() {
        Kind::Unclear
    } else {
        Kind::Unlabelled
    };
    effect(scene, kind).because("I cannot tell what this shortcut does here.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spelling_of_return_is_one_key() {
        for k in ["return", "Enter", "kp_enter", "ctrl+m", "ctrl+j"] {
            assert_eq!(Chord::parse(k).map(|c| c.key), Some("return".into()), "{k}");
        }
    }

    #[test]
    fn malformed_chords_are_rejected() {
        for k in ["", "cmd+", "+s", "hyper+s", "s+cmd"] {
            assert_eq!(Chord::parse(k), None, "{k}");
        }
    }
}
