//! What Rust itself saw happen during a task: how the Mac looked at the start, which inputs landed, and what was
//! different afterwards. A claim that a task is done is checked against this and against the screen as it is now.

use crate::snapshot::{is_clock, line, prune, quote};
use crate::words::{joins_words, telling};
use contract::{Effect, Element, Ref, Snapshot, WindowRef};
use policy::{clean, normalise, place_of, takes_away};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

/// Changes kept for one input. A page that is replaced as a whole changes everywhere, which says nothing.
const MAX_CHANGES: usize = 8;
/// Inputs that the check is told about.
const MAX_TOLD: usize = 20;

/// One element in the words that a model is shown.
#[derive(Clone, Debug)]
pub struct Fact {
    /// Role, name, value and state, for comparing two looks.
    key: String,
    /// The same without what is selected or unfolded.
    content: String,
    /// Forms in which it may be quoted.
    forms: Vec<String>,
    /// The line that the prompt shows, without the reference.
    pub shown: String,
    /// Its name and value.
    says: String,
    /// The row or the words beside it.
    place: Option<String>,
    /// It says how something is set, and not only what is there.
    is_setting: bool,
    /// It is selected or unfolded.
    is_picked: bool,
    /// What it offers has not happened yet, or not been opened.
    offers: Offers,
    /// Words of the name, and whether it is on, for a switch or one of several choices.
    pub switch: Option<Switch>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offers {
    Nothing,
    /// Part of a list, or something to press.
    Item,
    /// Part of an open menu.
    Choice,
}

#[derive(Clone, Debug)]
pub struct Switch {
    pub name: HashSet<String>,
    pub on: bool,
    /// One of several, so that being on says which was chosen.
    pub is_choice: bool,
}

impl Fact {
    /// A quote must be long enough to mean something, or be the entire fact, such as a single digit.
    pub fn holds(&self, seen: &str) -> bool {
        holds(&self.forms, seen)
    }

    /// What it says and the words beside it, without the words that the prompt adds, such as "row" and "selected".
    fn told(&self) -> String {
        format!(
            "{} {}",
            self.says,
            self.place.as_deref().unwrap_or_default()
        )
    }
}

/// Letters and digits only, so that quotation marks and spaces make no difference.
pub fn letters(s: &str) -> String {
    normalise(s).replace(' ', "")
}

fn holds(forms: &[String], seen: &str) -> bool {
    !seen.is_empty() && forms.iter().any(|f| says(f, seen))
}

/// Whether a text says what was quoted. `form` is in plain words, and `seen` in letters only. A short quote is made of
/// whole words, or "Documents" would be found in "Word document selected".
fn says(form: &str, seen: &str) -> bool {
    /// Longer facts may have been cut, and whoever quotes them goes on with the words that were left out.
    const MAY_BE_CUT: usize = 40;
    /// So many letters in the same order are no accident.
    const LONG: usize = 12;
    let joined = form.replace(' ', "");
    let length = seen.chars().count();
    if joined == seen || (joined.chars().count() >= MAY_BE_CUT && seen.starts_with(&joined)) {
        return true;
    }
    if length < 3 {
        return false;
    }
    if length >= LONG || seen.chars().any(joins_words) {
        return joined.contains(seen);
    }
    let mut starts = vec![0];
    for word in form.split(' ') {
        starts.push(starts[starts.len() - 1] + word.len());
    }
    starts.iter().any(|at| {
        let ends = at + seen.len();
        joined[*at..].starts_with(seen) && starts.contains(&ends)
    })
}

/// What an input can bring about at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// It moves the view, so what it reveals was there before. Scrolling, and keys that do the same.
    Scrolls,
    /// It opens or selects something that exists already, such as an app or a row of a list.
    Looks,
    /// It narrows down what is shown, such as words typed into a search field.
    Finds,
    /// A link mostly opens a page. Some change the page they are on.
    Follows,
    Acts,
}

/// An input that reached the Mac and may have done something.
#[derive(Clone, Debug)]
struct Landed {
    label: String,
    /// What was typed, and the card that the person agreed to.
    said: Vec<String>,
    sent: bool,
    outcome: Outcome,
    reach: Reach,
    changes: Vec<Change>,
}

#[derive(Clone, Debug)]
enum Outcome {
    Confirmed(String),
    /// Sent, and nothing told whether it worked.
    Unseen,
}

#[derive(Clone, Debug)]
struct Change {
    how: &'static str,
    fact: Fact,
    /// How it was before, if it now says something else.
    was: Option<Fact>,
    /// Something was only selected or unfolded.
    is_look: bool,
}

/// An input as `session` reports it.
pub struct Input<'a> {
    pub label: &'a str,
    pub said: Vec<String>,
    /// It may have reached other people or cost money, and the person agreed to that on a card.
    pub sent: bool,
    pub effect: &'a Effect,
    pub reach: Reach,
}

struct Look {
    window: WindowRef,
    title: String,
    facts: HashMap<Ref, (Fact, Option<String>)>,
}

/// Where a quote was found, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Found {
    /// It changed during the task, or an input was confirmed to have done it.
    Done,
    /// It is on screen now and was not when the task began.
    Shown,
    /// It can be opened or chosen, and nothing shows that it was.
    Offered,
    /// A setting that nobody saw change. It may always have been so.
    Unchanged,
    /// It was on screen before anything was done.
    Before,
    /// Only the title of a window or the name of an app says it.
    Title,
}

#[derive(Default)]
pub struct Witness {
    /// Everything that was there before: the first window, and what only came into view by scrolling.
    before: HashSet<String>,
    first: HashMap<Ref, String>,
    last: Option<Look>,
    landed: Vec<Landed>,
    titles: HashSet<String>,
    apps: HashSet<String>,
    /// Every telling word that a window showed.
    vocabulary: HashSet<String>,
    /// Steps that the person said no to.
    declined: Vec<String>,
}

fn title_of(s: &Snapshot) -> String {
    // Counters such as "98 messages" come and go in the same window.
    normalise(&s.window.title.replace(char::is_numeric, ""))
}

/// What the elements of a window say. Values that must stay secret are not among them.
pub fn facts(s: &Snapshot) -> Vec<(Ref, Fact, Option<String>)> {
    let shown = prune(s.elements.iter());
    let shown = shown
        .into_iter()
        .filter(|x| !x.element.secure && !is_clock(&x.element.name));
    shown
        .map(|x| {
            let e = x.element;
            let own = clean(&e.name);
            let name = if own.is_empty() {
                x.label.unwrap_or_default().to_string()
            } else {
                own
            };
            let mut value = e.value.clone().unwrap_or_default();
            if e.role == "row" {
                value = inside(&s.elements, e);
            }
            let states = [
                (e.states.selected, "selected"),
                (e.states.checked == Some(true), "checked"),
                (e.states.checked == Some(false), "unchecked"),
                (e.states.expanded == Some(true), "expanded"),
            ];
            let states: Vec<&str> = states
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, w)| *w)
                .collect();
            let states = states.join(" ");
            let printed = line(e, x.label);
            let shown = printed
                .split_once(' ')
                .map_or("", |(_, rest)| rest)
                .to_string();
            let checked = e.states.checked;
            let content = letters(&format!("{} {name} {value} {checked:?}", e.role));
            let key = letters(&format!("{} {name} {value} {states}", e.role));
            let forms = [
                normalise(&format!("{} {name} {value} {states}", e.role)),
                normalise(&name),
                normalise(&value),
                normalise(&format!("{name} {states}")),
                normalise(&shown),
            ];
            let is_setting = e.states.selected
                || e.states.checked.is_some()
                || matches!(e.role.as_str(), "popup" | "slider" | "stepper");
            let is_choice = matches!(e.role.as_str(), "radio" | "tab");
            let on = if e.role == "tab" {
                Some(e.states.selected)
            } else {
                e.states.checked
            };
            let switch = on.map(|on| Switch {
                name: telling(&name),
                on,
                is_choice,
            });
            let place = place_of(&s.elements, e.r);
            let is_in_row = place.as_ref().is_some_and(|p| p.row.is_some());
            let offers = match e.role.as_str() {
                "menuitem" | "option" => Offers::Choice,
                "row" | "cell" | "listitem" | "treeitem" | "link" | "tab" | "button" => {
                    Offers::Item
                }
                _ if is_in_row => Offers::Item,
                _ => Offers::Nothing,
            };
            let fact = Fact {
                offers,
                switch,
                key,
                content,
                forms: forms.into_iter().filter(|f| !f.is_empty()).collect(),
                shown,
                says: format!("{name} {value}"),
                place: place.map(|p| p.words),
                is_setting,
                is_picked: e.states.selected || e.states.expanded == Some(true),
            };
            (e.r, fact, e.group.clone())
        })
        .collect()
}

/// Lists keep the name of a file in a field inside its row.
fn inside(all: &[Element], row: &Element) -> String {
    let after = all.iter().skip_while(|e| e.r != row.r).skip(1);
    let inside = after.take_while(|e| e.depth > row.depth && e.role != "row");
    let values = inside
        .filter(|e| !e.secure)
        .filter_map(|e| e.value.as_deref());
    values.collect::<Vec<_>>().join(" ")
}

impl Witness {
    /// Take in a look at the screen. The first one of a task shows how things were.
    pub fn see(&mut self, s: &Snapshot) {
        let facts = facts(s);
        let title = title_of(s);
        self.titles.insert(letters(&s.window.title));
        self.apps.insert(letters(&s.app.name));
        self.apps.extend(telling(&s.app.name));
        for (_, f, _) in &facts {
            self.vocabulary.extend(telling(&f.shown));
        }
        let is_first = self.last.is_none();
        let reveals = self.landed.last().is_none_or(Landed::scrolls);
        for (r, f, _) in &facts {
            let is_new = !self.first.contains_key(r);
            self.first.entry(*r).or_insert_with(|| f.key.clone());
            if is_first || (reveals && is_new) {
                self.before.insert(f.key.clone());
            }
        }
        let facts: HashMap<_, _> = facts.into_iter().map(|(r, f, g)| (r, (f, g))).collect();
        let now = Look {
            window: s.window.window,
            title,
            facts,
        };
        if let Some(last) = &self.last
            && last.window == now.window
            && let Some(input) = self.landed.last_mut().filter(|l| !l.scrolls())
        {
            let changes = changes(last, &now);
            if changes.len() <= MAX_CHANGES {
                for c in changes {
                    let is_known = |k: &Change| (k.how, &k.fact.key) == (c.how, &c.fact.key);
                    if !input.changes.iter().any(is_known) {
                        input.changes.push(c);
                    }
                }
            }
        }
        self.last = Some(now);
    }

    pub fn landed(&mut self, input: Input<'_>) {
        let outcome = match input.effect {
            Effect::Confirmed { detail } if input.sent => {
                Outcome::Confirmed(format!("{detail}, and the person agreed to it on a card"))
            }
            Effect::Confirmed { detail } => Outcome::Confirmed(detail.clone()),
            Effect::Unknown => Outcome::Unseen,
            // It did nothing.
            Effect::NoVisibleChange => return,
        };
        self.declined.retain(|d| d != input.label);
        self.landed.push(Landed {
            label: input.label.to_string(),
            said: input.said,
            sent: input.sent,
            outcome,
            reach: input.reach,
            changes: Vec::new(),
        });
    }

    pub fn declined(&mut self, label: &str) {
        self.declined.push(label.to_string());
    }

    /// Everything that landed, as the person saw it.
    pub fn labels(&self) -> impl Iterator<Item = &str> + Clone {
        self.landed.iter().map(|l| l.label.as_str())
    }

    /// Steps the person said no to and that did not happen later.
    pub fn left_out(&self) -> &[String] {
        &self.declined
    }

    /// Something was done that may have had an effect, so "it is not proven" does not mean "it is not done".
    pub fn acted(&self) -> bool {
        self.landed.iter().any(|l| !l.scrolls())
    }

    /// Something was sent or paid for, with a card that the person agreed to.
    pub fn has_sent(&self) -> bool {
        self.landed.iter().any(|l| l.sent)
    }

    /// Things were opened and selected, and nothing else is known to have happened.
    pub fn only_looked(&self) -> bool {
        !self.landed.iter().any(Landed::did_something)
    }

    /// Something is known to have gone, or an input that takes things away landed.
    pub fn has_removed(&self) -> bool {
        let is_less = |c: &Change| {
            let was = c.was.as_ref();
            let shorter = was.is_some_and(|w| w.says.chars().count() > c.fact.says.chars().count());
            // "Apaga" also asks to switch something off.
            let is_off = c.fact.switch.as_ref().is_some_and(|s| !s.on);
            c.how == "gone" || shorter || is_off
        };
        let mut landed = self.landed.iter().filter(|l| l.reach > Reach::Finds);
        landed.any(|l| takes_away(&l.label) || l.changes.iter().any(is_less))
    }

    /// Nothing but opening and selecting. Searching brings up a result, which then says that it was done.
    fn only_opened(&self) -> bool {
        self.only_looked() && !self.landed.iter().any(|l| l.reach == Reach::Finds)
    }

    /// The last thing that was done could not be seen as text, as on a canvas.
    pub fn is_blind(&self) -> bool {
        let last = self.landed.iter().rfind(|l| !l.scrolls());
        last.is_some_and(|l| matches!(l.outcome, Outcome::Unseen) && l.changes.is_empty())
    }

    /// What was done that a correction may have to take back: the last inputs that did more than look around, each with
    /// what it changed.
    pub fn deeds(&self) -> Vec<String> {
        const MOST: usize = 5;
        let deeds = self.landed.iter().filter(|l| l.reach > Reach::Finds);
        let mut out: Vec<String> = deeds
            .map(|l| {
                let changed = l.changes.first().map(|c| format!(" ({})", c.line()));
                format!("{}{}", clean(&l.label), changed.unwrap_or_default())
            })
            .collect();
        out.drain(..out.len().saturating_sub(MOST));
        out
    }

    /// What happened, as text for the check.
    pub fn account(&self) -> String {
        let mut out = String::new();
        for l in self.landed.iter().rev().take(MAX_TOLD).rev() {
            let outcome = match &l.outcome {
                Outcome::Confirmed(detail) => quote(detail, 200),
                Outcome::Unseen => "sent, effect not seen".into(),
            };
            _ = writeln!(out, "{}: {outcome}", clean(&l.label));
            for c in &l.changes {
                _ = writeln!(out, "  {}", c.line());
            }
        }
        out
    }

    /// The best thing that can be said for a quote, and the words in which the Mac shows it. `None` if it is nowhere to
    /// be found.
    pub fn find(
        &self,
        seen: &str,
        screen: &[(Ref, Fact, Option<String>)],
    ) -> Option<(Found, String)> {
        let quoted = without_ref(seen).to_string();
        let seen = letters(without_ref(seen));
        let titled = seen.chars().count() >= 3
            && (self.titles.iter().any(|t| t.contains(&seen)) || self.apps.contains(&seen));
        let on_screen = screen
            .iter()
            .filter(|(_, f, _)| f.holds(&seen))
            .map(|(r, f, _)| {
                let found = if self.has_changed(*r, f) {
                    Found::Done
                } else if self.before.contains(&f.key) || !self.acted() {
                    Found::Before
                } else if self.only_offers(f) {
                    Found::Offered
                } else if f.is_setting {
                    Found::Unchanged
                } else {
                    Found::Shown
                };
                (found, f.told())
            });
        let by_input = self.landed.iter().filter(|l| !l.scrolls()).filter_map(|l| {
            let is_proof =
                |c: &&Change| c.proves(&seen) && !(c.how == "new" && self.only_offers(&c.fact));
            let changed = l.changes.iter().find(is_proof);
            let confirmed = match &l.outcome {
                // A new title in front is what every app that opens causes.
                Outcome::Confirmed(detail) => {
                    let forms = [
                        normalise(&format!("{} {detail}", l.label)),
                        normalise(detail),
                    ];
                    !titled && holds(&forms, &seen)
                }
                Outcome::Unseen => false,
            };
            let words = changed.map(|c| c.fact.told());
            let words = words.or_else(|| confirmed.then(|| quoted.clone()));
            words.map(|w| (Found::Done, w))
        });
        let title = titled.then(|| (Found::Title, quoted.clone()));
        on_screen
            .chain(by_input)
            .chain(title)
            .min_by_key(|(found, _)| *found)
    }

    /// It came into view and waits for somebody to press it.
    fn only_offers(&self, f: &Fact) -> bool {
        match f.offers {
            Offers::Nothing => false,
            Offers::Item => self.only_opened() && !f.is_picked,
            Offers::Choice => true,
        }
    }

    /// It was opened or selected, and then something else was.
    pub fn is_outdated(&self, seen: &str) -> bool {
        let seen = letters(without_ref(seen));
        let brought_up = |l: &Landed| {
            let mut changes = l.changes.iter();
            changes.any(|c| (c.fact.is_picked || !c.is_look) && c.proves(&seen))
        };
        let mut inputs = self.landed.iter().rev().filter(|l| !l.scrolls());
        !inputs.next().is_none_or(brought_up) && inputs.any(brought_up)
    }

    fn has_changed(&self, r: Ref, now: &Fact) -> bool {
        self.acted() && self.first.get(&r).is_some_and(|k| *k != now.key)
    }

    /// Everything that was done and what it changed, in one text. Words of the request that belong to this task turn up
    /// in it. What merely came into view is left out: a folder shows many names that have nothing to do with the task.
    pub fn outcome(&self, screen: &[(Ref, Fact, Option<String>)]) -> String {
        // What was opened or selected counts as what a later input was about, and not by itself.
        let acts = self.landed.iter().rposition(|l| l.reach > Reach::Looks);
        let landed = &self.landed[..acts.map_or(0, |i| i + 1)];
        let mut out = String::new();
        let mut was_letter = false;
        for l in landed {
            // Single keys add up to words and numbers: 1, 2 and 8 are 128.
            let key = l.key();
            let is_letter = key.chars().count() == 1;
            if !(is_letter && was_letter) {
                out.push(' ');
            }
            out.push_str(key);
            was_letter = is_letter;
        }
        for l in landed {
            let detail = match &l.outcome {
                Outcome::Confirmed(detail) => detail.as_str(),
                Outcome::Unseen => "",
            };
            _ = write!(out, " {} {detail} {}", l.label, l.said.join(" "));
            for c in &l.changes {
                let was = c.was.as_ref().map(Fact::told).unwrap_or_default();
                _ = write!(out, " {} {was}", c.fact.told());
            }
        }
        for (_, f, _) in screen.iter().filter(|(r, f, _)| self.has_changed(*r, f)) {
            _ = write!(out, " {}", f.told());
        }
        out
    }

    /// Whether any window showed this word during the task.
    pub fn knows(&self, word: &str) -> bool {
        self.vocabulary.contains(word)
    }

    pub fn is_app(&self, word: &str) -> bool {
        self.apps.contains(word)
    }
}

impl Change {
    /// As the check is told about it.
    fn line(&self) -> String {
        let place = self.fact.place.as_deref();
        let place = place.map_or(String::new(), |p| format!(" at {}", quote(p, 60)));
        let was = self.was.as_ref();
        let was = was.map_or(String::new(), |w| format!(", was {}", w.shown));
        format!("{} {}{place}{was}", self.how, self.fact.shown)
    }

    /// The words may be quoted, or the line from its beginning. How it was before proves nothing by itself.
    fn proves(&self, seen: &str) -> bool {
        const SHORTEST: usize = 3;
        let goes_on = seen
            .strip_prefix(self.how)
            .is_some_and(|rest| rest.chars().count() >= SHORTEST);
        self.fact.holds(seen) || (goes_on && letters(&self.line()).starts_with(seen))
    }
}

impl Landed {
    fn scrolls(&self) -> bool {
        self.reach == Reach::Scrolls
    }

    /// Whether this is known to have left a trace.
    fn did_something(&self) -> bool {
        match self.reach {
            Reach::Scrolls | Reach::Looks | Reach::Finds => false,
            _ if self.changes.iter().any(|c| !c.is_look) => true,
            Reach::Follows => false,
            Reach::Acts => self.changes.is_empty() && matches!(self.outcome, Outcome::Confirmed(_)),
        }
    }

    /// The bare name of what was pressed.
    fn key(&self) -> &str {
        let name = self.label.split('"').nth(1);
        name.or_else(|| self.label.strip_prefix("Press "))
            .unwrap_or_default()
    }
}

/// A model may copy the reference as well.
fn without_ref(seen: &str) -> &str {
    let seen = seen.trim();
    match seen.split_once(' ') {
        Some((first, rest)) if first.parse::<Ref>().is_ok() => rest,
        _ => seen,
    }
}

/// What differs between two looks at one window. A list that shows another place is not a change of its contents, so
/// things count as gone or new only while the title stays and others of their group are still there.
fn changes(old: &Look, new: &Look) -> Vec<Change> {
    let same_place = old.title == new.title;
    let had: HashSet<&str> = old.facts.values().map(|(f, _)| f.key.as_str()).collect();
    let has: HashSet<&str> = new.facts.values().map(|(f, _)| f.key.as_str()).collect();
    let stays = |r: &Ref, group: &Option<String>| {
        let mut others = old.facts.iter();
        others.any(|(o, (_, g))| o != r && g == group && new.facts.contains_key(o))
    };
    let mut out = Vec::new();
    for (r, (f, _)) in &new.facts {
        let old = old.facts.get(r).map(|(was, _)| was);
        let how = match old {
            Some(was) if was.key != f.key => "now",
            None if same_place && !had.contains(f.key.as_str()) => "new",
            _ => continue,
        };
        let says_the_same = old.is_some_and(|was| was.content == f.content);
        let change = Change {
            how,
            fact: f.clone(),
            was: old.filter(|_| !says_the_same).cloned(),
            is_look: says_the_same,
        };
        out.push((*r, change));
    }
    if same_place {
        for (r, (f, group)) in &old.facts {
            let gone = !new.facts.contains_key(r) && !has.contains(f.key.as_str());
            if gone && stays(r, group) {
                let change = Change {
                    how: "gone",
                    fact: f.clone(),
                    was: None,
                    is_look: false,
                };
                out.push((*r, change));
            }
        }
    }
    out.sort_by_key(|(r, c)| (c.how, *r));
    out.into_iter().map(|(_, c)| c).collect()
}
