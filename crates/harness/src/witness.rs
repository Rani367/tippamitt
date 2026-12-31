//! What Rust itself saw happen during a task: how the Mac looked at the start, which inputs landed, and what was
//! different afterwards. A claim that a task is done is checked against this and against the screen as it is now.

use crate::days::{dates, names_a_day, today};
use crate::forms::{is_same, order};
use crate::grammar::takes_text;
use crate::made::{Again, Field, Ledger, Listed, Look as Window, begins_with};
use crate::routine::awaited;
use crate::snapshot::{
    fingerprint, is_clock, is_entry, is_renaming, is_static, line, prune, quote, unbroken,
};
use crate::times::{Entry, times};
use crate::words::{joins_words, same, telling};
use contract::{Effect, Element, Ref, Snapshot, WindowRef};
use policy::{clean, normalise, place_of, takes_away};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

/// A page that is replaced as a whole changes everywhere, which says nothing.
const MAX_CHANGES: usize = 24;
/// Changes kept for one input.
const MAX_KEPT: usize = 10;
/// Inputs that the check is told about.
const MAX_TOLD: usize = 40;
/// What the account says about a step of which nothing could be read back.
const UNSEEN: &str = "sent, effect not seen";

/// One element in the words that a model is shown.
#[derive(Clone, Debug)]
pub struct Fact {
    r: Ref,
    /// Role, name, value and state, for comparing two looks.
    key: String,
    /// The same without what is selected or unfolded.
    content: String,
    /// Forms in which it may be quoted.
    forms: Vec<String>,
    /// The line that the prompt shows, without the reference.
    pub shown: String,
    /// Its name and value.
    pub says: String,
    /// What it may be called: the first line of its name, its label and its value, up to a comma.
    titles: Vec<String>,
    /// The row or the words beside it.
    place: Option<String>,
    /// The day that its list is about, as in the columns of a week.
    day: Option<String>,
    /// Part of the list of places beside the contents.
    is_place: bool,
    /// It says how something is set, and not only what is there.
    is_setting: bool,
    /// It is selected or unfolded.
    is_picked: bool,
    is_field: bool,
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

    pub fn titles(&self) -> impl Iterator<Item = &str> {
        self.titles.iter().map(String::as_str)
    }

    /// Its title and all it says, unless somebody typed it.
    pub fn entry(&self) -> Option<Entry<'_>> {
        let title = self.titles.first().filter(|_| !self.is_field)?;
        let place = self.place.as_ref().filter(|p| names_a_day(p));
        let place = place.or(self.day.as_ref()).or(self.place.as_ref());
        Some(Entry {
            title,
            says: &self.says,
            place: place.map_or("", String::as_str),
        })
    }

    /// The same for the account of what was made. Only what can stand for something that somebody keeps.
    fn listed(&self) -> Option<Listed<'_>> {
        let role = self.shown.split(' ').next().unwrap_or_default();
        let is_thing = is_entry(role) || matches!(role, "button" | "image");
        (is_thing && !self.is_field && !self.titles.is_empty()).then(|| Listed {
            r: self.r,
            titles: self.titles().collect(),
            is_place: self.is_place,
        })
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
    normalise(&unbroken(s)).replace(' ', "")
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
    /// What was typed, and what went along with something that was sent.
    said: Vec<String>,
    line: Option<String>,
    sent: bool,
    outcome: Outcome,
    reach: Reach,
    changes: Vec<Change>,
    /// More happened than that something was selected.
    has_effect: bool,
    /// The title of the window in which it landed.
    place: String,
    app: String,
    window: Option<WindowRef>,
    brings_a_file: bool,
    beside: Option<String>,
}

#[derive(Clone, Debug)]
enum Outcome {
    Confirmed(String),
    /// Sent, and nothing told whether it worked.
    Unseen,
}

/// An entry of a list, and the title of the window that showed it last.
#[derive(Clone, Debug)]
struct Seen {
    name: String,
    place: String,
    /// It can be opened and has something inside.
    is_folder: bool,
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
    /// Typed into a field of one line.
    pub line: Option<String>,
    /// It may have reached other people or cost money.
    pub sent: bool,
    pub effect: &'a Effect,
    pub reach: Reach,
    /// The field that it was typed into, as it was before.
    pub field: Option<Field>,
    /// It went to another entry, window or app.
    pub leaves: bool,
    /// What it brings goes into a folder and shows nothing here. That it did something is all that is known.
    pub brings_a_file: bool,
    /// What it belongs to, if several controls here have the same name, as each lamp in a shop has a button to add it.
    pub beside: Option<String>,
}

struct Look {
    window: WindowRef,
    app: String,
    /// Its title without counters, see [`place_key`].
    place: String,
    title: String,
    facts: HashMap<Ref, (Fact, Option<String>)>,
}

/// One line of what happened, and the words that are looked for if somebody points at it as proof.
pub struct Told {
    pub shown: String,
    pub proof: String,
    /// Where something came into a list, by the title of its window.
    pub arrived_in: Option<String>,
}

/// Where a quote was found, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Found {
    /// It changed during the task, or an input was confirmed to have done it.
    Done,
    /// It is on screen now and was not when the task began.
    Shown,
    /// It was typed into a field that is gone, and nothing shows what came of it.
    Typed,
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
    /// What came up in a window that was there before, after something was done in it.
    appeared: HashSet<Ref>,
    last: Option<Look>,
    landed: Vec<Landed>,
    titles: HashSet<String>,
    /// The telling words in them.
    title_words: HashSet<String>,
    /// The title of the window as it is now.
    place: String,
    apps: HashSet<String>,
    /// Every telling word that a window showed.
    vocabulary: HashSet<String>,
    /// The window in which an entry of a list was last seen, by its name.
    whereabouts: HashMap<String, Seen>,
    /// What Tip has carried from one place to another: its name, where it was and where it is.
    carried: Vec<[String; 3]>,
    /// Steps that the person said no to.
    declined: Vec<String>,
    /// Something was waited for, and it has come.
    has_waited: bool,
    /// How many inputs had landed when the person put something else in the place of what they had asked for.
    corrected_at: Option<usize>,
    /// What Tip has made himself.
    pub made: Ledger,
    /// Values that a field has taken, to see whether it keeps them.
    held: Vec<Held>,
    /// The fields that have given back their value, in the window as it was seen last.
    slips: Vec<(Ref, String, String)>,
    /// What windows said that nobody has typed, line by line, each with its app. Values are mostly taken from there.
    read: Vec<(String, String)>,
    /// Every word with a digit in it that a window has shown, such as "27", "506" and "m5".
    numbers: HashSet<String>,
    /// The window as it was when all this was last looked through, to leave out looks at which nothing is new.
    print: Option<(u64, Option<Ref>, usize)>,
}

/// A value that a field has taken.
#[derive(Clone, Debug)]
struct Held {
    window: Option<WindowRef>,
    r: Ref,
    name: String,
    /// What it held before, and what it held right after.
    was: String,
    is: Option<String>,
}

fn title_of(s: &Snapshot) -> String {
    // Counters such as "98 messages" come and go in the same window.
    normalise(&s.window.title.replace(char::is_numeric, ""))
}

/// The title of a window without the numbers that only count what is in it, as in "Notes, 44 notes" and "Inbox (3)". A
/// year or the number of a room belongs to the name.
fn place_key(title: &str) -> String {
    let is_number = |w: &str| w.chars().all(|c| c.is_ascii_digit());
    let bare: Vec<&str> = title.split_whitespace().collect();
    let counts = |i: usize| {
        let word = bare[i];
        let next = bare.get(i + 1).and_then(|n| n.chars().next());
        let is_enclosed = word.starts_with('(') && word.ends_with(')');
        let inside = word.trim_matches(['(', ')', ',']);
        is_number(inside) && (is_enclosed || next.is_some_and(char::is_lowercase))
    };
    let kept: Vec<&str> = (0..bare.len())
        .filter(|i| !counts(*i))
        .map(|i| bare[i])
        .collect();
    normalise(&kept.join(" "))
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
                normalise(&unbroken(&shown)),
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
            let day = e.group.clone().filter(|g| names_a_day(g));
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
                r: e.r,
                offers,
                switch,
                key,
                content,
                forms: forms.into_iter().filter(|f| !f.is_empty()).collect(),
                shown,
                says: format!("{name} {value}"),
                titles: [&name, x.label.unwrap_or_default(), &value]
                    .into_iter()
                    .filter_map(title_in)
                    .collect(),
                place: place.map(|p| p.words),
                day,
                is_place: in_sidebar(e),
                is_setting,
                is_picked: e.states.selected || e.states.expanded == Some(true),
                is_field: takes_text(e),
            };
            (e.r, fact, e.group.clone())
        })
        .collect()
}

/// What a text would be called, without what is said about it.
fn title_in(text: &str) -> Option<String> {
    let first = text.trim().lines().next()?.split(", ").next()?;
    let bare = match first.rsplit_once('.') {
        Some((stem, ending)) if (2..=5).contains(&ending.len()) => stem,
        _ => first,
    };
    (!bare.trim().is_empty()).then(|| bare.to_string())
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

/// Where something was dragged to, by its name.
fn dropped_on(label: &str) -> Option<String> {
    let (_, goal) = label.strip_prefix("Drag ")?.rsplit_once(" to \"")?;
    goal.strip_suffix('"').map(str::to_string)
}

/// Part of the list of places beside the contents of a window.
pub fn in_sidebar(e: &Element) -> bool {
    e.group
        .as_deref()
        .is_some_and(|g| g.to_lowercase().contains("sidebar"))
}

/// Lists of files say what each of them is, and what has something inside can be unfolded.
fn is_folder(row: &Element, all: &[Element]) -> bool {
    const KIND: &str = "folder ordner dossier carpeta cartella pasta";
    let is_said = normalise(&row.name)
        .split(' ')
        .any(|w| KIND.split(' ').any(|k| k == w));
    let after = all.iter().skip_while(|e| e.r != row.r).skip(1);
    let mut inside = after.take_while(|e| e.depth > row.depth);
    is_said || row.states.expanded.is_some() || inside.any(|e| e.role == "disclosure")
}

fn makes_a_folder(l: &Landed) -> bool {
    let key = normalise(l.key());
    key == "cmd shift n" || key.contains("new folder")
}

impl Witness {
    /// Take in a look at the screen. The first one of a task shows how things were.
    pub fn see(&mut self, s: &Snapshot) {
        let facts = facts(s);
        let title = title_of(s);
        self.titles.insert(letters(&s.window.title));
        self.title_words.extend(telling(&s.window.title));
        self.apps.insert(letters(&s.app.name));
        self.apps.extend(telling(&s.app.name));
        for (_, f, _) in &facts {
            self.vocabulary.extend(telling(&f.shown));
        }
        for x in prune(s.elements.iter()) {
            if is_entry(&x.element.role) {
                let name = letters(x.label.unwrap_or(&x.element.name));
                let seen = Seen {
                    name: clean(x.label.unwrap_or(&x.element.name)),
                    place: clean(&s.window.title),
                    is_folder: is_folder(x.element, &s.elements),
                };
                if in_sidebar(x.element) {
                    // It leads there from every window, and is in none of them.
                    let nowhere = Seen {
                        place: String::new(),
                        ..seen
                    };
                    self.whereabouts.entry(name).or_insert(nowhere);
                } else {
                    self.see_what_came(&name, &seen);
                    self.whereabouts.insert(name, seen);
                }
            }
        }
        let is_first = self.last.is_none();
        let reveals = self.landed.last().is_none_or(Landed::scrolls);
        let is_known = |l: &Look| l.window == s.window.window && l.title == title;
        let has_acted = self.landed.last().is_some_and(|l| l.reach > Reach::Looks);
        let is_made = has_acted && self.last.as_ref().is_some_and(is_known);
        for (r, f, _) in &facts {
            let is_new = !self.first.contains_key(r);
            if is_new && is_made {
                self.appeared.insert(*r);
            }
            self.first.entry(*r).or_insert_with(|| f.key.clone());
            if is_first || (reveals && is_new) {
                self.before.insert(f.key.clone());
            }
        }
        let facts: HashMap<_, _> = facts.into_iter().map(|(r, f, g)| (r, (f, g))).collect();
        let now = Look {
            window: s.window.window,
            app: s.app.name.clone(),
            place: place_key(&s.window.title),
            title,
            facts,
        };
        let print = Some((fingerprint(s), s.focus, self.landed.len()));
        if self.print != print {
            self.print = print;
            self.see_what_was_made(s, &now);
            self.see_what_holds(s);
            self.read_lines(s);
        }
        if let Some(last) = &self.last
            && (last.window, &last.title) != (now.window, &now.title)
            && let Some(input) = self.landed.last_mut()
        {
            input.has_effect = true;
        }
        if let Some(last) = &self.last
            && last.window == now.window
            && let Some(input) = self.landed.last_mut().filter(|l| !l.scrolls())
        {
            let mut changes = changes(last, &now);
            let gone = changes
                .iter()
                .filter(|c| c.how == "gone" && c.fact.shown.starts_with("row "));
            let dropped: Vec<(String, String)> = dropped_on(&input.label)
                .map(|goal| {
                    gone.filter_map(|c| Some((c.fact.titles.last()?.clone(), goal.clone())))
                        .collect()
                })
                .unwrap_or_default();
            input.has_effect |= changes.iter().any(|c| !c.is_look);
            if changes.len() <= MAX_CHANGES {
                // When a form opens as well, what now says something else and what is selected matters most.
                changes.sort_by_key(|c| (c.is_look, c.how != "now", !c.fact.is_picked));
                changes.truncate(MAX_KEPT);
                for c in changes {
                    let is_known = |k: &Change| (k.how, &k.fact.key) == (c.how, &c.fact.key);
                    if !input.changes.iter().any(is_known) {
                        input.changes.push(c);
                    }
                }
            }
            let from = self.place.clone();
            for (name, goal) in dropped {
                self.carry(&name, from.clone(), goal);
            }
        }
        self.last = Some(now);
        self.place = clean(&s.window.title);
    }

    /// An entry that stood somewhere else until the last step, which was more than a look, was carried here by it.
    fn see_what_came(&mut self, name: &str, seen: &Seen) {
        let was = self.whereabouts.get(name).map(|s| s.place.clone());
        let has_acted = self.landed.last().is_some_and(|l| l.reach == Reach::Acts);
        if let Some(was) = was.filter(|p| has_acted && !p.is_empty() && *p != seen.place) {
            self.carry(&seen.name, was, seen.place.clone());
        }
    }

    fn carry(&mut self, name: &str, from: String, to: String) {
        self.carried.retain(|[n, ..]| n != name);
        self.carried.push([name.into(), from, to]);
    }

    /// What Tip has taken away from the place in front in this task, and where it is now. Whoever comes back for it would
    /// look for it in vain.
    pub fn went_from_here(&self) -> impl Iterator<Item = (&str, &str)> {
        let gone = self
            .carried
            .iter()
            .filter(|[_, from, _]| *from == self.place);
        gone.map(|[name, _, to]| (name.as_str(), to.as_str()))
    }

    fn see_what_was_made(&mut self, s: &Snapshot, now: &Look) {
        let same = self
            .last
            .as_ref()
            .filter(|l| (l.window, &l.title) == (now.window, &now.title));
        let gone = same
            .filter(|_| self.made.has_any())
            .map_or(Vec::new(), |last| changes(last, now));
        let gone: Vec<Fact> = gone
            .into_iter()
            .filter(|c| c.how == "gone")
            .map(|c| c.fact)
            .collect();
        self.made.see(&Window {
            app: &now.app,
            place: &now.place,
            title: &clean(&s.window.title),
            entries: now.listed(),
            is_naming: is_renaming(s),
            gone: gone.iter().filter_map(Fact::listed).collect(),
        });
    }

    /// Whether the fields still hold what they took. Some give it back as soon as another field gets the keyboard.
    fn see_what_holds(&mut self, s: &Snapshot) {
        let here = self
            .held
            .iter_mut()
            .filter(|h| h.window == Some(s.window.window));
        for h in here {
            let live = s.elements.iter().find(|e| e.r == h.r && !e.secure);
            if let Some(e) = live {
                h.is.get_or_insert_with(|| e.value.clone().unwrap_or_default());
            }
        }
        self.slips = self.slipped(s);
    }

    /// The same as [`Self::slipped`] for the last look.
    pub fn slips(&self) -> &[(Ref, String, String)] {
        &self.slips
    }

    /// Fields that hold again what they held before, although they had taken something else: the reference and name of
    /// each, and what it lost.
    pub fn slipped(&self, s: &Snapshot) -> Vec<(Ref, String, String)> {
        let here = self
            .held
            .iter()
            .filter(|h| h.window == Some(s.window.window));
        here.filter_map(|h| {
            let e = s.elements.iter().find(|e| e.r == h.r)?;
            let now = e.value.as_deref().unwrap_or_default();
            let took = h.is.as_deref().filter(|is| *is != h.was)?;
            // "9:00" that turns into "09:00" is still there, only written in the way of the field.
            let is_kept =
                is_same(took, now, order(s, today())) || normalise(took) == normalise(now);
            (now == h.was && !is_kept).then(|| (h.r, h.name.clone(), took.to_string()))
        })
        .collect()
    }

    /// Words of a mail, a page or a chat, for telling later from which of its lines a value came.
    fn read_lines(&mut self, s: &Snapshot) {
        /// More than a person reads in one task.
        const NUMBERS: usize = 4_000;
        for e in s.elements.iter().filter(|e| !e.secure) {
            if self.numbers.len() < NUMBERS {
                self.numbers.extend(numbers(&e.name));
                self.numbers
                    .extend(e.value.as_deref().map(numbers).unwrap_or_default());
            }
        }
        const MOST: usize = 600;
        const LONGEST: usize = 160;
        let is_text = |e: &&Element| !e.secure && (is_static(e) || e.multiline || e.role == "text");
        let texts = s.elements.iter().filter(is_text);
        let texts = texts.flat_map(|e| e.value.as_deref().unwrap_or(&e.name).lines());
        for l in texts.map(clean) {
            let is_own = || {
                self.landed
                    .iter()
                    .flat_map(|w| &w.said)
                    .any(|t| t.contains(&l))
            };
            let fits = l.contains(' ') && l.chars().count() <= LONGEST && self.read.len() < MOST;
            if fits && !self.read.iter().any(|(_, known)| *known == l) && !is_own() {
                self.read.push((s.app.name.clone(), l));
            }
        }
    }

    /// The one line of another app that a typed value was read in, for a value that is only a part of it. A model easily
    /// takes the wrong one of two that stand close together.
    fn source_of(&self, value: &str, app: &str) -> Option<&str> {
        const LONGEST: usize = 60;
        let own = normalise(value);
        if own.is_empty() || value.contains('\n') || value.chars().count() > LONGEST {
            return None;
        }
        let holds = |(from, l): &&(String, String)| {
            let line = normalise(l);
            from != app && line != own && format!(" {line} ").contains(&format!(" {own} "))
        };
        let mut lines = self.read.iter().filter(holds);
        let (_, first) = lines.next()?;
        lines.next().is_none().then_some(first.as_str())
    }

    /// The values of an answer that nothing has shown since the task began, such as "m1" or "560". `known` is what the window
    /// shows now, with what the person said and today's date. A small number may be a count or an hour, and one more or less
    /// is rounded.
    pub fn never_shown(&self, answer: &str, known: &str) -> Vec<String> {
        const COUNTS: u64 = 60;
        let known = numbers(known);
        let shown = || known.iter().chain(&self.numbers);
        let is_new = |n: &String| match n.parse::<u64>() {
            Ok(n) => {
                n > COUNTS && !shown().any(|s| s.parse::<u64>().is_ok_and(|s| s.abs_diff(n) <= 1))
            }
            Err(_) => !shown().any(|s| s == n),
        };
        let mut new: Vec<String> = numbers(answer).into_iter().filter(is_new).collect();
        new.sort_unstable();
        new
    }

    /// Whether the answer has numbers that the window does not show, and all of them were seen since the task began. They
    /// come from a page that was left again.
    pub fn is_from_an_earlier_page(&self, answer: &str, window: &str) -> bool {
        let (wanted, here) = (numbers(answer), numbers(window));
        wanted.iter().any(|n| !here.contains(n))
            && wanted
                .iter()
                .all(|n| here.contains(n) || self.numbers.contains(n))
    }

    /// A place that was read in a line with another time than the one at which the entry begins, while a line with that time
    /// was read as well, as in "Departs 08:42 from Harbour" and "Arrives 10:05 at the Centre". Says the place, its line and
    /// the other one.
    pub fn place_of_another_time(&self, begins: u32) -> Option<(&str, &str, &str)> {
        const PLACES: &str =
            "location place where ort lugar ubicacion lieu luogo posizione localizacao";
        let is_place = |l: &&Landed| {
            let field = l.label.rsplit_once(" into ").map(|(_, f)| normalise(f));
            field.is_some_and(|f| f.split(' ').any(|w| PLACES.split(' ').any(|p| p == w)))
        };
        let last = self.landed.iter().rfind(is_place)?;
        let typed = last.line.as_deref()?;
        let own = self.source_of(typed, &last.app)?;
        let is_at = |l: &str| crate::times::times(l).as_slice() == [begins];
        let (from, _) = self.read.iter().find(|(_, l)| l == own)?;
        let mut others = self.read.iter().filter(|(app, l)| app == from && is_at(l));
        let (_, right) = others.next().filter(|_| others.next().is_none())?;
        let is_other = crate::times::times(own).len() == 1 && !is_at(own);
        is_other.then_some((typed, own, right.as_str()))
    }

    /// What was put into a basket and not taken out of it again, by the words beside each button.
    pub fn put_in_basket(&self) -> impl Iterator<Item = &str> {
        const PUTS: &str = "add basket cart bag warenkorb panier cesta carrito carrello cestino";
        let deeds = || {
            self.landed
                .iter()
                .enumerate()
                .filter(|(_, l)| l.reach == Reach::Acts)
        };
        let puts = |l: &Landed| {
            let key = normalise(l.key());
            !policy::takes_away(l.key()) && key.split(' ').any(|w| PUTS.split(' ').any(|p| p == w))
        };
        deeds()
            .filter(move |(_, l)| puts(l))
            .filter_map(move |(at, l)| {
                let beside = l.beside.as_deref()?;
                let is_back = |(i, o): (usize, &Landed)| {
                    i > at && o.beside == l.beside && policy::takes_away(o.key())
                };
                (!deeds().any(is_back)).then_some(beside)
            })
    }

    pub fn landed(&mut self, input: Input<'_>) {
        let outcome = match input.effect {
            Effect::Confirmed { detail } if input.sent => {
                Outcome::Confirmed(format!("{detail}, and with that it is out"))
            }
            Effect::Confirmed { detail } => Outcome::Confirmed(detail.clone()),
            Effect::Unknown => Outcome::Unseen,
            // It did nothing.
            Effect::NoVisibleChange => return,
        };
        self.declined.retain(|d| d != input.label);
        self.keep_account(&input);
        self.landed.push(Landed {
            label: input.label.to_string(),
            said: input.said,
            line: input.line,
            sent: input.sent,
            outcome,
            reach: input.reach,
            changes: Vec::new(),
            brings_a_file: input.brings_a_file,
            beside: input.beside,
            has_effect: false,
            place: self.place.clone(),
            app: self
                .last
                .as_ref()
                .map(|l| l.app.clone())
                .unwrap_or_default(),
            window: self.last.as_ref().map(|l| l.window),
        });
    }

    /// What this input means for what Tip has made, and for the values that fields hold.
    fn keep_account(&mut self, input: &Input<'_>) {
        let Some(last) = &self.last else {
            return;
        };
        if input.sent {
            self.held.clear();
            return self.made.sent(&last.app);
        }
        let Some((field, text)) = input.field.as_ref().zip(input.said.first()) else {
            let did = input.reach == Reach::Acts;
            // Another entry may have a field of the same name. Only the way to the next field stays in this form.
            if input.leaves || (did && input.label != "Press tab") {
                self.held.clear();
            }
            return self
                .made
                .pressed(&last.app, key_of(input.label), did, input.leaves);
        };
        if input.reach != Reach::Acts {
            return;
        }
        let place = (last.app.as_str(), last.place.as_str(), self.place.as_str());
        self.made.typed(place, &last.listed(), field, text);
        if let Some(r) = field.r.filter(|_| !field.multiline) {
            self.held.retain(|h| h.r != r);
            self.held.push(Held {
                window: Some(last.window),
                r,
                name: field.name.clone(),
                was: field.value.clone(),
                is: None,
            });
        }
    }

    pub fn declined(&mut self, label: &str) {
        self.declined.push(label.to_string());
    }

    /// What the request had to wait for has come, which no window may show any more.
    pub fn waited(&mut self) {
        self.has_waited = true;
    }

    /// Whether this only says that something has come for which Tip has waited, as "the export is finished".
    pub fn is_what_came(&self, need: &str, request: &str) -> bool {
        let Some((clause, _)) = awaited(request).filter(|_| self.has_waited) else {
            return false;
        };
        /// "Is done exporting" and "the export has finished" say the same.
        const ENDED: &str = "finish finished done complete completed ended over ready through";
        let (mut about, clause) = (telling(need), telling(&clause));
        about.retain(|w| !ENDED.split(' ').any(|e| e == w));
        !about.is_empty() && about.iter().all(|w| clause.iter().any(|c| same(c, w)))
    }

    /// The person has just asked for something else instead.
    pub fn corrected(&mut self) {
        self.corrected_at = Some(self.landed.len());
    }

    /// The last thing that was done for a choice that the person has replaced since then, if nothing shows that it was
    /// taken back or changed.
    pub fn left_standing(&self) -> Option<&str> {
        let (before, after) = self
            .landed
            .split_at(self.corrected_at?.min(self.landed.len()));
        let deed = before.iter().rfind(|l| l.reach == Reach::Acts)?;
        let undoes = |c: &Change| match c.how {
            "gone" => true,
            "now" => c.fact.is_setting || c.fact.offers == Offers::Nothing,
            _ => false,
        };
        // "Basket, 1 item" that says "2 items" now is no less than before.
        let counts = |l: &Landed, gone: &Change| {
            let bare = |f: &Fact| letters(&f.says).replace(|c: char| c.is_numeric(), "");
            let mut others = l.changes.iter().filter(|c| c.how != "gone");
            others.any(|c| bare(&c.fact) == bare(&gone.fact))
        };
        let is_undone = |l: &Landed| {
            let mut changes = l.changes.iter().filter(|c| !c.is_look && undoes(c));
            takes_away(&l.label) || changes.any(|c| c.how != "gone" || !counts(l, c))
        };
        (!after.iter().any(is_undone)).then_some(deed.label.as_str())
    }

    /// Something of the request that was filled in and then typed over in the same field, and that stands nowhere now. A
    /// day or a time may be written in another way by then, which is judged elsewhere.
    pub fn typed_over(
        &self,
        request: &str,
        screen: &[(Ref, Fact, Option<String>)],
    ) -> Option<&str> {
        let asked = telling(request);
        let since = self.corrected_at.unwrap_or(0).min(self.landed.len());
        let landed = &self.landed[since..];
        landed.iter().enumerate().find_map(|(i, first)| {
            // Trying another word in a search takes nothing back.
            let line = first
                .line
                .as_deref()
                .filter(|_| first.reach == Reach::Acts)?;
            let words = telling(line);
            let is_asked = !words.is_empty() && words.iter().all(|w| asked.contains(w));
            if !is_asked || !times(line).is_empty() || !dates(line).is_empty() {
                return None;
            }
            let has_all = |text: &str| {
                let there = telling(text);
                words.iter().all(|w| there.contains(w))
            };
            let later = &landed[i + 1..];
            // Fields without a name cannot be told apart, such as those for the names of files.
            let is_same_field = |l: &&Landed| {
                let is_named = !l.key().is_empty() && l.key() == first.key();
                l.line.is_some() && l.window == first.window && is_named
            };
            let last = later.iter().rfind(is_same_field)?;
            let stands = last.line.as_deref().is_some_and(has_all)
                || later.iter().flat_map(|l| &l.said).any(|s| has_all(s))
                || screen.iter().any(|(_, f, _)| has_all(&f.says));
            (!stands).then_some(line)
        })
    }

    /// Something of the request that was filled in and was gone from its field after that, with nothing to show for it, as
    /// when the button that opened a quick entry is pressed once more.
    pub fn vanished(&self, request: &str, screen: &[(Ref, Fact, Option<String>)]) -> Option<&str> {
        let asked = telling(request);
        let since = self.corrected_at.unwrap_or(0);
        let landed = self.landed.iter().enumerate().skip(since);
        landed.into_iter().find_map(|(i, l)| {
            let line = l.line.as_deref().filter(|_| l.reach == Reach::Acts)?;
            let mut words = telling(line);
            words.retain(|w| !w.chars().all(|c| c.is_ascii_digit()));
            if words.is_empty() || !words.iter().all(|w| asked.contains(w)) {
                return None;
            }
            let has_all = |f: &Fact| {
                let there = telling(&f.says);
                words.iter().all(|w| there.contains(w))
            };
            let empties = |c: &Change| {
                c.fact.is_field && c.was.as_ref().is_some_and(has_all) && !has_all(&c.fact)
            };
            let mut here = self.landed[i + 1..].iter().filter(|o| o.window == l.window);
            let emptied = here.find(|o| o.changes.iter().any(empties))?;
            // It may stand in another field by then, such as the title of what came of it.
            let mut after = std::iter::once(emptied)
                .chain(here)
                .flat_map(|o| &o.changes);
            let has_come = after.any(|c| c.how != "gone" && has_all(&c.fact));
            (!has_come && !self.came_of(line, i, screen)).then_some(line)
        })
    }

    /// A button that was pressed again and again, and how often. Each time may have added one more.
    pub fn pressed_again(&self) -> Option<(&str, usize)> {
        let presses = |l: &&Landed| l.reach == Reach::Acts && l.label.starts_with("Click ");
        let last = self.landed.iter().rev().find(presses)?;
        let times = self.landed.iter().filter(|l| l.label == last.label).count();
        (times > 1).then_some((last.label.as_str(), times))
    }

    /// A folder that was made in this task and into which nothing has come since, by its name.
    pub fn left_empty(&self) -> Option<&str> {
        let at = self.landed.iter().rposition(makes_a_folder)?;
        let name = self.landed[at..].iter().find_map(|l| l.line.as_deref())?;
        let is_there = |l: &Landed| letters(&l.place) == letters(name);
        let arrives = |c: &Change| c.how == "new" && c.fact.shown.starts_with("row ");
        let has_any = self
            .landed
            .iter()
            .any(|l| is_there(l) && l.changes.iter().any(arrives));
        (!has_any).then_some(name)
    }

    /// The window in which a folder was made in this task.
    pub fn made_a_folder_in(&self) -> Option<String> {
        let made = self.landed.iter().rfind(|l| makes_a_folder(l))?;
        Some(made.place.clone())
    }

    /// How many things a counter such as "Basket, 5 items" shows in the end, if it is about one of these words.
    pub fn counted(&self, about: &HashSet<String>) -> Option<u32> {
        let changes = self.landed.iter().flat_map(|l| &l.changes);
        let mut counts = changes.filter(|c| c.how != "gone").filter_map(|c| {
            let says = normalise(&c.fact.says);
            let numbers = says.split(' ').filter_map(|w| w.parse::<u32>().ok());
            let [number] = numbers.collect::<Vec<_>>()[..] else {
                return None;
            };
            telling(&says)
                .iter()
                .any(|w| about.contains(w))
                .then_some(number)
        });
        counts.next_back()
    }

    /// An entry that was made twice in this task and stands twice in the list, down to the last word.
    pub fn made_twice(&self, screen: &[(Ref, Fact, Option<String>)]) -> Option<String> {
        let mut seen: HashSet<&str> = HashSet::new();
        let made = screen.iter().filter(|(r, f, _)| {
            f.shown.starts_with("row ")
                && !f.says.trim().is_empty()
                && self.appeared.contains(r)
                && self.is_news(*r, f)
        });
        let mut twice = made.filter(|(_, f, _)| !seen.insert(f.says.as_str()));
        twice.next().map(|(_, f, _)| clean(&f.says))
    }

    /// What Tip has to put in order before he is done.
    pub fn is_untidy(&self, request: &str) -> Option<String> {
        self.made.is_untidy(request, |outer, inner| {
            let seen = self.whereabouts.get(&letters(inner));
            seen.is_some_and(|s| letters(&s.place) == letters(outer))
        })
    }

    /// An entry that was made in one list, while the person has named another one that is there, as in "on my errands list".
    /// Says which entry, where it stands and where it belongs.
    pub fn in_the_wrong_list(&self, request: &str) -> Option<(String, String, String)> {
        const LISTS: &str = "list folder calendar album notebook liste ordner kalender lista carpeta calendario dossier calendrier cartella pasta";
        const INTO: &str = "in under unter im en dans sotto em";
        let said = format!(" {} ", normalise(request));
        let is_named = |place: &str| {
            let is_said = |words: String| said.contains(&format!(" {words} "));
            let is_list =
                |k: &str| is_said(format!("{place} {k}")) || is_said(format!("{k} {place}"));
            !place.is_empty()
                && (LISTS.split(' ').any(is_list)
                    || INTO.split(' ').any(|i| is_said(format!("{i} {place}"))))
        };
        // What leads there from every window has no place of its own.
        let ways = self.whereabouts.values().filter(|s| s.place.is_empty());
        let mut goals: Vec<(String, &str)> = ways
            .map(|s| (place_key(&s.name), s.name.as_str()))
            .map(|(key, name)| {
                (
                    key.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ')
                        .to_string(),
                    name,
                )
            })
            .filter(|(key, _)| is_named(key) && !self.apps.contains(&letters(key)))
            .collect();
        goals.sort_unstable();
        goals.dedup_by(|a, b| a.0 == b.0);
        let [(goal, shown)] = goals.as_slice() else {
            return None;
        };
        let is_there = |name: &str| {
            let mut seen = self.whereabouts.values();
            let name = normalise(name);
            let has_come = seen
                .any(|s| begins_with(&normalise(&s.name), &name) && place_key(&s.place) == *goal);
            // It may have been chosen in the form of the entry.
            let is_chosen =
                |l: &Landed| l.reach == Reach::Acts && begins_with(&normalise(l.key()), goal);
            has_come || self.landed.iter().any(is_chosen)
        };
        let (name, place) = self.made.rows().find(|(name, _)| !is_there(name))?;
        let is_goal = letters(name) == letters(goal) || place_key(place) == *goal;
        (!is_goal).then(|| (name.to_string(), place.to_string(), (*shown).to_string()))
    }

    /// The person has named a folder and one inside of it, as in "in Papers, Taxes", and everything went into the outer
    /// one. Says which two these are.
    pub fn stopped_short(&self, request: &str) -> Option<(String, String)> {
        const FILLERS: &str = "in into inside to the my folder folders of under and there s is a im den ordner \
dans le dossier en la carpeta";
        /// Between the two names are only words that say how they belong together.
        const APART: usize = 4;
        let normal = normalise(request);
        let words: Vec<&str> = normal.split(' ').collect();
        let places_of = |name: &str| -> Vec<(usize, usize)> {
            let name = normalise(name);
            let own: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
            let at = words.windows(own.len().max(1)).enumerate();
            at.filter(|(_, w)| *w == own)
                .map(|(i, _)| (i, i + own.len()))
                .collect()
        };
        let is_path = |a: &str, b: &str| {
            let between = |from: usize, to: usize| {
                to >= from
                    && to - from <= APART
                    && words[from..to]
                        .iter()
                        .all(|w| FILLERS.split(' ').any(|f| f == *w))
            };
            let (a, b) = (places_of(a), places_of(b));
            a.iter()
                .any(|x| b.iter().any(|y| between(x.1, y.0) || between(y.1, x.0)))
        };
        let mut arrived: Vec<(String, String)> = Vec::new();
        for l in self.landed.iter().filter(|l| l.reach == Reach::Acts) {
            let goal = dropped_on(&l.label);
            let new = l
                .changes
                .iter()
                .filter(|c| c.how == "new" && c.fact.shown.starts_with("row "));
            let new = new.filter_map(|c| c.fact.titles.iter().last());
            let place = goal.clone().unwrap_or_else(|| l.place.clone());
            arrived.extend(new.map(|n| (letters(&place), letters(n))));
            if goal.is_some() || makes_a_folder(l) {
                arrived.push((letters(&place), String::new()));
            }
        }
        let is_inner = |s: &&Seen| {
            let (outer, own) = (letters(&s.place), letters(&s.name));
            let has_come = arrived.iter().any(|(place, _)| *place == outer);
            let is_reached = arrived
                .iter()
                .any(|(place, name)| *place == own || *name == own);
            let is_ours = || self.made.names().any(|n| letters(n) == own);
            s.is_folder
                && has_come
                && !is_reached
                && outer != own
                && !is_ours()
                && is_path(&s.place, &s.name)
        };
        let inner = self
            .whereabouts
            .values()
            .filter(is_inner)
            .min_by_key(|s| &s.name)?;
        Some((inner.place.clone(), inner.name.clone()))
    }

    /// What the window says about the only thing that was made in this task, if that is all there is of its name.
    pub fn line_of_the_one(&self, screen: &[(Ref, Fact, Option<String>)]) -> Option<String> {
        let name = self.made.only_one()?;
        let is_line = |f: &&Fact| {
            let listed = f.listed().filter(|l| !l.is_place);
            listed.is_some() && begins_with(&normalise(&f.says), name)
        };
        let mut lines = screen.iter().map(|(_, f, _)| f).filter(is_line);
        let line = lines.next()?;
        lines.next().is_none().then(|| line.says.trim().to_string())
    }

    /// Whether the one entry that is selected in this window was made by Tip himself.
    pub fn picked_own(&self, s: &Snapshot) -> Option<Ref> {
        let facts = facts(s);
        let listed: Vec<Listed<'_>> = facts.iter().filter_map(|(_, f, _)| f.listed()).collect();
        let title = normalise(&s.window.title);
        let picked = |r: Ref| {
            let mut all = s.elements.iter();
            // The place that is open stays selected beside its contents.
            let is_place =
                |e: &Element| !e.name.trim().is_empty() && title.starts_with(&normalise(&e.name));
            all.any(|e| e.r == r && e.states.selected && !is_place(e))
        };
        let mut selected = facts
            .iter()
            .filter(|(r, f, _)| picked(*r) && !f.is_place && f.listed().is_some());
        let (r, fact, _) = selected.next().filter(|_| selected.next().is_none())?;
        let place = place_key(&s.window.title);
        self.made
            .is_own((&s.app.name, &place), &listed, &fact.listed()?)
            .then_some(*r)
    }

    /// Whether text for this field would make something once more, see [`Ledger::again`].
    pub fn would_repeat(
        &self,
        s: &Snapshot,
        field: &Field,
        text: &str,
        request: &str,
    ) -> Option<Again> {
        let place = place_key(&s.window.title);
        self.made.again((&s.app.name, &place), field, text, request)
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

    /// How many inputs did more than look around.
    pub fn count_deeds(&self) -> usize {
        self.landed
            .iter()
            .filter(|l| l.reach > Reach::Finds)
            .count()
    }

    /// All that was typed, one after the other.
    pub fn typed(&self) -> String {
        let said = self.landed.iter().flat_map(|l| &l.said);
        said.map(|s| format!("{s}\n")).collect()
    }

    pub fn has_typed(&self) -> bool {
        self.landed.iter().any(|l| !l.said.is_empty())
    }

    /// Something was sent or paid for.
    pub fn has_sent(&self) -> bool {
        self.landed.iter().any(|l| l.sent)
    }

    /// Whether these places are the one that the words name as the goal, as in "moved to Taxes". Only names that a list or
    /// a window has shown count as places, so `true` as well if there is none.
    pub fn is_goal(&self, need: &str, places: &[String]) -> bool {
        const TO: &[&str] = &["to", "into", "inside", "nach", "ins", "vers"];
        /// Mostly these only say where the goal is, as in "to Taxes in Documents".
        const IN: &[&str] = &["in", "im", "en", "a", "dans"];
        const LONGEST: usize = 5;
        let normal = normalise(need);
        let words: Vec<&str> = normal.split(' ').collect();
        // The first one, because "and rename it to Lease" may follow.
        let to = words.iter().position(|w| TO.contains(w));
        let Some(at) = to.or_else(|| words.iter().rposition(|w| IN.contains(w))) else {
            return true;
        };
        // What it is to be called is no place.
        const CALLED: &[&str] = &["rename", "renamed", "name", "named", "call", "called"];
        let rest = &words[at + 1..];
        let rest = rest.split(|w| CALLED.contains(w)).next().unwrap_or(rest);
        let mut named = Vec::new();
        let mut from = 0;
        while from < rest.len() {
            let ends = (from + 1..=rest.len().min(from + LONGEST)).rev();
            let known = ends
                .map(|end| (end, rest[from..end].concat()))
                .find(|(_, name)| {
                    self.whereabouts.contains_key(name) || self.titles.contains(name)
                });
            from = match known {
                Some((end, name)) => {
                    named.push(name);
                    end
                }
                None => from + 1,
            };
        }
        // "Into Documents, Taxes" and "to Taxes in Documents" both mean Taxes, which was seen in Documents.
        let holds_another = |outer: &String| {
            let mut others = named.iter().filter(|n| *n != outer);
            others.any(|n| {
                self.whereabouts
                    .get(n)
                    .is_some_and(|s| letters(&s.place) == *outer)
            })
        };
        let goals: Vec<&String> = named.iter().filter(|n| !holds_another(n)).collect();
        let is_there = |p: &String| goals.iter().any(|n| letters(p).contains(n.as_str()));
        named.is_empty() || places.iter().any(is_there)
    }

    /// Something that was meant to go along and stayed where it was, when the words speak of several, as in "move the
    /// reports to Taxes": it is called by the same words as what has come to these places.
    pub fn left_behind(&self, need: &str, places: &[String]) -> Option<&str> {
        let wanted = telling(need);
        let fits = |name: &str, w: &str| telling(name).iter().any(|n| same(n, w));
        let is_several = |name: &str, w: &str| {
            let one = w.strip_suffix('s').filter(|o| o.chars().count() > 3);
            one.is_some_and(|one| telling(name).contains(one))
        };
        let (there, elsewhere): (Vec<&Seen>, Vec<&Seen>) = self
            .whereabouts
            .values()
            .partition(|s| places.contains(&s.place));
        there.iter().find_map(|came| {
            let called: Vec<&String> = wanted.iter().filter(|w| fits(&came.name, w)).collect();
            if !called.iter().any(|w| is_several(&came.name, w)) {
                return None;
            }
            let mut left = elsewhere.iter();
            let is_left = |s: &&&Seen| called.iter().all(|w| fits(&s.name, w));
            left.find(is_left).map(|s| s.name.as_str())
        })
    }

    /// Whether any window of this task has shown something that says this.
    pub fn has_shown(&self, name: &str) -> bool {
        const SHORTEST: usize = 4;
        let name = letters(name);
        name.chars().count() >= SHORTEST && self.first.values().any(|key| key.contains(&name))
    }

    /// The title of the window in which something of this name was seen last, if that is not the one in front.
    pub fn last_seen_in(&self, name: &str) -> Option<&str> {
        let place = &self.whereabouts.get(&letters(name))?.place;
        (*place != self.place && !place.is_empty()).then_some(place.as_str())
    }

    /// Whether something that went out says most of this, such as "mail to Lee with the subject Keys".
    pub fn went_out_with(&self, need: &str) -> bool {
        let sent = self.landed.iter().rposition(|l| l.sent);
        let Some(at) = sent.filter(|i| matches!(self.landed[*i].outcome, Outcome::Confirmed(_)))
        else {
            return false;
        };
        let l = &self.landed[at];
        let there = telling(&format!("{} {}", l.label, l.said.join(" ")));
        let about = telling(need);
        let known = about
            .iter()
            .filter(|w| there.iter().any(|t| same(w, t)))
            .count();
        // The verb and words such as "subject" are not part of a letter.
        !about.is_empty() && known * 5 >= about.len() * 3
    }

    /// Things were opened and selected, and nothing else is known to have happened.
    pub fn only_looked(&self) -> bool {
        !self.landed.iter().any(Landed::did_something)
    }

    /// The same, also where a button brought another page, as in System Settings. Whoever only wants to know something has
    /// done no more than look then, as long as nothing was typed, set, sent or taken away.
    pub fn only_turned_pages(&self) -> bool {
        let sets = |c: &Change| {
            let f = &c.fact;
            c.how == "now" && (f.is_setting || f.is_field || f.switch.is_some())
        };
        let is_turn = |l: &Landed| {
            !l.sent
                && l.said.is_empty()
                && !l.brings_a_file
                && !takes_away(&l.label)
                && !l.changes.iter().any(sets)
        };
        self.landed.iter().all(|l| !l.did_something() || is_turn(l))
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

    /// The last thing that happened is that an entry was selected, and that changed nothing else in its window.
    pub fn only_selected(&self) -> bool {
        let last = self.landed.iter().rfind(|l| !l.scrolls());
        last.is_some_and(|l| {
            // A tab that is selected is open.
            let is_picked = l
                .changes
                .iter()
                .any(|c| c.is_look && c.fact.is_picked && !c.fact.shown.starts_with("tab "));
            self.only_looked() && l.reach == Reach::Looks && is_picked && !l.has_effect
        })
    }

    /// All that is known of the thing that this quotes is that it was selected.
    pub fn was_only_picked(&self, seen: &str) -> bool {
        let seen = letters(without_ref(seen));
        let all = self.landed.iter().flat_map(|l| &l.changes);
        let mut all = all.filter(|c| c.proves(&seen)).peekable();
        all.peek().is_some() && all.all(|c| c.is_look && c.fact.is_picked)
    }

    /// The button in front that would keep what was typed into this window, if nothing of the kind was pressed since. A
    /// window that keeps everything by itself has no such button.
    pub fn is_unsaved(&self, s: &Snapshot) -> Option<String> {
        const SAVES: &[&str] = &[
            "save",
            "save changes",
            "done",
            "apply",
            "speichern",
            "sichern",
            "fertig",
            "guardar",
            "listo",
            "enregistrer",
            "terminer",
            "salva",
            "fine",
            "salvar",
            "保存",
            "完了",
            "存储",
            "حفظ",
            "שמור",
            "שמירה",
        ];
        const KEEPS: &[&str] = &["return", "enter", "cmd s"];
        let is_here = |l: &Landed| l.window == Some(s.window.window);
        let typed =
            |l: &Landed| is_here(l) && l.reach == Reach::Acts && !l.said.is_empty() && !l.sent;
        let last = self.landed.iter().rposition(typed)?;
        let keeps = |l: &Landed| {
            let key = normalise(l.key());
            l.reach == Reach::Acts
                && (SAVES.contains(&key.as_str()) || KEEPS.iter().any(|k| key.ends_with(k)))
        };
        if self.landed[last + 1..].iter().any(keeps) {
            return None;
        }
        let mut buttons = s
            .elements
            .iter()
            .filter(|e| e.role == "button" && !e.states.disabled);
        let button = buttons.find(|e| SAVES.contains(&normalise(&e.name).as_str()))?;
        Some(clean(&button.name))
    }

    /// Words were typed into a search field, and nothing that it found was opened after that.
    pub fn only_searched(&self) -> bool {
        let last = self.landed.iter().rfind(|l| !l.scrolls());
        self.only_looked() && last.is_some_and(|l| l.reach == Reach::Finds && !l.said.is_empty())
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

    /// What happened, line by line, for the check.
    pub fn account(&self) -> Vec<Told> {
        let mut out = Vec::new();
        // Of a long task, what did something counts, and of the rest only the end.
        let acts = |l: &&Landed| l.reach > Reach::Finds;
        let extra = self.landed.len().saturating_sub(MAX_TOLD);
        let told = self.landed.iter().enumerate();
        let told = told.filter(|(i, l)| *i >= extra || acts(l)).map(|(_, l)| l);
        for l in told {
            let label = clean(&l.label);
            // Where nothing could be read back, what changed is the only thing to go by.
            let first = l.changes.iter().find(|c| !c.is_look).map(Change::line);
            let (outcome, proof) = match (&l.outcome, first) {
                (Outcome::Confirmed(detail), _) => (quote(detail, 200), None),
                (Outcome::Unseen, Some(change)) => ("done".into(), Some(change)),
                (Outcome::Unseen, None) => (UNSEEN.into(), None),
            };
            let dropped = dropped_on(&label);
            let beside = l.beside.as_ref();
            let beside = beside.map_or(String::new(), |b| format!(" beside {}", quote(b, 60)));
            let source = l
                .line
                .as_deref()
                .and_then(|line| self.source_of(line, &l.app));
            let source = source.map_or(String::new(), |s| {
                format!(", taken from the line {}", quote(s, 100))
            });
            out.push(Told {
                arrived_in: dropped.clone(),
                proof: proof.unwrap_or_else(|| format!("{label}: {outcome}")),
                shown: format!(
                    "{label}{beside} in {}: {outcome}{source}",
                    quote(&l.place, 60)
                ),
            });
            out.extend(l.changes.iter().map(|c| {
                let proof = c.line();
                let shown = if c.how == "now" {
                    proof.clone()
                } else {
                    format!("{proof} in {}", quote(&l.place, 60))
                };
                let is_arrival = c.how == "new" && c.fact.shown.starts_with("row ");
                let is_leaving = c.how == "gone" && c.fact.shown.starts_with("row ");
                let arrived_in = if is_leaving {
                    dropped.clone()
                } else {
                    is_arrival.then(|| l.place.clone())
                };
                Told {
                    shown,
                    proof,
                    arrived_in,
                }
            }));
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
        let quoted = unbroken(without_ref(seen));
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
                } else if f.is_setting && !self.appeared.contains(r) {
                    Found::Unchanged
                } else {
                    Found::Shown
                };
                (found, f.told())
            });
        let by_input = self.landed.iter().enumerate();
        let by_input = by_input.filter(|(_, l)| !l.scrolls()).filter_map(|(i, l)| {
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
                // The button of a download shows nothing where it is. That something has come into a folder since then does.
                Outcome::Unseen => {
                    // What Tip has made himself did not come from there.
                    let is_own = |c: &Change| {
                        let mut own = self.made.names().map(letters);
                        own.any(|n| c.fact.titles().any(|t| letters(t) == n))
                    };
                    let is_arrival = |c: &Change| {
                        c.how == "new" && c.fact.shown.starts_with("row ") && !is_own(c)
                    };
                    let later = self.landed[i + 1..].iter().filter(|l| !makes_a_folder(l));
                    let mut later = later.flat_map(|l| &l.changes);
                    let own = normalise(&format!("{}: {UNSEEN}", l.label));
                    l.brings_a_file && holds(&[own], &seen) && later.any(is_arrival)
                }
            };
            let is_text = changed.is_none_or(|c| c.fact.is_field);
            let words = changed.map(|c| c.fact.told());
            let words = words.or_else(|| confirmed.then(|| quoted.clone()));
            let found = match &l.line {
                Some(line) if is_text && !self.came_of(line, i, screen) => Found::Typed,
                _ => Found::Done,
            };
            words.map(|w| (found, w))
        });
        let title = titled.then(|| (Found::Title, quoted.clone()));
        on_screen
            .chain(by_input)
            .chain(title)
            .min_by_key(|(found, _)| *found)
    }

    /// Whether something that was done brought this about, and not only a look at another page.
    pub fn came_of_a_deed(&self, seen: &str) -> bool {
        let seen = letters(without_ref(seen));
        let mut deeds = self.landed.iter().filter(|l| l.reach == Reach::Acts);
        deeds.any(|l| {
            let confirmed = match &l.outcome {
                Outcome::Confirmed(detail) => holds(&[normalise(detail)], &seen),
                Outcome::Unseen => false,
            };
            confirmed || l.changes.iter().any(|c| !c.is_look && c.proves(&seen))
        })
    }

    /// It was not there when the task began, or it was different.
    pub fn is_news(&self, r: Ref, f: &Fact) -> bool {
        self.has_changed(r, f) || !self.before.contains(&f.key)
    }

    /// Whether a line that was typed as input `at` is still there, went out, or turned up anywhere outside of the field.
    fn came_of(&self, line: &str, at: usize, screen: &[(Ref, Fact, Option<String>)]) -> bool {
        // A time or an amount is part of something larger, which has to be judged by itself.
        let mut typed = telling(line);
        typed.retain(|w| !w.chars().all(|c| c.is_ascii_digit()));
        if typed.is_empty() {
            return true;
        }
        let holds = |f: &Fact| {
            let there = telling(&f.says);
            typed.iter().filter(|w| there.contains(*w)).count() * 3 >= typed.len() * 2
        };
        let (later, window) = (&self.landed[at..], self.landed[at].window);
        // Something else was put in its place in the same field.
        let field = self.landed[at].key();
        let replaced = later[1..].iter().any(|l| {
            let there = l.line.as_deref().map(telling);
            // Fields without a name cannot be told apart.
            let is_same = !field.is_empty() && l.key() == field;
            is_same && there.is_some_and(|t| !typed.iter().all(|w| t.contains(w)))
        });
        if replaced {
            return false;
        }
        // The same words in the window of another app are no sign of it.
        let here = later.iter().filter(|l| l.window == window);
        let mut changes = here.flat_map(|l| &l.changes);
        let is_here = self.last.as_ref().map(|l| l.window) == window;
        later.iter().any(|l| l.sent && l.window == window)
            || changes.any(|c| c.how != "gone" && !c.fact.is_field && holds(&c.fact))
            || (is_here
                && screen
                    .iter()
                    .any(|(r, f, _)| self.is_news(*r, f) && holds(f)))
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

    /// What was made or changed, or came into view, in the order in which that was seen.
    pub fn news<'a>(
        &'a self,
        screen: &'a [(Ref, Fact, Option<String>)],
    ) -> impl Iterator<Item = &'a Fact> {
        let changes = self.landed.iter().flat_map(|l| &l.changes);
        let made = changes.filter(|c| c.how != "gone").map(|c| &c.fact);
        let there = screen.iter().filter(|(r, f, _)| self.is_news(*r, f));
        made.chain(there.map(|(_, f, _)| f))
    }

    /// The day of each entry that was made or changed, by all that the entry says: what stood in the date field of its form
    /// in the end. A list of entries does not always say which day it shows.
    pub fn days(&self) -> HashMap<&str, &str> {
        const DATE: &[&str] = &["date", "datum", "fecha", "data", "day", "tag", "jour"];
        let is_date = |f: &Fact| {
            let named = f
                .titles
                .first()
                .is_some_and(|t| normalise(t).split(' ').any(|w| DATE.contains(&w)));
            f.is_field && named
        };
        let mut days = HashMap::new();
        // The date that was read last belongs to what is open.
        let mut latest: Option<&str> = None;
        let mut open: Vec<&str> = Vec::new();
        for l in &self.landed {
            let news = || {
                l.changes
                    .iter()
                    .filter(|c| c.how != "gone")
                    .map(|c| &c.fact)
            };
            let made: Vec<&str> = news()
                .filter(|f| !f.is_field && crate::times::is_entry(&f.says))
                .map(|f| f.says.as_str())
                .collect();
            if !made.is_empty() {
                open = made;
            }
            // The first date is that of the beginning.
            if let Some(date) = news().find(|f| is_date(f)) {
                latest = Some(date.says.as_str());
                days.extend(open.iter().map(|says| (*says, date.says.as_str())));
            } else if let Some(known) = latest.filter(|_| l.reach == Reach::Acts) {
                // A new time gives the entry another text, and leaves its day.
                for says in &open {
                    days.entry(says).or_insert(known);
                }
            }
        }
        days
    }

    /// Whether any window showed this word during the task.
    pub fn knows(&self, word: &str) -> bool {
        self.vocabulary.contains(word)
    }

    /// Whether the title of some window has this word, which then mostly says where something is.
    pub fn is_in_a_title(&self, word: &str) -> bool {
        self.title_words.contains(word)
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
            _ if self.brings_a_file || self.changes.iter().any(|c| !c.is_look) => true,
            Reach::Follows => false,
            Reach::Acts => self.changes.is_empty() && matches!(self.outcome, Outcome::Confirmed(_)),
        }
    }

    /// The bare name of what was pressed.
    fn key(&self) -> &str {
        key_of(&self.label)
    }
}

/// The name of a control, the keys or the last part of a menu, from the words for a step.
fn key_of(label: &str) -> &str {
    let name = label
        .split('"')
        .nth(1)
        .or_else(|| label.strip_prefix("Press "));
    let menu = || label.strip_prefix("Choose ")?.rsplit(" ▸ ").next();
    name.or_else(menu).unwrap_or_default()
}

/// The words of a text that have a digit in them.
fn numbers(text: &str) -> HashSet<String> {
    let normal = normalise(text);
    let words = normal.split(' ');
    let words = words.filter(|w| w.contains(|c: char| c.is_ascii_digit()));
    words.map(str::to_string).collect()
}

impl Look {
    fn listed(&self) -> Vec<Listed<'_>> {
        // In a fixed order, so that the same window always means the same.
        let mut all: Vec<&Ref> = self.facts.keys().collect();
        all.sort_unstable();
        all.into_iter()
            .filter_map(|r| self.facts[r].0.listed())
            .collect()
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
