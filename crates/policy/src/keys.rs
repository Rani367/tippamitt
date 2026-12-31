//! Judges a key press by what it would do in the current window. A key is no way round a check that a click on the
//! matching button has to pass, and any other key just works.

use crate::apps;
use crate::finding::Finding;
use crate::lexicon::{self, Kind};
use crate::place::{place_of, texts_in};
use crate::scene::{Control, Scene, is_editable};
use crate::text::shorten;
use crate::url;
use contract::Element;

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
        let lower = keys.trim().to_lowercase();
        let mut parts = lower.split('+').map(str::trim).peekable();
        while let Some(part) = parts.next() {
            let last = parts.peek().is_none();
            match part {
                "cmd" | "command" | "meta" | "super" if !last => chord.cmd = true,
                "shift" if !last => chord.shift = true,
                "opt" | "option" | "alt" if !last => chord.opt = true,
                "ctrl" | "control" if !last => chord.ctrl = true,
                // Return and delete do the same with it, and arrows only move about.
                "fn" | "globe" if !last => {}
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

/// The key that takes away what is selected, and none of the shortcuts with it, which empty the Trash or skip it.
pub(crate) fn is_bare_delete(keys: &str) -> bool {
    Chord::parse(keys).is_some_and(|c| c.key == "delete" && !c.modified() && !c.shift)
}

pub(crate) fn judge(scene: &Scene<'_>, keys: &str) -> Finding {
    let Some(chord) = Chord::parse(keys) else {
        return Finding::plain(keys);
    };
    let focus = scene.focus();
    if let Some(e) = focus
        && chord.key != "escape"
        && let Some(f) = scene.hands_off(e.into())
    {
        return f;
    }
    let mut finding = match chord.key.as_str() {
        "return" => submit(scene, focus, chord.modified(), command_line(scene)),
        "space" if !chord.modified() => space(scene, focus),
        "delete" => delete(scene, &chord, focus),
        "down" if chord.cmd => open_selection(scene).unwrap_or_else(|| Finding::plain("")),
        "f5" if apps::is_developer_tool(&scene.app.bundle_id) => effect(scene, Kind::Run),
        _ if chord.modified() => shortcut(scene, &chord),
        _ => Finding::plain(""),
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
    let mut f = Finding::new(kind, "", scene.task);
    f.asked |= scene.is_meant(kind);
    f
}

/// Whether the person spoke of what this command begins with: "ping google", or "is node installed" for `node --version`.
/// The files that it works on do not count.
fn is_spoken_of(scene: &Scene<'_>, command: &str) -> bool {
    const LONGEST: usize = 3;
    let is_name = |w: &&str| w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let words = command.split_whitespace().take_while(is_name);
    !scene.task.ruled_out(Kind::Run)
        && words
            .take(LONGEST)
            .any(|w| !w.starts_with('-') && scene.task.mentions(w))
}

/// Return, on its own or with modifiers. `command` is what it runs if this is a terminal.
pub(crate) fn submit(
    scene: &Scene<'_>,
    focus: Option<&Element>,
    modified: bool,
    command: Option<String>,
) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let focused: Option<Control<'_>> = focus.map(Into::into);
    if scene.is_terminal(focused) {
        let mut f = effect(scene, Kind::Run);
        return match command {
            Some(line) => {
                f.asked |= is_spoken_of(scene, line.lines().next().unwrap_or_default());
                f.command = Some(line.clone());
                f.detail("Command line", shorten(&line, 500))
            }
            None => f,
        };
    }
    let mut finding = field_submit(scene, focus, modified);
    if scene.modal() && !focus.is_some_and(|e| is_multiline(e) && !modified) {
        // Return presses the default button, whichever that is.
        finding = match scene.worst_button() {
            Some(button) => finding.worst(button),
            None => finding,
        };
    }
    if modified && apps::is_developer_tool(app) {
        finding = finding.worst(effect(scene, Kind::Run));
    }
    finding
}

/// What Return would run in the terminal in front: what Tip typed last, or the line at the prompt.
pub(crate) fn command_line(scene: &Scene<'_>) -> Option<String> {
    let focus = scene.focus();
    if !scene.is_terminal(focus.map(Into::into)) {
        return None;
    }
    let value = focus.and_then(|e| e.value.as_deref()).unwrap_or_default();
    let line = value.lines().rev().find(|l| !l.trim().is_empty());
    line.map(|l| after_prompt(l).unwrap_or(l).trim().to_string())
        .or_else(|| scene.wrote.last().map(|w| w.trim().to_string()))
        .filter(|l| !l.is_empty())
}

fn after_prompt(line: &str) -> Option<&str> {
    let prompts = ["$ ", "% ", "> ", "# "];
    let ends = prompts.iter().filter_map(|p| Some(line.find(p)? + p.len()));
    Some(&line[ends.min()?..])
}

/// What runs when this text goes into a terminal with its line breaks. `before` is what the terminal shows until then.
pub(crate) fn typed_command(before: &str, text: &str) -> Option<String> {
    let line = before.lines().rev().find(|l| !l.trim().is_empty());
    // The space behind an empty prompt may be missing. A line without a prompt is what another command said.
    let line = line.map(|l| format!("{l} ")).unwrap_or_default();
    let waiting = after_prompt(&line).unwrap_or_default();
    let command = waiting.strip_suffix(' ').unwrap_or(waiting).to_string() + text;
    Some(command.trim().to_string()).filter(|c| !c.is_empty())
}

/// Return adds a line here instead of submitting.
pub(crate) fn is_multiline(e: &Element) -> bool {
    e.multiline || matches!(e.role.as_str(), "text" | "textarea" | "editor")
}

fn field_submit(scene: &Scene<'_>, focus: Option<&Element>, modified: bool) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let (chat, mail, web) = (apps::is_chat(app), apps::is_mail(app), scene.is_web());
    let nothing = || Finding::plain("");
    let Some(e) = focus else {
        let sends = chat || (modified && (mail || scene.composing()));
        return if sends {
            effect(scene, Kind::Send)
        } else {
            nothing()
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
            nothing()
        };
    }
    let finds_people =
        lexicon::effect(&e.name, lexicon::Match::Anywhere).is_some_and(Kind::is_final);
    if !modified && lexicon::SEARCH_FIELD.names(e) {
        // "Search people to invite" adds whoever was typed there.
        return if finds_people {
            effect(scene, Kind::Share)
        } else {
            nothing()
        };
    }
    // Behind a name, Return only picks that person.
    if !modified && lexicon::RECIPIENT.names(e) {
        return nothing();
    }
    // In a letter Return starts a new line.
    let is_letter = mail || scene.has_a_subject();
    if is_letter && !modified {
        return nothing();
    }
    if chat || mail || scene.composing() {
        return effect(scene, Kind::Send);
    }
    if is_multiline(e) && !modified {
        return nothing();
    }
    // A name that is changed in its list, or an entry of a calendar, only takes over what was typed.
    if apps::keeps_to_itself(app) && !scene.modal() {
        return nothing();
    }
    match scene.button_of_form(e) {
        Some(button) => scene.press(button.into()),
        None => nothing(),
    }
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
        None => modal_default(scene),
    }
}

/// The weightiest button of a dialog, which a key may press.
fn modal_default(scene: &Scene<'_>) -> Finding {
    let button = scene.modal().then(|| scene.worst_button()).flatten();
    button.unwrap_or_else(|| Finding::plain(""))
}

fn delete(scene: &Scene<'_>, chord: &Chord, focus: Option<&Element>) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let edits = focus.is_some_and(|e| is_editable(&e.role));
    if scene.modal() {
        // The shortcut for the button that deletes.
        return if chord.cmd {
            modal_default(scene)
        } else {
            Finding::plain("")
        };
    }
    let empties_a_bin = chord.cmd && (chord.shift || chord.opt);
    if empties_a_bin && (apps::is_finder(app) || apps::is_mail(app)) {
        return effect(scene, Kind::Delete);
    }
    if edits {
        return Finding::plain("");
    }
    if apps::has_a_bin(app) {
        return effect(
            scene,
            if scene.is_for_good("") {
                Kind::Delete
            } else {
                Kind::Trash
            },
        );
    }
    // In a drawing or a text this is editing, and can be undone.
    if apps::keeps_records(app) {
        effect(scene, Kind::Delete)
    } else {
        Finding::plain("")
    }
}

/// Opening a selected script runs it.
pub(crate) fn open_selection(scene: &Scene<'_>) -> Option<Finding> {
    let elements = scene.snapshot.elements.iter();
    elements
        .filter(|e| e.states.selected)
        .map(|e| open_item(scene, e.r, &e.name))
        .reduce(Finding::worst)
}

/// The same for "Open" in the menu of a right click. Finder does not select what was clicked, and only draws a ring
/// around it.
pub(crate) fn open_right_clicked(scene: &Scene<'_>) -> Option<Finding> {
    let elements = &scene.snapshot.elements;
    let row = scene.right_clicked.map(|r| {
        let row = place_of(elements, r).and_then(|p| p.row);
        row.unwrap_or(r)
    });
    let clicked = elements.iter().find(|e| Some(e.r) == row);
    match clicked.filter(|e| !e.states.selected) {
        Some(e) => Some(open_item(scene, e.r, &e.name)),
        None => open_selection(scene),
    }
}

/// What opening a file, folder or program from a list does.
pub(crate) fn open_item(scene: &Scene<'_>, r: contract::Ref, name: &str) -> Finding {
    let mut texts = texts_in(&scene.snapshot.elements, r);
    texts.push(name);
    match apps::opening_item_does(&texts) {
        Some(kind) => Finding::new(kind, name, scene.task),
        None => Finding::plain(name),
    }
}

fn shortcut(scene: &Scene<'_>, c: &Chord) -> Finding {
    let app = scene.app.bundle_id.as_str();
    let focused = scene.focus().map(Control::from);
    let key = c.key.as_str();
    if scene.is_terminal(focused) {
        // Pasted lines run at once in some shells, and control-O runs the line it stands on.
        let runs = (c.cmd && key == "v") || (c.ctrl && !c.cmd && key == "o");
        return if runs {
            effect(scene, Kind::Run)
        } else {
            Finding::plain("")
        };
    }
    match key {
        // Dialogs have such a shortcut for the button that deletes or does not save.
        "d" if c.cmd && scene.modal() => modal_default(scene),
        "d" if c.cmd && c.shift && apps::is_mail(app) => effect(scene, Kind::Send),
        // With the option key, Finder also closes the window that it was opened from.
        "o" if c.cmd && !c.shift && !c.ctrl => {
            open_selection(scene).unwrap_or_else(|| Finding::plain(""))
        }
        "r" | "b" | "u" if c.cmd && apps::is_developer_tool(app) => effect(scene, Kind::Run),
        _ => Finding::plain(""),
    }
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
