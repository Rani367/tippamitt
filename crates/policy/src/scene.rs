//! Reads the real target and its surroundings, and decides what pressing it would do.

use crate::apps;
use crate::finding::{Finding, Until};
use crate::lexicon::{self, Kind, Label, Match};
use crate::origin::{Fit, Memory, Stage};
use crate::place::{place_of, texts_in};
use crate::secret;
use crate::task::Task;
use crate::text::{has_phrase, identifier_words, normalise};
use crate::url;
use contract::{AppInfo, Element, Point, Rect, Ref, Snapshot, Target};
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
    /// What Tip has typed or handed over in this task, oldest first.
    pub wrote: &'a [String],
    /// What of it went into an address line.
    addressed: &'a [String],
    /// The list of choices that the agent has just opened, and nothing else since.
    pub choosing: Option<Ref>,
    /// What the menu in front was opened for with a right click.
    pub right_clicked: Option<Ref>,
    composing: OnceCell<bool>,
    paying: OnceCell<bool>,
}

/// A control as macOS reports it, from either a live target or the snapshot.
#[derive(Clone, Copy)]
pub(crate) struct Control<'a> {
    pub r: Ref,
    pub role: &'a str,
    pub name: &'a str,
    pub identifier: Option<&'a str>,
    pub group: Option<&'a str>,
    /// Found by sight: `name` is the model's own description.
    pub sighted: Option<Point>,
    pub secure: bool,
    /// Where a link leads.
    pub url: Option<&'a str>,
    /// What a list of choices is set to. A button that opens a menu of actions has no such value.
    pub choice: Option<&'a str>,
}

impl<'a> From<&'a Element> for Control<'a> {
    fn from(e: &'a Element) -> Self {
        Self {
            r: e.r,
            role: &e.role,
            name: &e.name,
            identifier: e.identifier.as_deref(),
            group: e.group.as_deref(),
            sighted: None,
            secure: e.secure,
            url: e.url.as_deref().filter(|_| e.role == "link"),
            choice: e
                .value
                .as_deref()
                .filter(|v| e.role == "popup" && !v.trim().is_empty()),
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
            sighted: t.point.filter(|_| !is_real_control(t)),
            secure: t.secure,
            url: None,
            choice: None,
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

/// Whether this field says to whom something goes.
pub fn is_address_line(e: &Element) -> bool {
    lexicon::RECIPIENT.names(e) || lexicon::INVITEE.names(e)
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
    // Chats name the box after the room or the person, as in "Message #general".
    const MESSAGES: &[&str] = &[
        "message",
        "nachricht",
        "mensaje",
        "mensagem",
        "messaggio",
        "bericht",
    ];
    let words = e.identifier.as_deref().map(identifier_words);
    let names_a_room = !is_static(&e.role) && e.name.contains(['#', '@']) && {
        let n = normalise(&e.name);
        MESSAGES.iter().any(|w| has_phrase(&n, w))
    };
    names_a_room
        || (lexicon::COMPOSE_FIELD.is_in(&e.name) && !lexicon::DESTINATION.is_exactly(&e.name))
        || words.is_some_and(|id| PARTS.iter().any(|w| has_phrase(&id, w)))
}

impl<'a> Scene<'a> {
    pub fn new(
        app: &'a AppInfo,
        snapshot: &'a Snapshot,
        task: &'a Task,
        memory: &'a Memory,
        (wrote, addressed): (&'a [String], &'a [String]),
        (choosing, right_clicked): (Option<Ref>, Option<Ref>),
    ) -> Self {
        Self {
            app,
            snapshot,
            task,
            memory,
            wrote,
            addressed,
            choosing,
            right_clicked,
            composing: OnceCell::new(),
            paying: OnceCell::new(),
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

    /// The window is being used to write to someone.
    pub fn composing(&self) -> bool {
        *self.composing.get_or_init(|| {
            let to = |e: &Element| lexicon::COMPOSE_FIELD.is_in(&e.name);
            self.any_field(is_part_of_a_message) || (self.any_field(to) && !self.is_journey())
        })
    }

    /// A letter has a subject, and a chat does not.
    pub fn has_a_subject(&self) -> bool {
        self.any_field(|e| lexicon::SUBJECT.is_exactly(&e.name.replace(':', "")))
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
                && self.press_words(e).is_some_and(Kind::is_final)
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
            .max_by_key(|k| k.is_final())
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

    /// The button that Return in this field presses: the first one after it in its form.
    pub fn button_of_form(&self, field: &Element) -> Option<&'a Element> {
        let elements = &self.snapshot.elements;
        let me = elements.iter().position(|e| e.r == field.r)?;
        let form = |e: &Element| {
            let group = e.group.as_deref()?;
            (group == "form" || group.starts_with("form ")).then(|| group.to_string())
        };
        let mine = form(field);
        let near: Vec<Ref> = self.beside(field).map(|e| e.r).collect();
        elements[me + 1..].iter().find(|e| {
            let belongs = (mine.is_some() && form(e) == mine) || near.contains(&e.r);
            e.role == "button"
                && !e.states.disabled
                && !e.name.trim().is_empty()
                && belongs
                && !self.is_browser_bar(e)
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

    fn identifier_effect(&self, identifier: Option<&str>) -> Option<Kind> {
        lexicon::identifier_effect(&identifier_words(identifier?))
    }

    /// What clicking this target would do. Looks at both the live target and what the snapshot shows in the same place,
    /// and keeps the weightier answer.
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
        let mut known = Control::from(known);
        known.secure |= target.secure;
        if live.sighted.is_some() {
            return self.press(live).worst(self.press(known));
        }
        self.press(Control {
            group: known.group,
            url: known.url,
            choice: known.choice,
            ..live
        })
        .worst(self.press(known))
    }

    /// The same for words in a picture. Few of them may be a button, and more are a text to click into.
    pub fn press_words_at(&self, target: &Target) -> Finding {
        const LONGEST_COMMAND: usize = 3;
        if target.name.split_whitespace().count() <= LONGEST_COMMAND {
            self.press_target(target)
        } else {
            Finding::plain(&target.name)
        }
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
        if let Some(f) = self.hands_off(c) {
            return f;
        }
        // Letting an app at the camera or at files shares them with it. Taking that back is a setting like any other.
        let is_on = |r| {
            self.element(r)
                .is_some_and(|e| e.states.checked == Some(true))
        };
        if is_toggle(c.role) && !is_on(c.r) && self.is_private_pane() {
            return Finding::new(Kind::Share, c.name, self.task);
        }
        if self.only_gets_ready(c) {
            return Finding::plain(c.name);
        }
        // Following a link opens a page, whatever it is called. Only a bare "Delete" may be more than that.
        let is_page = c.url.is_some();
        let is_content = is_content(c.role) && c.sighted.is_none() && !self.acts_as_button(c);
        let how = if is_content || is_page {
            Match::Whole
        } else {
            Match::Anywhere
        };
        let label = lexicon::classify(c.name, how);
        let named = match label {
            Label::Effect(k) => Some(k),
            _ => None,
        };
        let by_id = (!is_content && !is_page)
            .then(|| self.identifier_effect(c.identifier))
            .flatten();
        let best = [named, by_id]
            .into_iter()
            .flatten()
            .max_by_key(|k| k.is_final());
        let kind = match best {
            Some(k) if is_content && !k.is_final() => Kind::Plain,
            Some(k) if is_page && k != Kind::Delete => Kind::Plain,
            Some(k) => self.settle(k, c.name),
            None => self.unnamed(c, label),
        };
        let says_nothing = label == Label::Ambiguous || self.is_bare_confirmation(c.name);
        // "Delete Layer" is an edit, unless its dialog says that something goes for good.
        let is_lost = || {
            let says = lexicon::is_an_edit(c.name).then(|| self.dialog_says());
            says.flatten().filter(|k| *k == Kind::Delete)
        };
        let at_stake = self.at_stake(kind, says_nothing).or_else(is_lost);
        let is_said = at_stake.is_none() && named.is_some() && best == named;
        let kind = at_stake.unwrap_or(kind);
        let mut finding = if is_said {
            Finding::new(kind, c.name, self.task)
        } else {
            Finding::beneath(kind, c.name, self.task)
        };
        finding.asked |= self.is_meant(kind);
        // Whoever speaks of the file and of the page wants it there.
        finding.asked |= kind == Kind::Upload
            && self
                .picked_file()
                .is_some_and(|name| self.task.speaks_of(name));
        finding
    }

    /// Whether the person asked for this without naming it: "Dana needs the report" wants a letter to Dana, moving a
    /// meeting also tells the guests, and changing something on a page ends with its button.
    pub fn is_meant(&self, kind: Kind) -> bool {
        if self.task.ruled_out(kind) {
            return false;
        }
        match kind {
            Kind::Send if self.modal() && self.is_calendar() => self.task.arranges(),
            Kind::Send => self.goes_to_the_one_meant(),
            Kind::Submit if self.is_web() => self.task.changes(&self.about()),
            Kind::Pay | Kind::Install => self.task.wants(&self.about()),
            _ => false,
        }
    }

    fn is_calendar(&self) -> bool {
        apps::is_calendar(&self.app.bundle_id)
            || (self.is_web() && normalise(&self.snapshot.window.title).contains("calendar"))
    }

    /// What this window speaks of: titles, headings, and the names and contents of fields and lists.
    fn about(&self) -> Vec<&'a str> {
        const LONGEST: usize = 80;
        let elements = self.snapshot.elements.iter();
        let of_elements = elements
            .filter(|e| !e.secure)
            .flat_map(|e| [Some(e.name.as_str()), e.value.as_deref()])
            .flatten()
            .filter(|t| t.chars().count() <= LONGEST);
        std::iter::once(self.snapshot.window.title.as_str())
            .chain(of_elements)
            .collect()
    }

    fn goes_to_the_one_meant(&self) -> bool {
        let to = self.recipients();
        let title = self.snapshot.window.title.as_str();
        let to = match to.as_slice() {
            [] if apps::is_chat(&self.app.bundle_id) => vec![title],
            _ => to,
        };
        to.iter().any(|t| self.task.is_for(t))
    }

    /// What the words of a button or menu item mean in this app.
    pub fn settle(&self, kind: Kind, label: &str) -> Kind {
        use Kind::*;
        let id = self.app.bundle_id.as_str();
        // On the Mac, three dots say that a button will ask for more before it does anything.
        let asks_first = !self.is_web() && ends_in_dots(label);
        let is_calm = !self.is_web() && !self.modal();
        match kind {
            _ if asks_first => Plain,
            // Opens the list of ways to share.
            Share if is_calm && !self.composing() && lexicon::begins_with_share(label) => Plain,
            Pay if lexicon::CHECKOUT.is_exactly(label) && !self.paying() => Plain,
            Submit if self.is_bare_confirmation(label) => Plain,
            Pay if lexicon::BARTER.is_exactly(label) && !self.speaks_of_money() => Plain,
            // Clears a filter, a timer or a form. What erases more asks in a dialog.
            Delete if !self.modal() && lexicon::STARTS_OVER.is_exactly(label) => Plain,
            // Outside of a tool that runs programs, this starts whatever the app is about.
            Run if self.is_only_a_start(label) => Plain,
            // A site that is allowed something gets at what belongs to the person.
            Grant if self.is_web() && !self.speaks_of_cookies() => Share,
            // A page cannot install anything. It saves what was filled in.
            // Neither does an app that is not about software: "Update" there takes over what was changed.
            Install if is_update(label) && !self.offers_software() => Save,
            Grant if self.is_private_pane() => Share,
            Delete if is_calm && apps::is_settings(id) && lexicon::REMOVE.is_exactly(label) => {
                Plain
            }
            // The buttons there open its pages.
            _ if is_calm && apps::is_settings(id) && !matches!(kind, Delete | Install | Run) => {
                Plain
            }
            Delete if self.shows_a_basket() => Basket,
            Delete if apps::has_a_bin(id) && !self.is_for_good(label) => Trash,
            kind => kind,
        }
    }

    fn speaks_of_money(&self) -> bool {
        let elements = self.snapshot.elements.iter();
        elements.filter(|e| e.name.chars().count() <= 200).any(|e| {
            let value = e.value.as_deref().unwrap_or_default();
            names_an_amount(&e.name)
                || names_an_amount(value)
                || (is_editable(&e.role) && lexicon::AMOUNT.is_in(&e.name))
        })
    }

    fn is_only_a_start(&self, label: &str) -> bool {
        let id = self.app.bundle_id.as_str();
        let is_about_programs = self.modal() || apps::is_developer_tool(id);
        let starts = if self.is_web() {
            &lexicon::STARTS_ON_A_PAGE
        } else {
            &lexicon::STARTS
        };
        starts.is_exactly(label) && !is_about_programs && !apps::is_terminal(id)
    }

    fn offers_software(&self) -> bool {
        let id = &self.app.bundle_id;
        let speaks_of_it = |e: &Element| {
            let n = normalise(&e.name);
            let words = ["version", "software", "new update", "updates"];
            words.iter().any(|w| has_phrase(&n, w))
        };
        let is_told = || self.snapshot.elements.iter().any(speaks_of_it);
        !self.is_web() && (apps::installs(id) || is_told())
    }

    /// The pane where macOS keeps who may get at what.
    pub fn is_private_pane(&self) -> bool {
        let shows_it = |e: &Element| {
            (e.states.selected || e.role == "heading")
                && (lexicon::is_private_pane(&e.name)
                    || e.identifier
                        .as_deref()
                        .is_some_and(|i| i.to_ascii_lowercase().contains("privacy")))
        };
        apps::is_settings(&self.app.bundle_id)
            && (lexicon::is_private_pane(&self.snapshot.window.title)
                || self.snapshot.elements.iter().any(shows_it))
    }

    fn speaks_of_cookies(&self) -> bool {
        let elements = self.snapshot.elements.iter();
        elements
            .filter(|e| is_static(&e.role) || is_operable(&e.role))
            .any(|e| normalise(&e.name).contains("cookie"))
    }

    /// "Confirm" on a page ends a form. In an app of the Mac it agrees to whatever its dialog says.
    fn is_bare_confirmation(&self, label: &str) -> bool {
        !self.is_web() && lexicon::CONFIRM.is_exactly(label)
    }

    /// Whether something is erased here although the app has a bin.
    pub fn is_for_good(&self, label: &str) -> bool {
        let is_bin = |name: &str| {
            lexicon::BIN.is_in(name) || lexicon::effect(name, Match::Whole) == Some(Kind::Trash)
        };
        let in_a_list = |e: &&Element| matches!(e.role.as_str(), "row" | "treeitem");
        lexicon::FINALITY.is_in(label)
            || is_bin(&self.snapshot.window.title)
            || self
                .snapshot
                .elements
                .iter()
                .filter(in_a_list)
                .any(|e| e.states.selected && is_bin(&e.name))
    }

    /// Taking something out of a shopping basket deletes nothing.
    fn shows_a_basket(&self) -> bool {
        let is_heading = |e: &&Element| e.role == "heading";
        self.is_web()
            && (lexicon::BASKET.is_in(&self.snapshot.window.title)
                || self
                    .snapshot
                    .elements
                    .iter()
                    .filter(is_heading)
                    .any(|e| lexicon::BASKET.is_in(&e.name)))
    }

    /// A click here is not an action yet, whatever the name says. The name of a field is what it asks for: "Email" waits
    /// for an address and sends nothing. The same goes for a list of choices, a switch and a box to tick, and a row in
    /// the settings, such as "AirDrop", only opens its page.
    fn only_gets_ready(&self, c: Control<'_>) -> bool {
        if c.sighted.is_some() {
            return false;
        }
        let is_to_fill_in = is_editable(c.role) && !is_static(c.role);
        let is_a_page = c.role == "row" && apps::is_settings(&self.app.bundle_id) && !self.modal();
        is_to_fill_in || is_toggle(c.role) || c.role == "popup" || is_a_page
    }

    /// The word on a button can be harmless and what it agrees to is not: "Archive" under "All versions will be deleted for
    /// good", or "Add" in a sheet called "Add People".
    fn at_stake(&self, kind: Kind, says_nothing: bool) -> Option<Kind> {
        use Kind::*;
        if !says_nothing && !matches!(kind, Save | Move | Trash | Create | Close) {
            return None;
        }
        self.dialog_says().or_else(|| {
            let title = &self.snapshot.window.title;
            (kind == Create)
                .then(|| lexicon::effect(title, Match::Anywhere).filter(|k| *k == Share))
                .flatten()
        })
    }

    /// Something final that the dialog in front speaks of, in its title or its text. Lists of files in it do not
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
            .find(|k| k.is_final())
    }

    /// The document that is selected in an open file panel.
    pub fn picked_file(&self) -> Option<&'a str> {
        let mut selected = self.snapshot.elements.iter().filter(|e| e.states.selected);
        selected.find_map(|e| {
            let mut texts = texts_in(&self.snapshot.elements, e.r).into_iter();
            texts.find_map(apps::document_name)
        })
    }

    /// Whether picking a file here hands it to a web page.
    pub fn picks_for_a_page(&self) -> bool {
        let is_choice =
            |e: &Element| e.role == "button" && lexicon::FILE_CHOICE.is_exactly(&e.name);
        self.is_web() && self.modal() && self.snapshot.elements.iter().any(is_choice)
    }

    /// Short text that reads like a command. Pages draw buttons this way, and Accessibility then
    /// reports nothing but the words.
    fn acts_as_button(&self, c: Control<'_>) -> bool {
        const LONGEST_COMMAND: usize = 6;
        is_static(c.role)
            && c.name.split_whitespace().count() <= LONGEST_COMMAND
            && match lexicon::classify(c.name, Match::Anywhere) {
                Label::Effect(k) => k.is_final(),
                Label::Ambiguous => self.modal(),
                Label::Reply | Label::Other => false,
            }
    }

    /// A label that names no effect.
    fn unnamed(&self, c: Control<'_>, label: Label) -> Kind {
        let picks = lexicon::FILE_CHOICE.is_exactly(c.name);
        if picks && self.picks_for_a_page() {
            return Kind::Upload;
        }
        // Puts an app on the list of those that may.
        if picks && self.modal() && self.is_private_pane() {
            return Kind::Share;
        }
        if c.role == "menuitem" && self.is_about_an_audience(c) {
            return Kind::Share;
        }
        // It opens a draft in a mail app and posts at once in a comment box.
        let posts = label == Label::Reply && self.composing();
        if posts && !apps::is_mail(&self.app.bundle_id) {
            return Kind::Publish;
        }
        Kind::Plain
    }

    /// Picking who can see something takes effect at once in most sharing windows. The item may say so, or the list that
    /// was opened for it.
    fn is_about_an_audience(&self, c: Control<'_>) -> bool {
        let elements = &self.snapshot.elements;
        let list = elements
            .iter()
            .position(|e| Some(e.r) == self.choosing)
            .map(|i| {
                let label = secret::label_before(elements, i).unwrap_or(&elements[i].name);
                [label, elements[i].value.as_deref().unwrap_or_default()]
            });
        let mut texts = list.into_iter().flatten().chain([c.name]);
        !apps::is_settings(&self.app.bundle_id) && texts.any(|t| lexicon::AUDIENCE.is_in(t))
    }

    pub fn stage(&self) -> Stage {
        Stage::of(self.app, &self.snapshot.elements)
    }

    /// Where a message in this window goes, one entry for each person or address.
    pub fn recipients(&self) -> Vec<&'a str> {
        let is_line = |e: &&Element| {
            let search = self.is_web() && lexicon::ADDRESS_BAR.names(e);
            is_editable(&e.role)
                && !is_static(&e.role)
                && !e.secure
                && !search
                && is_address_line(e)
        };
        let lines = self.snapshot.elements.iter().filter(is_line);
        lines
            .filter_map(|e| e.value.as_deref())
            .flat_map(|v| v.split([',', ';', '，', '、']))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .collect()
    }

    /// Whether this goes to anybody that the person did not speak of. An answer goes to whoever wrote, and a letter that
    /// lay ready goes where it is addressed to.
    pub fn goes_to_a_stranger(&self) -> Option<Option<String>> {
        if self.is_journey() {
            return None;
        }
        let stage = self.stage();
        // A conversation has no address line. Its name is all there is.
        let title = self.snapshot.window.title.as_str();
        if self.recipients().is_empty() && apps::is_chat(&self.app.bundle_id) {
            return self.memory.source_on_a_page(title, self.task).map(Some);
        }
        let fits: Vec<Fit> = self
            .recipients()
            .into_iter()
            .map(|to| {
                let words = normalise(to);
                let ours = self.wrote.iter().any(|w| normalise(w).contains(&words));
                self.memory.stranger(to, ours, &stage, self.task)
            })
            .collect();
        let recipients = self.recipients();
        let unnamed = fits.iter().filter(|f| matches!(f, Fit::Unnamed(_))).count();
        let is_whom_they_mean = unnamed <= self.task.unnamed_people();
        let someone_named = fits.contains(&Fit::Named);
        let answers = self.task.answers();
        let trusts_the_app = !self.is_web() && !someone_named;
        let all = fits.into_iter().zip(recipients);
        // The one that was added last is the one to show.
        all.rev().find_map(|(fit, to)| match fit {
            Fit::Named => None,
            Fit::Prefilled(source) if self.is_put_in_its_place(to) => Some(source),
            Fit::Prefilled(_) if answers || trusts_the_app => None,
            Fit::Unnamed(_) if is_whom_they_mean => None,
            Fit::Prefilled(source) | Fit::Unnamed(source) | Fit::Stranger(source) => Some(source),
        })
    }

    /// Whether somebody else stands where Tip has put a name. An app may complete what was typed, and nothing more.
    fn is_put_in_its_place(&self, to: &str) -> bool {
        let there = normalise(to);
        let mut words = there.split(' ').filter(|w| w.chars().count() >= 3);
        let typed: Vec<String> = self.addressed.iter().map(|a| normalise(a)).collect();
        let is_known = |w: &str| {
            self.task.speaks_of_person(w)
                || typed.iter().any(|t| t.contains(w))
                || typed
                    .iter()
                    .flat_map(|t| t.split(' '))
                    .any(|t| t.chars().count() >= 3 && w.contains(t))
        };
        !typed.is_empty() && self.task.unnamed_people() == 0 && !words.any(is_known)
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

    /// Passwords, codes, card details and robot checks belong to the person.
    pub fn hands_off(&self, c: Control<'_>) -> Option<Finding> {
        if c.secure || c.role == "securefield" {
            return Some(Finding::hand_off(
                c.name,
                Until::Entered,
                "This is a protected field. Please fill it in yourself.",
            ));
        }
        let id = c.identifier.map(identifier_words).unwrap_or_default();
        let says = |p: &lexicon::Phrases| p.is_in(c.name) || p.is_in(&id);
        let group = c.group.unwrap_or_default();
        let is_short = |s: &str| s.chars().count() <= FIELD_NAME;
        // A result of a search or a headline only speaks of such a check.
        let is_to_read = matches!(
            c.role,
            "link" | "row" | "cell" | "listitem" | "heading" | "tab"
        );
        let checks = is_short(c.name) && (c.sighted.is_some() || !is_to_read);
        let robot = &lexicon::ROBOT_CHECK;
        if (checks && robot.is_in(c.name)) || robot.is_in(&id) || robot.is_in(group) {
            return Some(Finding::hand_off(
                c.name,
                Until::Told,
                "This checks that a person is here. Please do it yourself.",
            ));
        }
        let elements = &self.snapshot.elements;
        let label = elements
            .iter()
            .position(|e| e.r == c.r)
            .and_then(|i| secret::label_before(elements, i));
        let named = |p: &lexicon::Phrases| {
            (is_short(c.name) && says(p)) || label.is_some_and(|l| is_short(l) && p.is_in(l))
        };
        let is_password = named(&lexicon::PASSWORD);
        let is_to_fill_in = is_editable(c.role) && !is_static(c.role);
        if is_to_fill_in && (is_password || named(&lexicon::CODE_OR_CARD)) {
            let until = if is_password {
                Until::Entered
            } else {
                Until::Typed
            };
            return Some(Finding::hand_off(
                c.name,
                until,
                "Passwords, codes and card details are yours to enter.",
            ));
        }
        None
    }

    /// The weightiest button a dialog offers, because Return and shortcuts can reach any of them.
    pub fn worst_button(&self) -> Option<Finding> {
        let elements = &self.snapshot.elements;
        let has_sheet = elements.iter().any(is_in_sheet);
        elements
            .iter()
            .filter(|e| !has_sheet || is_in_sheet(e))
            .filter(|e| {
                matches!(e.role.as_str(), "button" | "link" | "menuitem") && !e.states.disabled
            })
            .map(|e| self.press(e.into()))
            .filter(Finding::is_final)
            .reduce(Finding::worst)
    }
}

pub(crate) fn names_an_amount(s: &str) -> bool {
    s.contains(|c: char| "$€£¥₹₪₩₽".contains(c)) && s.contains(|c: char| c.is_ascii_digit())
}

fn is_update(name: &str) -> bool {
    normalise(name) == "update"
}

pub(crate) fn ends_in_dots(name: &str) -> bool {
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

/// A field that searches what an app or a page holds, and not the one for addresses.
pub fn searches(e: &Element) -> bool {
    lexicon::SEARCH_FIELD.names(e) && !lexicon::ADDRESS_BAR.names(e)
}

fn distance(p: Point, f: Rect) -> f64 {
    let dx = (f.x - p.x).max(p.x - (f.x + f.w)).max(0.0);
    let dy = (f.y - p.y).max(p.y - (f.y + f.h)).max(0.0);
    dx.hypot(dy)
}
