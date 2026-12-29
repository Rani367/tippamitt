//! Reads the real target and its surroundings, and decides what pressing it would do.

use crate::apps;
use crate::entity;
use crate::finding::Finding;
use crate::lexicon::{self, Kind, Label, Match};
use crate::origin::Memory;
use crate::place::{on_one_line, place_of, texts_in};
use crate::secret;
use crate::task::Task;
use crate::text::{clean, has_phrase, identifier_words, normalise};
use crate::url;
use contract::{AppInfo, Element, Point, Rect, Ref, Snapshot, Source, Target, ui::Risk};
use std::cell::OnceCell;

/// How far, in points, a neighbour still counts as near.
const NEAR: f64 = 220.0;
/// How far, in tree order, a neighbour without a position still counts as near.
const NEAR_IN_TREE: usize = 8;
/// Longer text is content, not the name of a field.
const FIELD_NAME: usize = 60;

pub(crate) struct Scene<'a> {
    pub app: &'a AppInfo,
    pub snapshot: &'a Snapshot,
    pub task: &'a Task,
    pub memory: &'a Memory,
    /// The person chose "always allow" for this app.
    pub trusted: bool,
    /// The agent has typed on the web page in front during this task.
    pub typed_here: bool,
    /// The list of choices that the agent has just opened, and nothing else since.
    pub choosing: Option<Ref>,
    composing: OnceCell<bool>,
    paying: OnceCell<bool>,
    /// Effect named by each element, in snapshot order. Dialog checks look at every pair.
    effects: Vec<OnceCell<Option<Kind>>>,
}

/// A control as macOS reports it, from either a live target or the snapshot.
#[derive(Clone, Copy)]
pub(crate) struct Control<'a> {
    pub r: Ref,
    pub role: &'a str,
    pub name: &'a str,
    pub identifier: Option<&'a str>,
    pub group: Option<&'a str>,
    pub frame: Option<Rect>,
    /// Found by sight: `name` is the model's own description and must not lower the risk.
    pub sighted: Option<Point>,
    pub secure: bool,
    /// Where a link leads.
    pub url: Option<&'a str>,
    /// What a list of choices is set to. A button that opens a menu of actions has no such value.
    pub choice: Option<&'a str>,
    /// `name` is the text beside a control that has no name of its own.
    pub borrowed: bool,
}

impl<'a> From<&'a Element> for Control<'a> {
    fn from(e: &'a Element) -> Self {
        Self {
            r: e.r,
            role: &e.role,
            name: &e.name,
            identifier: e.identifier.as_deref(),
            group: e.group.as_deref(),
            frame: e.frame,
            sighted: None,
            secure: e.secure,
            url: e.url.as_deref().filter(|_| e.role == "link"),
            choice: e
                .value
                .as_deref()
                .filter(|v| e.role == "popup" && !v.trim().is_empty()),
            borrowed: false,
        }
    }
}

impl<'a> From<&'a Target> for Control<'a> {
    fn from(t: &'a Target) -> Self {
        Self {
            r: t.r,
            role: &t.role,
            name: &t.name,
            identifier: t.identifier.as_deref(),
            group: None,
            frame: t.frame,
            sighted: t.point.filter(|_| !is_real_control(t)),
            secure: t.secure,
            url: None,
            choice: None,
            borrowed: false,
        }
    }
}

pub(crate) fn is_editable(role: &str) -> bool {
    matches!(
        role,
        "field"
            | "textfield"
            | "textarea"
            | "text"
            | "combobox"
            | "searchfield"
            | "search"
            | "editor"
    )
}

/// Roles whose name is content rather than a command, so only an exact label counts.
fn is_content(role: &str) -> bool {
    is_editable(role)
        || matches!(
            role,
            "row"
                | "cell"
                | "column"
                | "tab"
                | "list"
                | "listitem"
                | "option"
                | "table"
                | "outline"
                | "heading"
                | "label"
                | "statictext"
                | "radio"
                | "slider"
                | "stepper"
                | "scrollbar"
                | "scrollarea"
                | "window"
                | "treeitem"
                | "disclosure"
                | "progress"
        )
}

/// Words to read. Pages also build buttons from them.
pub(crate) fn is_static(role: &str) -> bool {
    matches!(role, "text" | "heading" | "label" | "statictext")
}

/// Controls that say themselves what a click on them does. A container or a line of text under the
/// pointer says nothing about what is drawn there.
fn is_operable(role: &str) -> bool {
    is_toggle(role)
        || matches!(
            role,
            "button" | "link" | "menuitem" | "popup" | "tab" | "field"
        )
}

/// Accessibility knows this control by name or as nameless. Words read from a picture are confirmed too, but they do
/// not say whether they are a button.
pub(crate) fn is_real_control(t: &Target) -> bool {
    t.point.is_none() || (t.confirmed_name && is_operable(&t.role))
}

pub(crate) fn is_toggle(role: &str) -> bool {
    matches!(role, "checkbox" | "switch" | "toggle" | "radio")
}

/// Belongs to a sheet or dialog that lies over its window. Only macOS makes such groups.
fn is_in_sheet(e: &Element) -> bool {
    e.group.as_deref().is_some_and(|g| {
        let kind = g.split(' ').next().unwrap_or_default();
        matches!(kind, "sheet" | "dialog" | "alert")
    })
}

/// A field that only a message has. "To" alone may also be a place.
fn is_part_of_a_message(e: &Element) -> bool {
    const PARTS: &[&str] = &[
        "compose",
        "recipient",
        "recipients",
        "message",
        "reply",
        "comment",
        "to field",
        "subject",
    ];
    let words = e.identifier.as_deref().map(identifier_words);
    (lexicon::COMPOSE_FIELD.is_in(&e.name) && !lexicon::DESTINATION.is_exactly(&e.name))
        || words.is_some_and(|id| PARTS.iter().any(|w| has_phrase(&id, w)))
}

fn is_prose(role: &str) -> bool {
    matches!(
        role,
        "text"
            | "heading"
            | "label"
            | "statictext"
            | "cell"
            | "row"
            | "window"
            | "dialog"
            | "sheet"
            | "group"
    )
}

impl<'a> Scene<'a> {
    pub fn new(
        app: &'a AppInfo,
        snapshot: &'a Snapshot,
        task: &'a Task,
        memory: &'a Memory,
        trusted: bool,
        typed_here: bool,
        choosing: Option<Ref>,
    ) -> Self {
        let effects = vec![OnceCell::new(); snapshot.elements.len()];
        Self {
            app,
            snapshot,
            task,
            memory,
            trusted,
            typed_here,
            choosing,
            composing: OnceCell::new(),
            paying: OnceCell::new(),
            effects,
        }
    }

    pub fn focus(&self) -> Option<&'a Element> {
        let elements = &self.snapshot.elements;
        self.snapshot
            .focus
            .and_then(|r| elements.iter().find(|e| e.r == r))
            .or_else(|| elements.iter().find(|e| e.states.focused))
    }

    pub fn modal(&self) -> bool {
        self.snapshot.window.modal
            || self
                .snapshot
                .elements
                .iter()
                .any(|e| matches!(e.role.as_str(), "sheet" | "dialog" | "alert"))
    }

    pub fn is_web(&self) -> bool {
        apps::is_browser(&self.app.bundle_id)
    }

    /// Terminal apps, and terminal panes inside editors.
    pub fn is_terminal(&self, control: Option<Control<'_>>) -> bool {
        let pane = |c: Control<'_>| {
            let text = format!(
                "{} {} {}",
                c.name,
                c.identifier.map(identifier_words).unwrap_or_default(),
                c.group.unwrap_or_default()
            );
            let n = normalise(&text);
            [
                "terminal",
                "xterm",
                "shell",
                "zsh",
                "bash",
                "repl",
                "console",
                "powershell",
            ]
            .iter()
            .any(|w| has_phrase(&n, w))
        };
        apps::is_terminal(&self.app.bundle_id)
            || (apps::is_developer_tool(&self.app.bundle_id) && control.is_some_and(pane))
    }

    fn element(&self, r: Ref) -> Option<&'a Element> {
        self.snapshot.elements.iter().find(|e| e.r == r)
    }

    /// The smallest known element under a point.
    fn element_at(&self, p: Point) -> Option<&'a Element> {
        let area = |e: &&Element| e.frame.map_or(f64::MAX, |f| f.w * f.h);
        self.snapshot
            .elements
            .iter()
            .filter(|e| e.frame.is_some_and(|f| f.contains(p)))
            .min_by(|a, b| area(a).total_cmp(&area(b)))
    }

    /// Neighbours of a control: everything in a dialog, otherwise the same group or close by.
    fn near(&self, c: Control<'_>) -> Vec<(usize, &'a Element)> {
        let elements = &self.snapshot.elements;
        let index = elements.iter().position(|e| e.r == c.r);
        let group = c
            .group
            .or_else(|| index.and_then(|i| elements[i].group.as_deref()));
        let at = c.sighted.or_else(|| c.frame.map(|f| f.center()));
        let whole_window = self.modal() || (index.is_none() && at.is_none());
        elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.r != c.r)
            .filter(|(i, e)| {
                let close = match (at, e.frame) {
                    (Some(p), Some(f)) => distance(p, f) <= NEAR,
                    _ => index.is_some_and(|me| me.abs_diff(*i) <= NEAR_IN_TREE),
                };
                whole_window || close || (group.is_some() && e.group.as_deref() == group)
            })
            .collect()
    }

    /// The window is being used to write to someone.
    pub fn composing(&self) -> bool {
        *self.composing.get_or_init(|| {
            let to = |e: &Element| lexicon::COMPOSE_FIELD.is_in(&e.name);
            self.any_field(is_part_of_a_message) || (self.any_field(to) && !self.is_journey())
        })
    }

    fn paying(&self) -> bool {
        *self
            .paying
            .get_or_init(|| self.any_field(|e| lexicon::CODE_OR_CARD.is_in(&e.name)))
    }

    /// "From" and "To" are places here, as in a train search, and not the ends of a message or of a payment.
    fn is_journey(&self) -> bool {
        let id = &self.app.bundle_id;
        let writes = apps::is_mail(id) || apps::is_chat(id);
        if writes || self.paying() || self.any_field(is_part_of_a_message) {
            return false;
        }
        let elements = &self.snapshot.elements;
        let to_fill_in = |e: &&Element| is_editable(&e.role) && !is_static(&e.role);
        let ends: Vec<&Element> = elements
            .iter()
            .filter(to_fill_in)
            .filter(|e| {
                lexicon::ORIGIN.is_exactly(&e.name) || lexicon::DESTINATION.is_exactly(&e.name)
            })
            .collect();
        let has = |p: &lexicon::Phrases| ends.iter().any(|e| p.is_exactly(&e.name));
        let more = elements
            .iter()
            .filter(to_fill_in)
            .any(|e| e.multiline || lexicon::AMOUNT.is_in(&e.name));
        let sends = |e: &Element| {
            e.role == "button"
                && !self.is_browser_bar(e)
                && self
                    .press_words(e)
                    .is_some_and(|k| k.risk() >= Risk::External)
        };
        let looks_up = |e: &Element| {
            e.role == "button" && !self.is_browser_bar(e) && lexicon::is_lookup(&e.name)
        };
        has(&lexicon::ORIGIN)
            && has(&lexicon::DESTINATION)
            && !more
            && !ends.iter().any(|end| self.beside(end).any(sends))
            && ends.iter().any(|end| self.beside(end).any(looks_up))
    }

    /// Effect that a control's own name or identifier states.
    fn press_words(&self, e: &Element) -> Option<Kind> {
        lexicon::effect(&e.name, Match::Anywhere)
            .into_iter()
            .chain(self.identifier_effect(e.identifier.as_deref()))
            .max_by_key(|k| k.risk())
    }

    /// Elements within reach of this one, whatever else is in the window.
    fn beside(&self, e: &Element) -> impl Iterator<Item = &'a Element> {
        let elements = &self.snapshot.elements;
        let index = elements.iter().position(|o| o.r == e.r);
        let at = e.frame.map(|f| f.center());
        elements.iter().enumerate().filter_map(move |(i, o)| {
            let close = match (at, o.frame) {
                (Some(p), Some(f)) => distance(p, f) <= NEAR,
                _ => index.is_some_and(|me| me.abs_diff(i) <= NEAR_IN_TREE),
            };
            (close && index != Some(i)).then_some(o)
        })
    }

    /// Return in this field presses a button that only looks something up, because the form asks for a journey and has
    /// nothing else to press.
    pub fn only_looks_up(&self, e: &Element) -> bool {
        let is_end =
            lexicon::ORIGIN.is_exactly(&e.name) || lexicon::DESTINATION.is_exactly(&e.name);
        let mut buttons = self
            .beside(e)
            .filter(|b| b.role == "button" && !self.is_browser_bar(b));
        is_end
            && self.is_journey()
            && buttons.all(|b| {
                self.press_words(b).is_none()
                    && lexicon::classify(&b.name, Match::Anywhere) == Label::Safe
            })
    }

    /// Toolbar, bookmarks and tabs belong to the browser and not to the page: they stand near the address bar and
    /// above everything that the page itself reports.
    fn is_browser_bar(&self, e: &Element) -> bool {
        const DEPTH: f64 = 100.0;
        let of_page = |e: &Element| e.group.as_deref().is_some_and(|g| g.starts_with("page"));
        let elements = &self.snapshot.elements;
        let bar = elements
            .iter()
            .find(|b| is_editable(&b.role) && lexicon::ADDRESS_BAR.names(b));
        let Some((bar, at)) = bar.and_then(|b| b.frame).zip(e.frame) else {
            return false;
        };
        let page = elements
            .iter()
            .filter(|e| of_page(e))
            .filter_map(|e| e.frame);
        let top = page.map(|f| f.y).fold(f64::INFINITY, f64::min);
        self.is_web() && !of_page(e) && at.y + at.h <= top && (at.y - bar.y).abs() <= DEPTH
    }

    fn any_field(&self, test: impl Fn(&Element) -> bool) -> bool {
        self.snapshot
            .elements
            .iter()
            .any(|e| is_editable(&e.role) && e.name.chars().count() <= FIELD_NAME && test(e))
    }

    /// Something risky close to the control, if any.
    pub fn danger_near(&self, c: Control<'_>) -> Option<Kind> {
        let external = |k: &Kind| k.risk() >= Risk::External;
        if self.composing() {
            return Some(Kind::Send);
        }
        if self.paying() {
            return Some(Kind::Pay);
        }
        let title = &self.snapshot.window.title;
        let title_speaks = self.modal() || normalise(title).split(' ').count() <= 4;
        if let Some(k) = title_speaks
            .then(|| lexicon::effect(title, Match::Anywhere))
            .flatten()
            .filter(external)
        {
            return Some(k);
        }
        self.near(c)
            .into_iter()
            .find_map(|(i, e)| *self.effects[i].get_or_init(|| self.effect_shown_by(e)))
    }

    /// An effect that cannot be undone, named by an element's label, text or identifier. Names of places, files and
    /// fields are content: "Wallet & Apple Pay" in a sidebar pays nothing, and "Add Video Call" waits for an address.
    fn effect_shown_by(&self, e: &Element) -> Option<Kind> {
        if is_editable(&e.role) && !is_static(&e.role) || comes_to_the_person(e.into()) {
            return None;
        }
        let how = if is_content(&e.role) && !is_static(&e.role) {
            Match::Whole
        } else {
            Match::Anywhere
        };
        let modal = self.modal();
        let prose = is_prose(&e.role);
        let speaks = !prose || modal || e.name.chars().count() <= 120;
        let by_name = speaks.then(|| lexicon::effect(&e.name, how)).flatten();
        let by_value = (prose && modal)
            .then(|| lexicon::effect(e.value.as_deref()?, Match::Anywhere))
            .flatten();
        let by_id = (!is_content(&e.role))
            .then(|| self.identifier_effect(e.identifier.as_deref()))
            .flatten();
        [by_name, by_value, by_id]
            .into_iter()
            .flatten()
            .find(|k| k.risk() >= Risk::External)
    }

    fn identifier_effect(&self, identifier: Option<&str>) -> Option<Kind> {
        lexicon::identifier_effect(&identifier_words(identifier?))
    }

    /// What clicking this target would do. Looks at both the live target and what the snapshot
    /// shows in the same place, and keeps the worse answer.
    pub fn press_target(&self, target: &Target) -> Finding {
        let live = Control::from(target);
        let known = match (live.sighted, target.point) {
            (Some(p), _) => self.element_at(p),
            (None, Some(p)) => self
                .element(target.r)
                .or_else(|| self.element_at(p).filter(|e| is_operable(&e.role))),
            (None, None) => self.element(target.r),
        };
        let Some(known) = known else {
            return self.press(live);
        };
        let vouches = is_operable(&known.role)
            && known.source == Source::Accessibility
            && !known.name.trim().is_empty();
        let mut known = Control::from(known);
        known.secure |= target.secure;
        if live.sighted.is_some() {
            // The real element under the point speaks for itself. The model's name can only add risk.
            let claimed = self.press(live);
            let real = self.press(known);
            return if vouches && claimed.risk < Risk::External {
                real
            } else {
                claimed.worst(real)
            };
        }
        self.press(Control {
            group: known.group,
            url: known.url,
            choice: known.choice,
            ..live
        })
        .worst(self.press(known))
    }

    /// What activating this control would do.
    pub fn press(&self, c: Control<'_>) -> Finding {
        // Such a link runs a script of the page, exactly like a button.
        let c = match c.url {
            Some(u) if url::is_script(u) => Control {
                role: "button",
                url: None,
                ..c
            },
            _ => c,
        };
        let c = match self.label_of(c) {
            Some(label) => Control {
                name: label,
                borrowed: true,
                ..c
            },
            None => c,
        };
        if let Some(f) = self.hands_off(c) {
            return f;
        }
        if self.only_gets_ready(c) {
            return Finding::plain(c.name);
        }
        let content = is_content(c.role) && c.sighted.is_none() && !self.acts_as_button(c);
        let how = if content {
            Match::Whole
        } else {
            Match::Anywhere
        };
        let by_id = if content && !is_toggle(c.role) {
            None
        } else {
            self.identifier_effect(c.identifier)
        };
        let label = match self.classify(c.name, how) {
            // A mailbox called "Trash" or a tab called "Archive" is a place, not an action.
            Label::Effect(k) if content && k.risk() < Risk::External => Label::Unknown,
            label => label,
        };
        let kind = match (label, by_id) {
            (Label::Effect(a), Some(b)) if b.risk() > a.risk() => b,
            (Label::Effect(a), _) => a,
            (_, Some(b)) => b,
            _ => self.unproven(c, label, content),
        };
        let kind = match kind {
            Kind::Send if comes_to_the_person(c) && by_id.is_none_or(|k| k == Kind::Send) => {
                Kind::Setting
            }
            // A web page cannot install anything. It saves what was filled in.
            Kind::Install
                if c.sighted.is_none() && self.is_web() && is_update(c.name) && by_id.is_none() =>
            {
                if self.is_beside_a_quantity(c) {
                    Kind::Basket
                } else {
                    Kind::Submit
                }
            }
            kind => kind,
        };
        let kind = self.at_stake(c, kind).unwrap_or(kind);
        let mut finding = Finding::new(kind, c.name, self.task);
        if kind == Kind::Create && self.is_web() {
            finding.named = self.task.names_in_so_many_words(kind);
        }
        finding.named |= c.sighted.is_none() && self.task.mentions_some(c.name);
        if kind == Kind::Attach {
            finding.named &= self
                .picked_file()
                .is_some_and(|name| self.task.speaks_of(name));
        }
        if let Some(f) = self.follows_address(c) {
            finding = finding.worst(f);
        }
        finding
    }

    /// A click here is not an action yet, whatever the name says. The name of a field is what it asks for: "Email" waits
    /// for an address and sends nothing. The same goes for a list of choices and a box to tick under such a name, and a
    /// row in the settings, such as "AirDrop", only opens its page.
    fn only_gets_ready(&self, c: Control<'_>) -> bool {
        if c.sighted.is_some() {
            return false;
        }
        let is_to_fill_in = is_editable(c.role) && !is_static(c.role);
        let asks_for_a_thing = (is_toggle(c.role) || c.choice.is_some())
            && lexicon::THING.is_exactly(c.name)
            && c.identifier
                .is_none_or(|id| self.identifier_effect(Some(id)).is_none());
        let is_a_page = c.role == "row" && apps::is_settings(&self.app.bundle_id) && !self.modal();
        is_to_fill_in || asks_for_a_thing || is_a_page
    }

    /// The word on a button can be harmless and what it agrees to is not: "Archive" under "All versions will be deleted for
    /// good", or "Add" in a sheet called "Add People".
    fn at_stake(&self, c: Control<'_>, kind: Kind) -> Option<Kind> {
        use Kind::*;
        if is_toggle(c.role) {
            return (kind == Setting && lexicon::OPENS_UP.is_in(c.name)).then_some(Grant);
        }
        if !matches!(kind, Save | Move | Trash | Create | Close | Commit) {
            return None;
        }
        // "Save" is the way out of a dialog that warns of losing changes, and a print panel can save a file.
        let expected = |k: &Kind| matches!((kind, k), (Save | Close, Discard) | (Save, Print));
        self.dialog_says().filter(|k| !expected(k)).or_else(|| {
            let shares = |k: &Kind| *k == Share;
            let title = &self.snapshot.window.title;
            (kind == Create)
                .then(|| lexicon::effect(title, Match::Anywhere).filter(shares))
                .flatten()
        })
    }

    /// What cannot be undone and the dialog in front speaks of, in its title or its text. Lists of files in it do not
    /// count, and neither does the window behind.
    fn dialog_says(&self) -> Option<Kind> {
        if !self.modal() {
            return None;
        }
        let elements = &self.snapshot.elements;
        let has_sheet = elements.iter().any(is_in_sheet);
        let texts = elements
            .iter()
            .filter(|e| !has_sheet || is_in_sheet(e))
            .filter(|e| {
                is_static(&e.role) || matches!(e.role.as_str(), "sheet" | "dialog" | "alert")
            })
            .filter(|e| place_of(elements, e.r).is_none_or(|p| p.row.is_none()))
            .flat_map(|e| [Some(e.name.as_str()), e.value.as_deref()])
            .flatten();
        std::iter::once(self.snapshot.window.title.as_str())
            .chain(texts)
            .filter_map(lexicon::consequence)
            .next()
    }

    /// What the label says, with the words that are harmless in this app only.
    fn classify(&self, name: &str, how: Match) -> Label {
        match lexicon::classify(name, how) {
            Label::Unknown
                if apps::is_mail(&self.app.bundle_id) && lexicon::is_harmless_in_mail(name) =>
            {
                Label::Safe
            }
            label => label,
        }
    }

    /// The text beside a control without a name, as in System Settings, where a person reads it as the name. On pages
    /// the words of a checkbox follow it, so there the text before it proves nothing.
    fn label_of(&self, c: Control<'_>) -> Option<&'a str> {
        let labelled = matches!(c.role, "popup" | "combobox" | "slider" | "stepper")
            || (is_toggle(c.role) && !self.is_web());
        if !labelled || c.sighted.is_some() || !c.name.trim().is_empty() {
            return None;
        }
        let elements = &self.snapshot.elements;
        let i = elements.iter().position(|e| e.r == c.r)?;
        let label = secret::label_before(elements, i)?;
        let before = &elements[i - 1];
        let short = !label.trim().is_empty() && label.chars().count() <= 40;
        (short && on_one_line(before, &elements[i]) != Some(false)).then_some(label)
    }

    /// "Update" next to how many, on a page that calls itself a basket.
    fn is_beside_a_quantity(&self, c: Control<'_>) -> bool {
        let elements = &self.snapshot.elements;
        let Some(me) = self.element(c.r) else {
            return false;
        };
        let is_basket = lexicon::BASKET.is_in(&self.snapshot.window.title)
            || elements
                .iter()
                .any(|e| e.role == "heading" && lexicon::BASKET.is_in(&e.name));
        is_basket
            && !self.paying()
            && elements.iter().any(|e| {
                is_editable(&e.role)
                    && !is_static(&e.role)
                    && lexicon::QUANTITY.is_in(&e.name)
                    && on_one_line(e, me) == Some(true)
            })
    }

    /// The document that is selected in an open file panel.
    fn picked_file(&self) -> Option<&'a str> {
        let mut selected = self.snapshot.elements.iter().filter(|e| e.states.selected);
        selected.find_map(|e| {
            let mut texts = texts_in(&self.snapshot.elements, e.r).into_iter();
            texts.find_map(apps::document_name)
        })
    }

    /// What picking a file does here, if a file panel is open.
    pub fn picking_does(&self) -> Option<Kind> {
        let id = &self.app.bundle_id;
        let panel = self.modal()
            && self
                .snapshot
                .elements
                .iter()
                .any(|e| e.role == "button" && lexicon::FILE_CHOICE.is_exactly(&e.name));
        if panel && (self.is_web() || apps::is_chat(id)) {
            Some(Kind::Upload)
        } else {
            (panel && apps::is_mail(id)).then_some(Kind::Attach)
        }
    }

    /// Short text that reads like a command. Pages draw buttons this way, and Accessibility then
    /// reports nothing but the words.
    fn acts_as_button(&self, c: Control<'_>) -> bool {
        const LONGEST_COMMAND: usize = 6;
        if !is_static(c.role) || c.name.split_whitespace().count() > LONGEST_COMMAND {
            return false;
        }
        match lexicon::classify(c.name, Match::Anywhere) {
            Label::Effect(k) => k.risk() >= Risk::External,
            Label::Ambiguous => true,
            Label::Missing => self.is_outward() && !c.name.trim().is_empty(),
            Label::Reply | Label::Safe | Label::Unknown => false,
        }
    }

    /// Apps where an unlabelled control is too likely to send something.
    fn is_outward(&self) -> bool {
        let id = &self.app.bundle_id;
        self.is_web() || apps::is_chat(id) || apps::is_mail(id)
    }

    /// Screen text that the person did not say, on its way out as a search or inside an address.
    pub fn carries_screen_text(&self, text: &str) -> Option<Finding> {
        let source = self.memory.source_of_words(text, self.task)?;
        let shown = clean(text);
        let mut f = Finding::foreign(&shown, Some(source.to_string()))
            .because("This would send text from your screen to a website.")
            .detail("From the screen", shown.clone());
        f.named = false;
        Some(f)
    }

    /// The label names no effect, so the surroundings decide.
    fn unproven(&self, c: Control<'_>, label: Label, content: bool) -> Kind {
        let id = &self.app.bundle_id;
        // A name given by the model proves nothing about a control found by sight.
        let label = if c.sighted.is_some() {
            Label::Missing
        } else {
            label
        };
        let label = match (label, c.identifier) {
            // Apple's own identifiers are trustworthy; a web page's are not.
            (Label::Missing, Some(i)) if id.starts_with("com.apple.") && !self.is_web() => {
                lexicon::classify(&identifier_words(i), Match::Whole)
            }
            _ => label,
        };
        if is_toggle(c.role) {
            let accepts = (label == Label::Missing || c.borrowed)
                && self.near(c).iter().any(|(_, e)| {
                    matches!(
                        lexicon::effect(&e.name, Match::Anywhere),
                        Some(Kind::Accept | Kind::Grant)
                    )
                });
            return match (accepts, apps::is_settings(id)) {
                (true, _) => Kind::Accept,
                (false, true) => Kind::Setting,
                (false, false) => Kind::Plain,
            };
        }
        if content {
            return Kind::Plain;
        }
        let named = c.sighted.is_none();
        if self.modal() && lexicon::FILE_CHOICE.is_exactly(c.name) {
            if self.is_web() || apps::is_chat(id) {
                return Kind::Upload;
            }
            if named && apps::is_mail(id) && self.picked_file().is_some() {
                return Kind::Attach;
            }
        }
        if named && c.choice.is_some() {
            // Opens a list. What is picked from it is judged on its own.
            return Kind::Plain;
        }
        if named
            && c.role == "menuitem"
            && c.group.is_some_and(|g| g.starts_with("menu"))
            && label != Label::Missing
            && let Some(list) = self.choosing.and_then(|r| self.element(r))
        {
            return self.choice(c, list);
        }
        if label == Label::Safe {
            return Kind::Plain;
        }
        if label == Label::Reply {
            return if self.composing() {
                Kind::Publish
            } else {
                Kind::Plain
            };
        }
        if apps::is_installer(id) {
            return Kind::Install;
        }
        if named && label == Label::Ambiguous && self.only_closes(c) {
            return Kind::Plain;
        }
        let danger = self.danger_near(c);
        let outward = self.is_outward();
        match (label, danger) {
            (Label::Ambiguous, Some(k)) => k,
            // Where a link leads is judged by its address. Without one it runs whatever the page wants.
            (Label::Unknown, Some(_)) if c.role == "link" && c.url.is_some() => Kind::Plain,
            (_, Some(_)) => Kind::Unclear,
            (Label::Ambiguous, None) if self.modal() && self.has_other_buttons(c) => Kind::Commit,
            (Label::Unknown, None) if self.snapshot.partial => Kind::Unlabelled,
            (Label::Unknown, None)
                if (c.role == "button" || (c.role == "link" && c.url.is_none()))
                    && self.may_submit(c) =>
            {
                Kind::Unfamiliar
            }
            // On the Mac, three dots say that a button will ask for more before it does anything.
            (Label::Unknown, None) if named && !self.is_web() && ends_in_dots(c.name) => {
                Kind::Plain
            }
            (Label::Unknown | Label::Ambiguous, None) if apps::is_settings(id) => Kind::Setting,
            (Label::Unknown | Label::Ambiguous, None) => Kind::Plain,
            _ if self.trusted && !self.snapshot.partial && !outward => Kind::Plain,
            _ => Kind::Unlabelled,
        }
    }

    /// Picking from a list of choices fills in one more field, unless it decides who can see something.
    fn choice(&self, c: Control<'_>, list: &Element) -> Kind {
        // A form does these later, with a button that asks.
        let later = |k: &Kind| {
            use Kind::*;
            matches!(
                k,
                Send | Submit | Pay | Upload | Print | Delete | Discard | Call
            )
        };
        let shares = |(i, e): &(usize, &Element)| {
            let shown = self.effects[*i].get_or_init(|| self.effect_shown_by(e));
            shown.is_some_and(|k| !later(&k)) && !self.is_browser_bar(e)
        };
        let label = self.label_of(list.into()).unwrap_or(&list.name);
        let value = list.value.as_deref().unwrap_or_default();
        if [c.name, label, value]
            .iter()
            .any(|t| lexicon::AUDIENCE.is_in(t))
        {
            Kind::Unclear
        } else if apps::is_settings(&self.app.bundle_id) {
            Kind::Setting
        } else if self.near(c).iter().any(shares) || self.near(list.into()).iter().any(shares) {
            Kind::Unclear
        } else {
            Kind::Plain
        }
    }

    /// The one button of a sheet with nothing to fill in and nothing that sounds final. There is no other way out of
    /// it, so pressing it decides nothing.
    fn only_closes(&self, c: Control<'_>) -> bool {
        let elements = &self.snapshot.elements;
        let Some(me) = elements.iter().position(|e| e.r == c.r) else {
            return false;
        };
        let first = elements.iter().position(is_in_sheet);
        let last = elements.iter().rposition(is_in_sheet);
        let Some((first, last)) = first.zip(last).filter(|_| is_in_sheet(&elements[me])) else {
            return false;
        };
        let offers_more = |e: &Element| {
            matches!(e.role.as_str(), "button" | "link")
                || (is_editable(&e.role) && !is_static(&e.role))
        };
        let mut others = elements[first..=last].iter().filter(|e| e.r != c.r);
        !self.snapshot.partial && !others.any(offers_more) && self.danger_near(c).is_none()
    }

    /// Whether a button here is likely to send or submit, whatever it is called.
    fn may_submit(&self, c: Control<'_>) -> bool {
        let id = &self.app.bundle_id;
        apps::is_mail(id)
            || apps::is_chat(id)
            || (self.is_web() && (self.typed_here || self.in_form(c)))
    }

    /// The page says so, or there is something to fill in right beside it. Search fields and the address bar do not
    /// count, because nearly every page has them.
    fn in_form(&self, c: Control<'_>) -> bool {
        const FORM: &str = "form";
        let elements = &self.snapshot.elements;
        let me = elements.iter().position(|e| e.r == c.r);
        let group = c
            .group
            .or_else(|| me.and_then(|i| elements[i].group.as_deref()));
        if group.is_some_and(|g| g == FORM || g.starts_with("form ")) {
            return true;
        }
        let at = c.sighted.or_else(|| c.frame.map(|f| f.center()));
        elements.iter().enumerate().any(|(i, e)| {
            let to_fill_in =
                is_toggle(&e.role) || (is_editable(&e.role) && !is_static(&e.role) && !finds(e));
            let close = match (at, e.frame) {
                (Some(p), Some(f)) => distance(p, f) <= NEAR,
                _ => me.is_some_and(|m| m.abs_diff(i) <= NEAR_IN_TREE),
            };
            e.r != c.r && to_fill_in && close
        })
    }

    /// The site the browser shows, from its address bar. `None` while someone is typing there.
    pub fn site_in_front(&self) -> Option<String> {
        let bar = self
            .snapshot
            .elements
            .iter()
            .find(|e| self.is_web() && is_editable(&e.role) && lexicon::ADDRESS_BAR.names(e))?;
        let editing = bar.states.focused || self.snapshot.focus == Some(bar.r);
        url::host_of(bar.value.as_deref().filter(|_| !editing)?)
    }

    fn has_other_buttons(&self, c: Control<'_>) -> bool {
        self.snapshot
            .elements
            .iter()
            .any(|e| e.role == "button" && e.r != c.r)
    }

    /// An event with guests. Changing it may write to them.
    pub fn tells_guests(&self) -> bool {
        self.any_field(|e| {
            let filled = e.value.as_deref().is_some_and(|v| !v.trim().is_empty());
            filled && !is_static(&e.role) && lexicon::INVITEE.is_in(&e.name)
        })
    }

    /// The name of a list entry that is being changed where it stands, as when a file gets a new name. Such a field
    /// has no button of its own.
    pub fn edits_in_place(&self, e: &Element) -> bool {
        let elements = &self.snapshot.elements;
        let Some(at) = elements.iter().position(|o| o.r == e.r) else {
            return false;
        };
        let parent = elements[..at].iter().rfind(|o| o.depth < e.depth);
        parent.is_some_and(|p| matches!(p.role.as_str(), "row" | "cell" | "listitem" | "treeitem"))
    }

    /// Passwords, codes, card details and robot checks belong to the person.
    pub fn hands_off(&self, c: Control<'_>) -> Option<Finding> {
        if c.secure || c.role == "securefield" {
            return Some(Finding::hand_off(
                c.name,
                "This is a protected field. Please fill it in yourself.",
            ));
        }
        let id = c.identifier.map(identifier_words).unwrap_or_default();
        let says = |p: &lexicon::Phrases| p.is_in(c.name) || p.is_in(&id);
        let group = c.group.unwrap_or_default();
        if says(&lexicon::ROBOT_CHECK) || lexicon::ROBOT_CHECK.is_in(group) {
            return Some(Finding::hand_off(
                c.name,
                "This checks that a person is here. Please do it yourself.",
            ));
        }
        let elements = &self.snapshot.elements;
        let label = elements
            .iter()
            .position(|e| e.r == c.r)
            .and_then(|i| secret::label_before(elements, i));
        if is_editable(c.role)
            && (c.name.chars().count() <= FIELD_NAME
                && (says(&lexicon::PASSWORD) || says(&lexicon::CODE_OR_CARD))
                || label
                    .is_some_and(|l| l.chars().count() <= FIELD_NAME && secret::names_secret(l)))
        {
            return Some(Finding::hand_off(
                c.name,
                "Passwords, codes and card details are yours to enter.",
            ));
        }
        if !is_content(c.role) && c.role != "link" && says(&lexicon::PASSWORD) {
            return Some(Finding::hand_off(
                c.name,
                "This involves a password, so please do it yourself.",
            ));
        }
        None
    }

    /// Following a link opens its address. Without one, its own text may be an address the person never mentioned.
    fn follows_address(&self, c: Control<'_>) -> Option<Finding> {
        if c.role != "link" {
            return None;
        }
        if let Some(address) = c.url {
            let mut f = url::judge_link(self, address);
            f.target = c.name.to_string();
            return Some(f);
        }
        let shown = clean(c.name);
        let e = entity::find(&shown)
            .into_iter()
            .find(|e| e.text.len() + 2 >= shown.len() && e.leaves_the_mac())?;
        (!self.task.gave(&e)).then(|| {
            Finding::foreign(
                c.name,
                Some(self.memory.source_of(&e).unwrap_or(&e.text).to_string()),
            )
        })
    }

    /// The worst button a dialog offers, because Return and shortcuts can reach any of them.
    pub fn worst_button(&self) -> Option<Finding> {
        self.snapshot
            .elements
            .iter()
            .filter(|e| {
                matches!(e.role.as_str(), "button" | "link" | "menuitem") && !e.states.disabled
            })
            .map(|e| self.press(e.into()))
            .filter(|f| f.risk < Risk::HandOff)
            .reduce(Finding::worst)
    }
}

/// Ticking "Send me offers" sends nothing. Whether such mail comes is up to the form it belongs to.
fn comes_to_the_person(c: Control<'_>) -> bool {
    is_toggle(c.role)
        && c.sighted.is_none()
        && lexicon::TO_ME.is_in(c.name)
        && lexicon::names_nothing_but(c.name, Kind::Send)
}

fn is_update(name: &str) -> bool {
    normalise(name) == "update"
}

fn ends_in_dots(name: &str) -> bool {
    let name = name.trim_end();
    name.ends_with('…') || name.ends_with("...")
}

/// Pressing a button with this name only finds something or moves the view.
pub fn only_moves_about(name: &str) -> bool {
    lexicon::only_moves_about(name)
}

/// A field for finding things, not for filling in.
pub fn finds(e: &Element) -> bool {
    lexicon::ADDRESS_BAR.names(e) || lexicon::SEARCH_FIELD.names(e)
}

fn distance(p: Point, f: Rect) -> f64 {
    let dx = (f.x - p.x).max(p.x - (f.x + f.w)).max(0.0);
    let dy = (f.y - p.y).max(p.y - (f.y + f.h)).max(0.0);
    dx.hypot(dy)
}
