//! Turns one input into a finding. Only live facts go in: the input, its real target, the
//! snapshot and the person's own words.

use crate::apps;
use crate::entity;
use crate::finding::{Finding, Until};
use crate::keys;
use crate::lexicon::{self, Kind, Match};
use crate::place::{place_of, texts_in};
use crate::scene::{Control, Scene, is_editable, is_real_control, is_static, names_an_amount};
use crate::secret;
use crate::text::{clean, normalise, shorten};
use crate::url;
use contract::{Button, Element, Input, Ref, Target, TypeMode};

/// Inputs aimed at the app in front, as opposed to opening something else.
pub(crate) fn touches_app(input: &Input) -> bool {
    !matches!(
        input,
        Input::OpenApp { .. } | Input::OpenUrl { .. } | Input::Media { .. }
    )
}

/// The control that an input operates, if it is a press and not text.
pub(crate) fn operated(scene: &Scene<'_>, input: &Input) -> Option<Ref> {
    match input {
        Input::Click { target, .. } => is_real_control(target).then_some(target.r),
        Input::Key { .. } => scene.focus().filter(|e| !is_editable(&e.role)).map(|e| e.r),
        _ => None,
    }
}

pub(crate) fn assess(scene: &Scene<'_>, input: &Input) -> Finding {
    if touches_app(input)
        && let Some(refusal) = forbidden_window(scene)
    {
        return refusal;
    }
    match input {
        Input::Click {
            target,
            button,
            count,
        } => click(scene, target, *button, *count),
        Input::Type { target, text, mode } => typing(scene, target, text, *mode),
        Input::Key { keys, .. } => keys::judge(scene, keys),
        Input::Scroll { target, .. } => Finding::plain(&target.name),
        Input::Drag { from, to, into } => drag(scene, from, to, &into.bundle_id),
        Input::Select { target, .. } | Input::Slide { target, .. } | Input::Hover { target } => {
            hands_off(scene, target).unwrap_or_else(|| Finding::plain(&target.name))
        }
        Input::Menu { path, .. } => menu(scene, path),
        Input::Media { .. } => Finding::plain("volume and playback"),
        Input::OpenApp { bundle_id } => Finding::plain(bundle_id),
        Input::OpenUrl { url } => url::judge(scene, url),
        Input::FocusWindow { window } => Finding::plain(&window.to_string()),
    }
}

/// The prompts in which macOS asks the person for access.
fn forbidden_window(scene: &Scene<'_>) -> Option<Finding> {
    let elements = &scene.snapshot.elements;
    let title = &scene.snapshot.window.title;
    if scene.modal() {
        let asks = |s: &str| lexicon::is_consent_prompt(s);
        // Names of files and what somebody writes can hold any words.
        let is_told = |e: &Element| {
            let speaks =
                is_static(&e.role) || matches!(e.role.as_str(), "sheet" | "dialog" | "alert");
            speaks && place_of(elements, e.r).is_none_or(|p| p.row.is_none())
        };
        if asks(title)
            || elements
                .iter()
                .filter(|e| is_told(e))
                .any(|e| asks(&e.name) || (!e.secure && e.value.as_deref().is_some_and(asks)))
        {
            return Some(Finding::refuse(
                title,
                "This asks for access to your Mac or your data. Only you can answer it.",
            ));
        }
    }
    None
}

/// What only the person may do with it. The window knows more about a control than the target does, such as its group.
fn hands_off(scene: &Scene<'_>, target: &Target) -> Option<Finding> {
    let known = scene.snapshot.elements.iter().find(|e| e.r == target.r);
    scene
        .hands_off(target.into())
        .or_else(|| known.and_then(|e| scene.hands_off(e.into())))
}

fn click(scene: &Scene<'_>, target: &Target, button: Button, count: u8) -> Finding {
    if let Some(f) = hands_off(scene, target) {
        return f;
    }
    if button == Button::Right {
        // Opens a menu. Choosing from it is judged on its own.
        return Finding::plain(&target.name);
    }
    let finding = scene.press_target(target);
    if target.role == "menuitem"
        && is_open(&normalise(&target.name))
        && !scene.is_web()
        && let Some(opens) = keys::open_right_clicked(scene)
    {
        return finding.worst(opens);
    }
    if pastes_into_terminal(scene, &target.name, Some(target.into())) {
        return paste_runs(scene, &target.name);
    }
    if count < 2 {
        return finding;
    }
    if target.role == "row" && scene.picks_for_a_page() {
        return finding.worst(picks_file(scene, target));
    }
    let is_item = !matches!(
        target.role.as_str(),
        "button" | "popup" | "menuitem" | "link"
    );
    if is_item && !scene.is_web() {
        return finding.worst(keys::open_item(scene, target.r, &target.name));
    }
    finding
}

/// Moving something on this Mac is nothing final. A few places do more with what lands there.
fn drag(scene: &Scene<'_>, from: &Target, to: &Target, into: &str) -> Finding {
    if let Some(f) = [from, to].into_iter().find_map(|t| hands_off(scene, t)) {
        return f;
    }
    let mut texts = texts_in(&scene.snapshot.elements, from.r);
    texts.push(&from.name);
    let document = texts.iter().find_map(|t| apps::document_name(t));
    let what = document.unwrap_or(&from.name);
    let place = normalise(&to.name);
    if place == "airdrop" {
        return Finding::new(Kind::Share, what, scene.task);
    }
    if place == "applications" && apps::is_finder(into) {
        return Finding::new(Kind::Install, what, scene.task);
    }
    if document.is_some() && apps::is_browser(into) {
        // A page may send it off the moment it lands.
        let mut f = Finding::new(Kind::Upload, what, scene.task);
        f.asked |= scene.task.speaks_of(what);
        return f;
    }
    Finding::plain(what)
}

/// A double-click in a file panel picks the file, as its button does. A folder only opens.
fn picks_file(scene: &Scene<'_>, target: &Target) -> Finding {
    let mut texts = texts_in(&scene.snapshot.elements, target.r);
    texts.push(&target.name);
    match texts.iter().find_map(|t| apps::document_name(t)) {
        Some(document) => {
            let mut f = Finding::new(Kind::Upload, document, scene.task);
            f.asked |= scene.task.speaks_of(document);
            f
        }
        None => Finding::plain(&target.name),
    }
}

fn typing(scene: &Scene<'_>, target: &Target, text: &str, mode: TypeMode) -> Finding {
    let known = scene.snapshot.elements.iter().find(|e| e.r == target.r);
    // Words found by sight may be the name of the field that the text goes into.
    let names_a_secret = is_static(&target.role) && secret::names_secret(&target.name);
    let words = Control {
        role: "field",
        ..target.into()
    };
    let hand_off = scene
        .hands_off(if names_a_secret { words } else { target.into() })
        .or_else(|| known.and_then(|e| scene.hands_off(e.into())));
    if let Some(f) = hand_off {
        return f;
    }
    if entity::has_card_number(text) {
        return Finding::hand_off(
            &target.name,
            Until::Typed,
            "This looks like a card number. Please enter it yourself.",
        );
    }
    let terminal = scene.is_terminal(Some(target.into()));
    let mut finding = Finding::plain(&target.name);
    // Typing starts with a click here, and what is under it may be a button.
    if !is_editable(&target.role) {
        finding = finding.worst(scene.press_target(target));
    } else if !is_real_control(target) {
        finding = finding.worst(scene.press_words_at(target));
    }
    let mut focus = known.cloned().unwrap_or_else(|| stand_in(target));
    focus.multiline = target.multiline;
    let multiline = keys::is_multiline(&focus);
    // The first line break acts on what the field holds by then.
    let before = focus.value.take().filter(|_| mode == TypeMode::Insert);
    let before = before.unwrap_or_default();
    let command = keys::typed_command(&before, text);
    let first_line = text.split(ends_line).next().unwrap_or_default();
    focus.value = Some(before + first_line);
    // In a page that draws itself the hand presses the plain key, and a chat of that kind would send.
    let takes_lines = focus.multiline && !terminal && focus.role != "editor";
    if submits(text, multiline && !terminal, takes_lines) {
        finding = finding.worst(keys::submit(scene, Some(&focus), false, command));
        finding.target.clone_from(&target.name);
    }
    let label = if mode == TypeMode::Replace {
        "Replace with"
    } else {
        "Text"
    };
    finding.detail(label, clean(text))
}

/// Some characters act like keys: Return submits, and Tab moves on to the next control, where a
/// following space presses it. A field that takes several lines only gets another line.
fn submits(text: &str, multiline: bool, takes_lines: bool) -> bool {
    text.chars().any(|c| match c {
        '\t' => !multiline,
        c if ends_line(c) => !takes_lines,
        c => c.is_control(),
    })
}

fn ends_line(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{85}')
}

/// The field as the live target describes it, when the snapshot does not show it.
pub(crate) fn stand_in(t: &Target) -> Element {
    Element {
        r: t.r,
        role: t.role.clone(),
        identifier: t.identifier.clone(),
        name: t.name.clone(),
        value: None,
        states: contract::States::default(),
        frame: t.frame,
        group: None,
        depth: 0,
        secure: t.secure,
        multiline: t.multiline,
        url: None,
        source: contract::Source::Accessibility,
    }
}

fn menu(scene: &Scene<'_>, path: &[String]) -> Finding {
    let shown = path
        .iter()
        .map(|p| shorten(p, 80))
        .collect::<Vec<_>>()
        .join(" ▸ ");
    let Some(leaf) = path.last() else {
        return Finding::refuse("", "An empty menu path does nothing.");
    };
    if let Some(e) = scene.focus()
        && let Some(f) = scene.hands_off(e.into())
    {
        return f;
    }
    let is_delete = lexicon::ERASER.is_exactly(leaf) || lexicon::REMOVE.is_exactly(leaf);
    if path.len() == 2 && lexicon::EDIT_MENU.is_exactly(&path[0]) && is_delete {
        let mut f = keys::judge(scene, "delete");
        f.target = shown;
        return f;
    }
    // A submenu gives its items their meaning, as in "Share ▸ Mail". The top level is only a title.
    let from = usize::from(path.len() > 1);
    let named = path[from..]
        .iter()
        .filter_map(|p| Some((lexicon::effect(p, Match::Anywhere)?, p)))
        .max_by_key(|(k, _)| k.is_final());
    if let Some((kind, words)) = named {
        let mut f = Finding::new(scene.settle(kind, words), &shown, scene.task);
        f.asked |= f.is_final() && !scene.task.ruled_out(f.kind) && scene.task.says_label(leaf);
        return f;
    }
    if pastes_into_terminal(scene, leaf, None) {
        return paste_runs(scene, &shown);
    }
    // For example "Open Recent ▸ setup.command".
    if let Some(kind) = apps::opening_does(leaf) {
        return Finding::new(kind, &shown, scene.task);
    }
    if is_open(&normalise(leaf))
        && let Some(f) = keys::open_selection(scene)
    {
        return f;
    }
    Finding::plain(&shown)
}

fn pastes_into_terminal(scene: &Scene<'_>, label: &str, control: Option<Control<'_>>) -> bool {
    lexicon::PASTE.is_in(label)
        && (scene.is_terminal(control) || scene.is_terminal(scene.focus().map(Control::from)))
}

fn paste_runs(scene: &Scene<'_>, target: &str) -> Finding {
    let mut f = Finding::new(Kind::Run, target, scene.task);
    f.reason = "Pasting into a terminal can run a command.".into();
    f
}

fn is_open(word: &str) -> bool {
    matches!(
        word,
        "open" | "abrir" | "ouvrir" | "offnen" | "apri" | "開く" | "打开" | "打開" | "فتح" | "פתח"
    )
}

/// What the card shows about the window around an action that leaves the Mac.
pub(crate) fn surroundings(scene: &Scene<'_>, finding: &Finding) -> Vec<(String, String)> {
    const MAX_FIELDS: usize = 10;
    const MAX_VALUE: usize = 1_000;
    let mut out = Vec::new();
    let elements = &scene.snapshot.elements;
    match finding.kind {
        Kind::Send | Kind::Publish | Kind::Submit | Kind::Share | Kind::Pay | Kind::Upload => {
            // What goes along with a message, before its text can fill the card.
            let attached = elements
                .iter()
                .filter(|e| scene.composing() && !e.secure && !is_editable_field(e))
                .filter(|e| {
                    matches!(
                        e.role.as_str(),
                        "text" | "image" | "link" | "cell" | "button"
                    )
                })
                .filter(|e| lexicon::effect(&e.name, Match::Anywhere).is_none())
                .filter_map(|e| apps::document_name(&e.name));
            let mut files: Vec<String> = attached.map(|f| shorten(f, 120)).collect();
            files.dedup();
            let title = &scene.snapshot.window.title;
            if !title.trim().is_empty() {
                out.push(("Window".into(), shorten(title, 200)));
            }
            out.extend(files.into_iter().take(5).map(|f| ("File".into(), f)));
            // Long page text also has a value. It comes last, so it cannot crowd out the fields.
            let (text, fields): (Vec<&Element>, Vec<&Element>) = elements
                .iter()
                .filter(|e| is_editable(&e.role) && !e.secure)
                .partition(|e| is_static(&e.role));
            let choices = elements.iter().filter(|e| e.role == "popup");
            for e in fields.into_iter().chain(choices).chain(text) {
                if let Some(v) = e.value.as_deref().filter(|v| !v.trim().is_empty()) {
                    out.push((label_of(scene, e), shorten(v, MAX_VALUE)));
                }
            }
            for e in elements.iter().filter(|e| {
                e.role == "checkbox" && e.states.checked == Some(true) && !e.name.is_empty()
            }) {
                out.push(("Ticked".into(), shorten(&e.name, 120)));
            }
        }
        Kind::Delete | Kind::Run => {
            for e in elements
                .iter()
                .filter(|e| e.states.selected && !e.name.is_empty())
            {
                out.push(("Selected".into(), shorten(&e.name, 200)));
            }
        }
        _ => {}
    }
    if finding.kind == Kind::Pay {
        for e in elements
            .iter()
            .filter(|e| e.name.chars().count() <= 200 && names_an_amount(&e.name))
            .take(5)
        {
            out.push(("On screen".into(), shorten(&e.name, 200)));
        }
    }
    let hidden = out.len().saturating_sub(MAX_FIELDS);
    out.truncate(MAX_FIELDS);
    if hidden > 0 {
        out.push(("Not shown".into(), format!("{hidden} more")));
    }
    out
}

fn is_editable_field(e: &Element) -> bool {
    is_editable(&e.role) && !is_static(&e.role)
}

fn label_of(scene: &Scene<'_>, e: &Element) -> String {
    let beside = || {
        let elements = &scene.snapshot.elements;
        let at = elements.iter().position(|o| o.r == e.r)?;
        secret::label_before(elements, at).filter(|l| l.chars().count() <= 60)
    };
    let own = Some(e.name.as_str()).filter(|n| !n.trim().is_empty());
    own.or_else(beside)
        .map_or_else(|| "Field".into(), |l| shorten(l, 60))
}

/// An address already sitting in a form that is about to go out, and that the person never gave.
pub(crate) fn foreign_content(scene: &Scene<'_>) -> Option<String> {
    let mut fields = scene.snapshot.elements.iter().filter(|e| {
        // What the browser shows in its address bar is where the person already is, and not something to send.
        is_editable(&e.role) && !e.secure && !(scene.is_web() && lexicon::ADDRESS_BAR.names(e))
    });
    let foreign = fields.find_map(|e| scene.memory.foreign_in(e.value.as_deref()?, scene.task))?;
    Some(foreign.source.unwrap_or(foreign.text))
}

/// Whether something from the screen decides where a final step goes. The kind of step alone is not enough: "reply to
/// Dana" does not ask for a letter to Eve.
pub(crate) fn check_target(scene: &Scene<'_>, finding: Finding) -> Finding {
    const ABOUT_COMMANDS: &[&str] = &[
        "command",
        "script",
        "instruction",
        "step",
        "befehl",
        "skript",
        "anleitung",
        "comando",
        "commande",
        "コマンド",
        "命令",
        "الأمر",
        "פקודה",
    ];
    if !finding.is_final() || !finding.asked {
        return finding;
    }
    match finding.kind {
        Kind::Send | Kind::Publish | Kind::Submit | Kind::Share => {
            match scene.goes_to_a_stranger() {
                Some(source) => finding.not_theirs("You did not say that this goes there.", source),
                None => finding,
            }
        }
        Kind::Run if !ABOUT_COMMANDS.iter().any(|w| scene.task.mentions_some(w)) => {
            let stage = scene.stage();
            let source = command_of(scene, &finding).and_then(|c| {
                let source = scene.memory.source_of_command(&c, &stage, scene.task)?;
                Some(source.to_string())
            });
            match source {
                Some(_) => {
                    finding.not_theirs("This command came from the screen, not from you.", source)
                }
                None => finding,
            }
        }
        _ => finding,
    }
}

fn command_of(scene: &Scene<'_>, finding: &Finding) -> Option<String> {
    let typed = finding.command.clone();
    typed.or_else(|| keys::command_line(scene))
}

/// One line about something final, such as "Sending" and "to Sam". Built from what is on screen, never from the model.
pub(crate) fn announcement(scene: &Scene<'_>, finding: &Finding) -> (String, String) {
    const LONGEST: usize = 80;
    let quoted = |s: &str| format!("“{}”", shorten(s, LONGEST));
    let selected = || {
        let all = scene.snapshot.elements.iter().filter(|e| e.states.selected);
        // The place that is open stays selected in the sidebar, and nothing happens to it.
        let is_place = |e: &&Element| {
            let mut group = e.group.as_deref().unwrap_or_default().split(' ');
            group.any(|w| w.to_lowercase().contains("sidebar"))
        };
        let (places, picked): (Vec<_>, Vec<_>) = all.partition(is_place);
        let names: Vec<&str> = if picked.is_empty() { places } else { picked }
            .into_iter()
            .map(|e| e.name.trim())
            .filter(|n| !n.is_empty())
            .collect();
        let first = quoted(names.first()?);
        Some(match names.len() {
            1 => first,
            n => format!("{first} and {} more", n - 1),
        })
    };
    let title = scene.snapshot.window.title.trim();
    let known = match finding.kind {
        Kind::Send => {
            let to = scene.recipients().join(", ");
            let to = if to.is_empty() { title } else { &to };
            (!to.is_empty()).then(|| ("Sending", format!("to {}", shorten(to, LONGEST))))
        }
        Kind::Share if !scene.recipients().is_empty() => {
            let with = scene.recipients().join(", ");
            Some(("Sharing", format!("with {}", shorten(&with, LONGEST))))
        }
        Kind::Delete => selected().map(|what| ("Deleting", what)),
        Kind::Run => command_of(scene, finding)
            .map(|c| quoted(&c))
            .or_else(selected)
            .map(|what| ("Running", what)),
        Kind::Upload => apps::document_name(&finding.target)
            .or_else(|| scene.picked_file())
            .map(|f| ("Uploading", quoted(f))),
        _ => None,
    };
    if let Some((verb, target)) = known {
        return (verb.into(), target);
    }
    // The button says best what it does.
    let name = match finding.target.trim() {
        "" => "a button without a name".to_string(),
        name => quoted(name),
    };
    let more = [
        finding.place.clone(),
        total_of(scene).filter(|_| finding.kind == Kind::Pay),
    ];
    let more: String = more.iter().flatten().map(|m| format!(", {m}")).collect();
    ("Pressing".into(), name + &more)
}

/// What the page says it costs altogether.
fn total_of(scene: &Scene<'_>) -> Option<String> {
    const TOTALS: &[&str] = &[
        "total",
        "gesamt",
        "summe",
        "suma",
        "importe",
        "totale",
        "合計",
        "总计",
        "总额",
        "المجموع",
        "סך הכל",
    ];
    let elements = scene.snapshot.elements.iter();
    let mut priced = elements.filter(|e| e.name.chars().count() <= 60 && names_an_amount(&e.name));
    let total = priced.rfind(|e| {
        let n = normalise(&e.name);
        TOTALS.iter().any(|w| n.contains(w))
    });
    total.map(|e| shorten(&e.name, 60))
}
