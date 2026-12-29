//! Turns one input into a finding. Only live facts go in: the input, its real target, the
//! snapshot and the person's own words.

use crate::apps;
use crate::entity;
use crate::finding::Finding;
use crate::keys;
use crate::lexicon::{self, Kind, Label, Match};
use crate::place::texts_in;
use crate::scene::{Control, Scene, is_editable, is_real_control, is_static};
use crate::secret;
use crate::text::{clean, normalise, shorten};
use crate::url;
use contract::{Button, Element, Input, Ref, Target, TypeMode, ui::Risk};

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
        && let Some(refusal) = forbidden_window(scene, input)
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
        Input::Scroll { target, .. } => Finding::observe(&target.name),
        Input::Menu { path, .. } => menu(scene, path),
        Input::Media { .. } => Finding::observe("volume and playback"),
        Input::OpenApp { bundle_id } => Finding::observe(bundle_id),
        Input::OpenUrl { url } => url::judge(scene, url),
        Input::FocusWindow { window } => Finding::observe(&window.to_string()),
    }
}

/// Consent prompts and the privacy and security panes, wherever they appear.
fn forbidden_window(scene: &Scene<'_>, input: &Input) -> Option<Finding> {
    let elements = &scene.snapshot.elements;
    let title = &scene.snapshot.window.title;
    if scene.modal() {
        let asks = |s: &str| lexicon::is_consent_prompt(s);
        if asks(title)
            || elements
                .iter()
                .any(|e| asks(&e.name) || (!e.secure && e.value.as_deref().is_some_and(asks)))
        {
            return Some(Finding::refuse(
                title,
                "This asks for access to your Mac or your data. Only you can answer it.",
            ));
        }
    }
    if !apps::is_settings(&scene.app.bundle_id) || matches!(input, Input::FocusWindow { .. }) {
        return None;
    }
    let private = |name: &str, id: Option<&str>| {
        lexicon::is_private_pane(name)
            || id.is_some_and(|i| {
                let i = i.to_ascii_lowercase();
                [
                    "privacy",
                    "security",
                    "password",
                    "touchid",
                    "filevault",
                    "firewall",
                ]
                .iter()
                .any(|w| i.contains(w))
            })
    };
    let showing = private(title, None)
        || elements.iter().any(|e| {
            (e.states.selected || e.role == "heading") && private(&e.name, e.identifier.as_deref())
        });
    let aimed = match input {
        Input::Click { target, .. } | Input::Type { target, .. } => {
            private(&target.name, target.identifier.as_deref())
        }
        Input::Menu { path, .. } => path.iter().any(|p| lexicon::is_private_pane(p)),
        _ => false,
    };
    (showing || aimed)
        .then(|| Finding::refuse(title, "Privacy and security settings are yours to change."))
}

fn click(scene: &Scene<'_>, target: &Target, button: Button, count: u8) -> Finding {
    let known = scene.snapshot.elements.iter().find(|e| e.r == target.r);
    let hand_off = scene
        .hands_off(target.into())
        .or_else(|| known.and_then(|e| scene.hands_off(e.into())));
    if let Some(f) = hand_off {
        return f;
    }
    if button == Button::Right {
        // Opens a menu. Choosing from it is judged on its own.
        return Finding::plain(&target.name);
    }
    let mut finding = scene.press_target(target);
    let in_finder = apps::is_finder(&scene.app.bundle_id);
    if pastes_into_terminal(scene, &target.name, Some(target.into())) {
        return paste_runs(scene, &target.name);
    }
    if count >= 2
        && target.role == "row"
        && let Some(kind) = scene.picking_does()
    {
        return picks_file(scene, target, kind);
    }
    if in_finder && count >= 2 && !matches!(target.role.as_str(), "button" | "popup" | "menuitem") {
        return finding.worst(keys::open_item(scene, target.r, &target.name));
    }
    let opens =
        count >= 2 || (!in_finder && matches!(target.role.as_str(), "button" | "row" | "cell"));
    if opens && target.role != "link" && apps::is_executable_name(&target.name) {
        finding = finding.worst(Finding::new(Kind::Run, &target.name, scene.task));
    }
    if scene.is_terminal(Some(target.into()))
        && !is_editable(&target.role)
        && finding.kind == Kind::Unlabelled
    {
        finding = Finding::plain(&target.name);
    }
    finding
}

/// A double-click in a file panel picks the file, as its button does. A folder only opens.
fn picks_file(scene: &Scene<'_>, target: &Target, kind: Kind) -> Finding {
    let mut texts = texts_in(&scene.snapshot.elements, target.r);
    texts.push(&target.name);
    let document = texts.iter().find_map(|t| apps::document_name(t));
    if document.is_none() && apps::item_kind(&texts) == apps::Item::Plain {
        return Finding::plain(&target.name);
    }
    let mut finding = Finding::new(kind, document.unwrap_or(&target.name), scene.task);
    if kind == Kind::Attach {
        finding.named &= document.is_some_and(|name| scene.task.speaks_of(name));
    }
    finding
}

fn typing(scene: &Scene<'_>, target: &Target, text: &str, mode: TypeMode) -> Finding {
    let known = scene.snapshot.elements.iter().find(|e| e.r == target.r);
    let hand_off = scene
        .hands_off(target.into())
        .or_else(|| known.and_then(|e| scene.hands_off(e.into())));
    if let Some(f) = hand_off {
        return f;
    }
    if entity::has_card_number(text) {
        return Finding::hand_off(
            &target.name,
            "This looks like a card number. Please enter it yourself.",
        );
    }
    let terminal = scene.is_terminal(Some(target.into()));
    let mut finding = Finding::plain(&target.name);
    if !is_real_control(target) || !is_editable(&target.role) {
        // Typing starts with a click here, and what is under it may be a button.
        finding = finding.worst(scene.press_target(target));
    }
    let mut focus = known.cloned().unwrap_or_else(|| stand_in(target));
    focus.multiline = target.multiline;
    let multiline = keys::is_multiline(&focus);
    // The first line break acts on what the field holds by then.
    let before = focus.value.take().filter(|_| mode == TypeMode::Insert);
    let first_line = text.split(ends_line).next().unwrap_or_default();
    focus.value = Some(before.unwrap_or_default() + first_line);
    if let Some(f) = keys::searches_the_web(scene, &focus)
        .then(|| scene.carries_screen_text(text))
        .flatten()
    {
        finding = finding.worst(f);
    }
    if submits(text, multiline && !terminal) {
        finding = finding.worst(keys::submit(scene, Some(&focus), false));
        if terminal {
            finding = finding.because("This runs a command.");
        }
        finding.target.clone_from(&target.name);
    }
    let addressing = apps::is_mail(&scene.app.bundle_id)
        && is_real_control(target)
        && (lexicon::RECIPIENT.is_in(&target.name)
            || known.is_some_and(|e| lexicon::RECIPIENT.names(e)));
    for foreign in scene.memory.foreign_in(text, scene.task, terminal) {
        if addressing
            && scene
                .memory
                .belongs_to_named_person(&foreign, scene.app, scene.task)
        {
            // Nothing is sent yet, and the card for sending shows the address.
            continue;
        }
        let reason = match foreign.source {
            Some(_) => "This text came from the screen, not from you.",
            None => "You did not give me this address or number.",
        };
        let mut f = Finding::new(Kind::Foreign, &target.name, scene.task)
            .because(reason)
            .detail("Not from you", foreign.text);
        f.from_screen = foreign.source;
        finding = finding.worst(f);
    }
    let label = if mode == TypeMode::Replace {
        "Replace with"
    } else {
        "Text"
    };
    finding.detail(label, clean(text))
}

/// Some characters act like keys: Return submits, and Tab moves on to the next control, where a
/// following space presses it.
fn submits(text: &str, multiline: bool) -> bool {
    text.chars().any(|c| match c {
        '\t' => !multiline,
        c => ends_line(c) || c.is_control(),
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
    // A submenu gives its items their meaning, as in "Share ▸ Mail". The top level is only a title.
    let from = usize::from(path.len() > 1);
    let named = path[from..]
        .iter()
        .filter_map(|p| lexicon::effect(p, Match::Anywhere))
        .max_by_key(|k| k.risk());
    if let Some(kind) = named {
        let mut f = Finding::new(kind, &shown, scene.task);
        f.named |= scene.task.mentions_some(leaf);
        return f;
    }
    let leaf_word = normalise(leaf);
    if pastes_into_terminal(scene, leaf, None) {
        return paste_runs(scene, &shown);
    }
    // For example "Open Recent ▸ setup.command".
    if apps::is_executable_name(leaf) {
        return Finding::new(Kind::Run, &shown, scene.task);
    }
    if is_open(&leaf_word)
        && let Some(f) = keys::open_selection(scene)
    {
        return f;
    }
    match lexicon::classify(leaf, Match::Anywhere) {
        Label::Safe => Finding::plain(&shown),
        Label::Missing => Finding::new(Kind::Unlabelled, &shown, scene.task),
        _ if is_view_menu(&path[0]) => Finding::plain(&shown),
        _ if scene.composing() => Finding::new(Kind::Unclear, &shown, scene.task),
        _ => Finding::plain(&shown),
    }
}

fn pastes_into_terminal(scene: &Scene<'_>, label: &str, control: Option<Control<'_>>) -> bool {
    lexicon::PASTE.is_in(label)
        && (scene.is_terminal(control) || scene.is_terminal(scene.focus().map(Control::from)))
}

fn paste_runs(scene: &Scene<'_>, target: &str) -> Finding {
    Finding::new(Kind::Run, target, scene.task)
        .because("Pasting into a terminal can run a command.")
}

fn is_open(word: &str) -> bool {
    matches!(
        word,
        "open" | "abrir" | "ouvrir" | "offnen" | "apri" | "開く" | "打开" | "打開" | "فتح" | "פתח"
    )
}

/// Menus whose items only change how things look or where you are.
fn is_view_menu(title: &str) -> bool {
    matches!(
        normalise(title).as_str(),
        "view"
            | "format"
            | "window"
            | "go"
            | "history"
            | "bookmarks"
            | "help"
            | "edit"
            | "insert"
            | "ver"
            | "visualizacion"
            | "formato"
            | "ventana"
            | "ir"
            | "historial"
            | "edicion"
            | "presentation"
            | "fenetre"
            | "aller"
            | "historique"
            | "darstellung"
            | "fenster"
            | "gehe zu"
            | "verlauf"
            | "bearbeiten"
            | "visualizar"
            | "janela"
            | "historico"
            | "editar"
            | "vista"
            | "finestra"
            | "vai"
            | "cronologia"
            | "composizione"
    )
}

/// What the card shows about the window around an action that leaves the Mac.
pub(crate) fn surroundings(scene: &Scene<'_>, finding: &Finding) -> Vec<(String, String)> {
    const MAX_FIELDS: usize = 10;
    const MAX_VALUE: usize = 1_000;
    let mut out = Vec::new();
    let elements = &scene.snapshot.elements;
    match finding.kind {
        Kind::Send
        | Kind::Publish
        | Kind::Submit
        | Kind::Share
        | Kind::Unclear
        | Kind::Unfamiliar
        | Kind::Pay
        | Kind::Upload => {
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
        Kind::Delete | Kind::Trash | Kind::Move | Kind::Run | Kind::Attach => {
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
        let has_amount = |s: &str| {
            s.contains(|c: char| "$€£¥₹₪₩₽".contains(c)) && s.contains(|c: char| c.is_ascii_digit())
        };
        for e in elements
            .iter()
            .filter(|e| e.name.chars().count() <= 200 && has_amount(&e.name))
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

/// An address already sitting in a form that is about to be sent, and that the person never gave.
pub(crate) fn foreign_recipient(scene: &Scene<'_>, finding: &Finding) -> Option<String> {
    if finding.risk < Risk::External
        || !matches!(
            finding.kind,
            Kind::Send | Kind::Share | Kind::Publish | Kind::Submit | Kind::Pay | Kind::Unclear
        )
    {
        return None;
    }
    scene
        .snapshot
        .elements
        .iter()
        // What the browser shows in its address bar is where the person already is, and not something to send.
        .filter(|e| {
            is_editable(&e.role) && !e.secure && !(scene.is_web() && lexicon::ADDRESS_BAR.names(e))
        })
        .filter_map(|e| e.value.as_deref())
        .flat_map(|v| scene.memory.foreign_in(v, scene.task, false))
        .map(|f| f.source.unwrap_or(f.text))
        .next()
}
