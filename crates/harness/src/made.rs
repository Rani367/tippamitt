//! An account of what Tip himself has made in this task: entries of lists, events, notes, files and folders. It knows
//! which name each of them got, in which window it stands and whether it is still there. So nothing is made twice because
//! a detail did not stick or the view has changed, and nothing half made stays behind.
//!
//! It only ever speaks of things that came with a step of this task. What was there before belongs to the person.

use crate::snapshot::{is_entry, prune, quote};
use crate::words::{Wanted, telling, wanted, wants_things_gone};
use contract::{Ref, Snapshot};
use policy::{clean, normalise};
use std::collections::HashSet;

/// A field that something was typed into, as it was before.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub r: Option<Ref>,
    /// Its name, or the text beside it.
    pub name: String,
    pub value: String,
    /// It holds the name of the entry around it.
    pub in_row: bool,
    /// That entry.
    pub row: Option<Ref>,
    pub multiline: bool,
    /// The text goes behind what it holds, and does not take its place.
    pub is_added_to: bool,
}

impl Field {
    pub fn of(s: &Snapshot, r: Ref) -> Option<Self> {
        let at = s.elements.iter().position(|e| e.r == r && !e.secure)?;
        let e = &s.elements[at];
        let own = clean(&e.name);
        let shown = prune(s.elements.iter());
        let beside = shown.iter().find(|x| x.element.r == r);
        let beside = beside.and_then(|x| x.label).map(clean);
        let around = s.elements[..at].iter().rfind(|o| o.depth < e.depth);
        let row = around.filter(|o| own.is_empty() && !e.multiline && is_entry(&o.role));
        Some(Self {
            r: Some(r),
            in_row: row.is_some(),
            row: row.map(|o| o.r),
            name: if own.is_empty() {
                beside.unwrap_or_default()
            } else {
                own
            },
            value: e.value.clone().unwrap_or_default(),
            multiline: e.multiline,
            is_added_to: false,
        })
    }

    /// Whether what stands here is what the thing is called.
    pub fn is_name(&self) -> bool {
        const NAMES: &str = "name title subject titel betreff titulo nombre asunto titre nom objet titolo nome oggetto assunto \
名前 名称 标题 標題 タイトル 件名 כותרת שם عنوان اسم";
        self.in_row
            || normalise(&self.name)
                .split(' ')
                .any(|w| NAMES.split(' ').any(|n| n == w))
    }
}

/// One entry in the window, as [`crate::witness`] reads it.
pub struct Listed<'a> {
    pub r: Ref,
    pub titles: Vec<&'a str>,
    /// Part of the list of places beside the contents, which is there whatever is open.
    pub is_place: bool,
}

impl Listed<'_> {
    fn is_called(&self, name: &str) -> bool {
        self.titles.iter().any(|t| begins_with(&normalise(t), name))
    }
}

/// Whether a line, in plain words, is about something of this name. Lists go on after it with a date or the first words of a
/// text.
pub fn begins_with(line: &str, name: &str) -> bool {
    line.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// How many entries have this name. A place of this name leads to its contents and is counted only if nothing else has it.
fn count(entries: &[Listed<'_>], name: &str) -> usize {
    let called = |is_place: bool| {
        let fits = |e: &&Listed<'_>| e.is_place == is_place && e.is_called(name);
        entries.iter().filter(fits).count()
    };
    match called(false) {
        0 => called(true).min(1),
        some => some,
    }
}

/// A look at a window.
pub struct Look<'a> {
    pub app: &'a str,
    /// Its title without counters, for comparing.
    pub place: &'a str,
    /// The same for people.
    pub title: &'a str,
    pub entries: Vec<Listed<'a>>,
    /// The name of an entry is being typed.
    pub is_naming: bool,
    /// Entries that have gone since the look before, while the window stayed the same.
    pub gone: Vec<Listed<'a>>,
}

#[derive(Clone, Debug)]
struct Thing {
    app: String,
    /// In plain words.
    name: String,
    /// As it was typed.
    shown: String,
    place: String,
    title: String,
    /// It was named in the list itself, and not in a form.
    in_row: bool,
    /// What the app had called it before it got its name.
    default: Option<String>,
    /// So many entries of this name stood there before it came.
    twins: usize,
    /// The very elements that have stood for it. A name alone proves nothing, because the person may have something of the
    /// same name in another week or further down the list.
    rows: HashSet<Ref>,
    /// Some window has shown it.
    is_seen: bool,
    is_gone: bool,
    /// The app did not take the name.
    is_unnamed: bool,
    /// How much has been filled in since then.
    details: usize,
}

/// Something new was called for, and it has no name yet.
#[derive(Clone, Debug)]
struct Pending {
    app: String,
    /// The bare name of what was pressed for it.
    by: String,
    /// The entry that has come up already, under a name that the app gave it.
    thing: Option<usize>,
}

/// The name of something that was the person's, and what Tip typed over it.
#[derive(Clone, Debug)]
struct Renamed {
    app: String,
    old: String,
    /// The old one as it stood there.
    shown: String,
    new: String,
}

/// Something of this name was made before in this task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Again {
    /// In this very list.
    Here,
    /// In this other window. `is_better_here` if the person has named the place in front, and not that one.
    Elsewhere { title: String, is_better_here: bool },
}

#[derive(Default)]
pub struct Ledger {
    things: Vec<Thing>,
    pending: Option<Pending>,
    renamed: Vec<Renamed>,
    /// Entries that nobody has made in this task, by app and name.
    others: HashSet<(String, String)>,
    /// What was there before and has been taken away in this task, by app and name.
    taken: HashSet<(String, String)>,
    /// Every entry that some window has shown by now.
    known: HashSet<Ref>,
    /// Something has just got its name, and nothing was done since then that brings other things into view.
    is_settling: bool,
    /// The last input takes something away, or calls something off.
    takes_away: bool,
    calls_off: bool,
}

/// The first line, which is what lists show of a longer text.
fn first_line(text: &str) -> String {
    let mut lines = text.lines().map(clean);
    lines.find(|l| !l.is_empty()).unwrap_or_default()
}

/// Whether a key or a button only takes over what was typed, or goes to the next field, so that the view stays where it is.
fn takes_over(key: &str) -> bool {
    const KEYS: &str = "return enter tab escape esc done ok save add create fertig sichern speichern hinzufugen erstellen listo guardar anadir crear termine enregistrer ajouter creer fine salva aggiungi crea concluido salvar adicionar criar";
    let key = normalise(key);
    KEYS.split_whitespace().any(|k| k == key)
}

/// Whether a button, a menu or a key makes something new.
pub fn makes_new(key: &str) -> bool {
    const NEW: &str = "new create add neu neue neuer neues erstellen hinzufugen nuevo nueva crear anadir nouveau nouvelle creer \
ajouter nuovo nuova crea aggiungi novo nova criar adicionar";
    const WITHIN: &[&str] = &[
        "新規",
        "新建",
        "追加",
        "添加",
        "חדש",
        "הוסף",
        "جديد",
        "إضافة",
    ];
    /// These are places to work in, or go into something that is there.
    const NOT: &str =
        "tab window to laden fenster ventana pestana fenetre onglet finestra scheda janela guia al";
    let normal = normalise(key);
    let mut words = normal.split(' ');
    let is_in = |w: &str, list: &str| list.split(' ').any(|l| l == w);
    let first = words.next().unwrap_or_default();
    let is_shortcut = first == "cmd" && normal.ends_with(" n");
    let is_said = is_in(first, NEW) && !words.any(|w| is_in(w, NOT));
    is_shortcut || is_said || WITHIN.iter().any(|w| key.contains(w))
}

/// What apps call something that nobody has named yet.
fn is_default(title: &str) -> bool {
    const DEFAULTS: &[&str] = &[
        "untitled",
        "new",
        "unnamed",
        "ohne titel",
        "neu",
        "neue",
        "neuer",
        "neues",
        "unbenannt",
        "sin titulo",
        "nuevo",
        "nueva",
        "sans titre",
        "nouveau",
        "nouvelle",
        "senza titolo",
        "nuovo",
        "nuova",
        "sem titulo",
        "novo",
        "nova",
        "名称未設定",
        "無題",
        "新規",
        "未命名",
        "无标题",
        "ללא שם",
        "ללא כותרת",
        "بدون عنوان",
    ];
    let normal = normalise(title);
    DEFAULTS.iter().any(|d| {
        let rest = normal.strip_prefix(&normalise(d));
        rest.is_some_and(|r| r.is_empty() || r.starts_with(' ') || !d.is_ascii())
    })
}

impl Ledger {
    /// An input has landed. `key` is the bare name of what was pressed, and `did` whether it did more than look around.
    /// `leaves` if it went to another entry, window or app.
    pub fn pressed(&mut self, app: &str, key: &str, did: bool, leaves: bool) {
        const OFF: &str = "escape esc cancel discard undo abbrechen verwerfen cancelar descartar annuler \
annulla";
        self.is_settling &= !leaves && takes_over(key);
        let normal = normalise(key);
        let last = normal.rsplit(' ').next().unwrap_or_default();
        self.takes_away =
            did && (policy::takes_away(key) || matches!(last, "delete" | "backspace"));
        self.calls_off =
            normal.split(' ').any(|w| OFF.split(' ').any(|o| o == w)) || normal == "cmd z";
        if did && !self.takes_away && makes_new(key) {
            self.pending = Some(Pending {
                app: app.into(),
                by: normal,
                thing: None,
            });
        } else if leaves || self.calls_off {
            self.pending = None;
        }
    }

    /// Whether typing here gives a name to something new.
    pub fn begins(&self, app: &str, field: &Field) -> bool {
        let is_bare = field.value.trim().is_empty();
        // What was called for may not have come, and then this is still the name of something else.
        let was = normalise(&first_line(&field.value));
        let is_theirs = !is_bare && !is_default(&was) && self.has_others(app, &was);
        let is_new = self.pending.as_ref().filter(|p| p.app == app && !is_theirs);
        let is_called_for = is_new.is_some_and(|p| {
            field.is_name()
                || field.name.is_empty()
                || field.multiline
                || normalise(&field.name) == p.by
        });
        (field.in_row && is_bare) || is_called_for
    }

    /// Whether something new still has the name that the app gave it in this field.
    pub fn holds_a_default(&self, app: &str, field: &Field) -> bool {
        !field.multiline && field.is_name() && is_default(&field.value) && self.begins(app, field)
    }

    /// Text has landed in a field of a window that had these entries before.
    pub fn typed(
        &mut self,
        (app, place, title): (&str, &str, &str),
        entries: &[Listed<'_>],
        field: &Field,
        text: &str,
    ) {
        (self.takes_away, self.calls_off) = (false, false);
        let was_shown = first_line(&field.value);
        let shown = if field.is_added_to && !field.multiline {
            first_line(&format!("{}{text}", field.value))
        } else {
            first_line(text)
        };
        let name = normalise(&shown);
        let was = normalise(&was_shown);
        if name.is_empty() {
            return;
        }
        if self.begins(app, field) {
            self.is_settling = true;
            let known = self.pending.take().and_then(|p| p.thing);
            if let Some(t) = known.and_then(|i| self.things.get_mut(i)) {
                (t.name, t.shown) = (name, shown);
                t.rows.extend(field.row);
                return;
            }
            let of_app = is_default(&was).then_some(was);
            self.things.push(Thing {
                twins: count(entries, &name),
                app: app.into(),
                name,
                shown,
                place: place.into(),
                title: title.into(),
                in_row: field.in_row,
                default: of_app,
                rows: field.row.into_iter().collect(),
                is_seen: false,
                is_gone: false,
                is_unnamed: false,
                details: 0,
            });
            return;
        }
        if !field.is_name() || was.is_empty() {
            if let Some(t) = self.things.iter_mut().rfind(|t| t.app == app && !t.is_gone) {
                t.details += 1;
            }
            return;
        }
        // The name of something that is there already.
        if was == name {
            return;
        }
        let own = self
            .things
            .iter_mut()
            .rfind(|t| t.app == app && !t.is_gone && t.name == was);
        if let Some(t) = own {
            (t.name, t.shown, t.is_unnamed) = (name, shown, false);
            return;
        }
        let is_theirs = !is_default(&was) && self.has_others(app, &was);
        match self
            .renamed
            .iter_mut()
            .find(|r| r.app == app && r.new == was)
        {
            Some(r) => r.new = name,
            None if !is_theirs => {}
            None => self.renamed.push(Renamed {
                app: app.into(),
                old: was,
                shown: was_shown,
                new: name,
            }),
        }
        self.renamed.retain(|r| r.old != r.new);
    }

    /// What was sent is out, and no entry of a list to be kept.
    pub fn sent(&mut self, app: &str) {
        (self.pending, self.is_settling) = (None, false);
        if let Some(t) = self.things.iter_mut().rfind(|t| t.app == app && !t.is_seen) {
            t.is_gone = true;
        }
    }

    /// Whether anything of the kind has begun in this task.
    pub fn has_any(&self) -> bool {
        !self.things.is_empty()
    }

    /// Take in a window after whatever was done last.
    pub fn see(&mut self, look: &Look<'_>) {
        if self.takes_away {
            // A place with a counter is drawn again when the number changes, and is still there.
            let gone = look.gone.iter().filter(|g| !g.is_place);
            let gone = gone
                .flat_map(|g| &g.titles)
                .map(|t| normalise(t))
                .filter(|gone| {
                    let mut there = look.entries.iter().flat_map(|e| &e.titles);
                    !there.any(|t| normalise(t) == *gone)
                });
            let app = look.app.to_string();
            self.taken.extend(gone.map(|t| (app.clone(), t)));
        }
        self.greet_the_unnamed(look);
        self.learn_names(look);
        let mut names: Vec<String> = self.things.iter().map(|t| t.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        for name in &names {
            let went = look.gone.iter().any(|g| g.is_called(name));
            self.compare(look, name, count(&look.entries, name), went);
            self.recognise(look, name);
        }
        self.known.extend(look.entries.iter().map(|e| e.r));
        for t in &mut self.things {
            let is_here = t.app == look.app && t.place == look.place && !t.is_gone;
            let Some(default) = t.default.clone().filter(|_| is_here && !look.is_naming) else {
                continue;
            };
            // The app has kept its own name, because the other one was taken.
            let has_kept_it = count(&look.entries, &default) > 0;
            if t.name != default && has_kept_it && count(&look.entries, &t.name) <= t.twins {
                (t.shown, t.name, t.is_unnamed) = (default.clone(), default, true);
                t.is_seen = true;
            }
        }
        let is_own = |e: &Listed<'_>| names.iter().any(|n| e.is_called(n));
        let others = look.entries.iter().filter(|e| !is_own(e));
        let titles = others.flat_map(|e| e.titles.iter().map(|t| normalise(t)));
        self.others
            .extend(titles.map(|t| (look.app.to_string(), t)));
        (self.takes_away, self.calls_off) = (false, false);
    }

    /// The one entry of this name that has come into the window with its name is the thing itself. If two have come at once,
    /// nobody knows which one it is.
    fn recognise(&mut self, look: &Look<'_>, name: &str) {
        if !self.is_settling {
            return;
        }
        let is_new =
            |e: &&Listed<'_>| !e.is_place && e.is_called(name) && !self.known.contains(&e.r);
        let mut new = look.entries.iter().filter(is_new);
        let Some(row) = new.next().filter(|_| new.next().is_none()).map(|e| e.r) else {
            return;
        };
        let is_it = |t: &&mut Thing| t.app == look.app && t.place == look.place && t.name == name;
        if let Some(t) = self.things.iter_mut().filter(|t| !t.is_gone).rfind(is_it) {
            t.rows.insert(row);
        }
    }

    /// Something new has come up under a name that the app gave it.
    fn greet_the_unnamed(&mut self, look: &Look<'_>) {
        let Some(pending) = self
            .pending
            .as_mut()
            .filter(|p| p.app == look.app && p.thing.is_none())
        else {
            return;
        };
        let titles = look
            .entries
            .iter()
            .filter_map(|e| Some((e.r, e.titles.first()?)));
        let mut new = titles.filter(|(_, t)| {
            let name = normalise(t);
            is_default(t)
                && name != pending.by
                && !self.others.contains(&(look.app.to_string(), name))
        });
        let Some((r, title)) = new.next() else {
            return;
        };
        pending.thing = Some(self.things.len());
        self.things.push(Thing {
            app: look.app.into(),
            name: normalise(title),
            shown: clean(title),
            place: look.place.into(),
            title: look.title.into(),
            in_row: look.is_naming,
            default: Some(normalise(title)),
            rows: Some(r)
                .filter(|r| !self.known.contains(r))
                .into_iter()
                .collect(),
            twins: 0,
            is_seen: true,
            is_gone: false,
            is_unnamed: false,
            details: 0,
        });
    }

    /// A quick entry is typed as a sentence, and only the beginning of it becomes the name.
    fn learn_names(&mut self, look: &Look<'_>) {
        const SHORTEST: usize = 3;
        let others = &self.others;
        let unknown = self
            .things
            .iter_mut()
            .filter(|t| t.app == look.app && !t.is_seen && !t.is_gone);
        for t in unknown.filter(|t| count(&look.entries, &t.name) == 0) {
            let titles = look
                .entries
                .iter()
                .filter(|e| !e.is_place)
                .filter_map(|e| e.titles.first());
            let mut names = titles.map(|title| (normalise(title), title));
            let is_it = |(name, _): &(String, &&str)| {
                name.chars().count() >= SHORTEST
                    && begins_with(&t.name, name)
                    && !others.contains(&(look.app.to_string(), name.clone()))
            };
            if let Some((name, title)) = names.find(is_it) {
                (t.name, t.shown, t.twins) = (name, clean(title), 0);
            }
        }
    }

    /// Whether something of this name is there that nobody has made in this task.
    fn has_others(&self, app: &str, name: &str) -> bool {
        self.others
            .iter()
            .any(|(a, line)| a == app && begins_with(line, name))
    }

    /// What this window says about the things of one name.
    fn compare(&mut self, look: &Look<'_>, name: &str, there: usize, went: bool) {
        let (takes_away, calls_off) = (self.takes_away, self.calls_off);
        let is_theirs = self.has_others(look.app, name);
        let mut own: Vec<&mut Thing> = self
            .things
            .iter_mut()
            .filter(|t| t.app == look.app && t.name == name && !t.is_gone)
            .collect();
        let here = |t: &&&mut Thing| t.place == look.place;
        let twins = own
            .iter()
            .filter(here)
            .map(|t| t.twins)
            .min()
            .unwrap_or_default();
        let new = there.saturating_sub(twins);
        let here = own.iter().filter(here).count();
        if here > new {
            // Of two that look the same, one is still there.
            let has_gone = went || (takes_away && there > 0);
            if has_gone && (takes_away || calls_off) {
                // The one with the least in it was the slip.
                let mut mine: Vec<_> = own.iter_mut().filter(|t| t.place == look.place).collect();
                mine.sort_by_key(|t| t.details);
                mine.into_iter()
                    .take(here - new)
                    .for_each(|t| t.is_gone = true);
            }
        } else if went && takes_away {
            // It was taken away in another list that shows it as well.
            if let Some(t) = own.iter_mut().find(|t| t.place != look.place) {
                t.is_gone = true;
            }
        } else if new > here && !is_theirs {
            // It has come here from where it was made, as with another list.
            let strays = own
                .iter_mut()
                .filter(|t| t.place != look.place && !t.is_seen);
            for t in strays.take(new - here) {
                (t.place, t.title, t.twins) = (look.place.into(), look.title.into(), 0);
            }
        }
        let seen = own
            .iter_mut()
            .filter(|t| t.place == look.place && !t.is_gone);
        seen.take(new).for_each(|t| t.is_seen = true);
    }

    fn alive(&self) -> impl Iterator<Item = &Thing> {
        self.things.iter().filter(|t| t.is_seen && !t.is_gone)
    }

    /// What the things are called that Tip has made, as he typed it.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.alive().map(|t| t.shown.as_str())
    }

    /// Whether this text would make something once more that Tip has made in this task and that is still there. Somebody
    /// who wants two of them gets two.
    pub fn again(
        &self,
        (app, place): (&str, &str),
        field: &Field,
        text: &str,
        request: &str,
    ) -> Option<Again> {
        let shown = first_line(text);
        let name = normalise(&shown);
        if name.is_empty() || !self.begins(app, field) || wanted(request, &name) != Wanted::One {
            return None;
        }
        let is_it = |t: &&Thing| t.app == app && t.name == name && t.in_row == field.in_row;
        let mut own = self.alive().filter(is_it);
        let first = own.next()?;
        if first.place == place || own.any(|t| t.place == place) {
            return Some(Again::Here);
        }
        let is_named = |place: &str| is_named_place(place, app, request);
        Some(Again::Elsewhere {
            title: first.title.clone(),
            is_better_here: is_named(place) && !is_named(&first.place),
        })
    }

    /// The window in which something of the same name was made before, for a thing that has just got its name.
    pub fn stands_elsewhere(&self, app: &str, field: &Field, text: &str) -> Option<String> {
        let name = normalise(&first_line(text));
        let newest = self
            .things
            .last()
            .filter(|t| t.app == app && t.name == name)?;
        let is_new = normalise(&first_line(&field.value)) != name;
        let mut others = self
            .alive()
            .filter(|t| !std::ptr::eq(*t, newest) && t.app == app && t.name == name);
        others.next().filter(|_| is_new).map(|t| t.title.clone())
    }

    /// Whether this text would take the place of the name of something that was there before and that the person never
    /// spoke of. Says whose name it is.
    pub fn renames_theirs(
        &self,
        app: &str,
        field: &Field,
        text: &str,
        request: &str,
    ) -> Option<String> {
        let was = first_line(&field.value);
        let (old, new) = (normalise(&was), normalise(&first_line(text)));
        let is_own = self.things.iter().any(|t| t.app == app && t.name == old);
        if self.begins(app, field)
            || !field.is_name()
            || old.is_empty()
            || old == new
            || is_own
            || is_default(&was)
        {
            return None;
        }
        let is_ours_now = self.alive().any(|t| t.app == app && t.name == new);
        (self.has_others(app, &old)
            && !is_spoken_of(&old, request)
            && (is_ours_now || !asks_for_a_name(request)))
        .then_some(was)
    }

    /// The one thing that was made, if there is no other.
    pub fn only_one(&self) -> Option<&str> {
        let mut all = self.alive();
        let one = all.next()?;
        all.next().is_none().then_some(one.name.as_str())
    }

    /// Something that was there before and that Tip has taken away, although nobody spoke of it.
    fn lost(&self, request: &str) -> Option<String> {
        if wants_things_gone(request) {
            return None;
        }
        let is_slip = |(app, line): &&(String, String)| {
            let is_own = self
                .things
                .iter()
                .any(|t| t.app == *app && begins_with(line, &t.name));
            !is_own && !is_spoken_of(line, request)
        };
        let (_, line) = self.taken.iter().filter(is_slip).min()?;
        Some(format!(
            "that everything else is still there ({} was there before, and you have taken it away. cmd+z brings it back)",
            quote(line, 60)
        ))
    }

    /// Whether a line of a list is about something of which the person wants more than one.
    pub fn may_be_several(&self, line: &str, request: &str) -> bool {
        let line = normalise(line);
        let is_it =
            |t: &&Thing| begins_with(&line, &t.name) && wanted(request, &t.name) != Wanted::One;
        self.alive().any(|t| is_it(&t))
    }

    /// How many things that are about this were made and are still there, for a request that says how many.
    pub fn count(&self, about: &HashSet<String>) -> usize {
        let is_it = |t: &&Thing| {
            let own = telling(&t.name);
            !own.is_empty() && own.iter().all(|w| about.contains(w))
        };
        self.alive().filter(is_it).count()
    }

    /// What Tip has to put in order before he is done, for the check. `None` if everything is as it should be.
    ///
    /// `is_within` says whether the second place was seen inside the first.
    pub fn is_untidy(
        &self,
        request: &str,
        is_within: impl Fn(&str, &str) -> bool,
    ) -> Option<String> {
        self.surplus(request, is_within)
            .or_else(|| self.left_over())
            .or_else(|| self.undone(request))
            .or_else(|| self.lost_name(request))
            .or_else(|| self.lost(request))
    }

    /// More of one thing than were asked for.
    fn surplus(&self, request: &str, is_within: impl Fn(&str, &str) -> bool) -> Option<String> {
        let has_name = |t: &&Thing| t.default.as_ref() != Some(&t.name);
        self.alive().filter(has_name).find_map(|first| {
            let all: Vec<&Thing> = self
                .alive()
                .filter(|t| t.app == first.app && t.name == first.name)
                .collect();
            let most = match wanted(request, &first.name) {
                Wanted::One => 1,
                Wanted::Exactly(n) => n as usize,
                Wanted::Several => return None,
            };
            let is_named = |t: &&&Thing| is_named_place(&t.place, &t.app, request);
            let places: HashSet<&str> = all.iter().map(|t| t.place.as_str()).collect();
            // "On both lists", said with their names.
            let is_nested = || {
                let within = |outer: &&str| places.iter().any(|inner| is_within(outer, inner));
                places.iter().any(within)
            };
            let is_spread = places.len() == all.len() && all.iter().all(|t| is_named(&t)) && !is_nested();
            if all.len() <= most || is_spread {
                return None;
            }
            let slip = all.iter().rev().min_by_key(|t| (is_named(t), t.details))?;
            let others = all.iter().filter(|t| !std::ptr::eq(**t, *slip));
            let rest: Vec<String> = others.map(|t| quote(&t.title, 40)).collect();
            Some(format!(
                "that there is only one {} (you made {} in this task. Keep the one in {}. Take the other away: open {}, click it there and press delete)",
                quote(&first.shown, 60),
                all.len(),
                rest.first().cloned().unwrap_or_default(),
                quote(&slip.title, 40),
            ))
        })
    }

    /// Something was to go to another place, and Tip has made it there once more while the old one is still where it was.
    pub fn copied(&self, request: &str) -> Option<&str> {
        let is_copy =
            |t: &&Thing| self.has_others(&t.app, &t.name) && is_spoken_of(&t.name, request);
        let copy = self.alive().find(is_copy)?;
        let has_gone = self
            .taken
            .iter()
            .any(|(app, line)| *app == copy.app && begins_with(line, &copy.name));
        (!has_gone).then_some(copy.shown.as_str())
    }

    /// The bare name of what was pressed for something new that has no name yet.
    pub fn called_for_by(&self, app: &str) -> Option<&str> {
        let pending = self.pending.as_ref().filter(|p| p.app == app)?;
        Some(pending.by.as_str())
    }

    /// Something they asked for by name that Tip has made and taken away again, with nothing of its name left.
    fn undone(&self, request: &str) -> Option<String> {
        let is_left = |t: &Thing| self.alive().any(|o| o.app == t.app && o.name == t.name);
        // "Add Tennis", and then "no, get rid of it".
        let is_off = |t: &Thing| {
            let said = normalise(request);
            let after = said.rsplit_once(t.name.as_str());
            after.is_some_and(|(_, after)| wants_things_gone(after))
        };
        let is_lost = |t: &&Thing| {
            t.is_seen && t.is_gone && is_said(&t.name, request) && !is_left(t) && !is_off(t)
        };
        let lost = self.things.iter().find(is_lost)?;
        Some(format!(
            "that {} is there (you have made it, and then you took it away again. Make it once more)",
            quote(&lost.shown, 60)
        ))
    }

    /// Whether this entry is the only one of a name that they asked for, and Tip has made it. Then it is no slip to be
    /// taken away.
    pub fn is_the_only(&self, app: &str, entry: &str, request: &str) -> bool {
        let entry = normalise(entry);
        let mut same = self
            .alive()
            .filter(|t| t.app == app && begins_with(&entry, &t.name));
        let first = same.next().filter(|_| same.next().is_none());
        first.is_some_and(|t| is_said(&t.name, request)) && !wants_things_gone(request)
    }

    /// Whether Tip has made several of this name in this app already.
    pub fn is_crowd(&self, app: &str, name: &str) -> bool {
        let name = normalise(name);
        self.alive()
            .filter(|t| t.app == app && t.name == name)
            .count()
            > 1
    }

    /// Entries that got their name in a list itself, and the window with that list.
    pub fn rows(&self) -> impl Iterator<Item = (&str, &str)> {
        let rows = self.alive().filter(|t| t.in_row);
        rows.map(|t| (t.shown.as_str(), t.title.as_str()))
    }

    /// Entries that got a name in the list itself, and nothing else after that: the name in plain words and as it was typed.
    pub fn bare_entries(&self) -> impl Iterator<Item = (&str, &str)> {
        let bare = self.alive().filter(|t| t.in_row && t.details == 0);
        bare.map(|t| (t.name.as_str(), t.shown.as_str()))
    }

    /// The time of day is a part of the name of an entry, where nothing will ever ring.
    /// Not if the person has said the name just like that.
    pub fn is_time_in_name(&self, request: &str) -> Option<&str> {
        let said = normalise(request);
        let holds = |t: &&Thing| {
            let has_time = !crate::times::times(&t.shown).is_empty();
            t.in_row && has_time && !said.contains(&t.name)
        };
        self.alive().find(holds).map(|t| t.shown.as_str())
    }

    /// Something that never got the name it was to have, beside others that did.
    fn left_over(&self) -> Option<String> {
        let is_bare = |t: &&Thing| t.default.as_ref() == Some(&t.name);
        let has_others = |t: &Thing| self.alive().any(|o| o.app == t.app && !is_bare(&o));
        let left = self
            .alive()
            .find(|t| is_bare(t) && (t.is_unnamed || has_others(t)))?;
        Some(format!(
            "that nothing half made is left ({} in {} is from you and has no name of its own. Name it if it is needed, or take it away)",
            quote(&left.shown, 60),
            quote(&left.title, 40)
        ))
    }

    /// Something that was the person's is called by another name now, and nobody has asked for that.
    fn lost_name(&self, request: &str) -> Option<String> {
        let is_slip = |r: &&Renamed| {
            let is_ours = self.alive().any(|t| t.app == r.app && t.name == r.new);
            !is_spoken_of(&r.old, request) && (is_ours || !asks_for_a_name(request))
        };
        // Whoever goes through several of them and has made nothing is about just that, as in "number my photos".
        if self.things.is_empty() && self.renamed.len() > 1 {
            return None;
        }
        let r = self.renamed.iter().find(is_slip)?;
        Some(format!(
            "that everything else is as it was ({} was called {} before you typed over it. Give it that name again)",
            quote(&r.new, 60),
            quote(&r.shown, 60)
        ))
    }

    /// Whether the one entry that is selected here is from Tip himself, so that he may take it away again. Only the very
    /// element that came with his step, where he made it, and only if nothing else there has its name. Something that he has
    /// not named yet may be theirs all the same, as with "New tyres" after a list has scrolled to its end.
    pub fn is_own(
        &self,
        (app, place): (&str, &str),
        entries: &[Listed<'_>],
        picked: &Listed<'_>,
    ) -> bool {
        let has_name = |t: &Thing| t.default.as_ref() != Some(&t.name);
        let is_here = |t: &&Thing| t.app == app && t.place == place && t.twins == 0 && has_name(t);
        self.alive().filter(is_here).any(|t| {
            let same = count(entries, &t.name);
            let own = self
                .alive()
                .filter(is_here)
                .filter(|o| o.name == t.name)
                .count();
            t.rows.contains(&picked.r) && picked.is_called(&t.name) && same <= own
        })
    }
}

/// Whether the person has named this place, and not only the app that has the same name.
fn is_named_place(place: &str, app: &str, request: &str) -> bool {
    let (own, said) = (telling(place), telling(request));
    let app = normalise(app);
    !own.is_empty() && !app.ends_with(place) && own.iter().all(|w| said.contains(w))
}

/// Whether they have said this very name.
fn is_said(name: &str, request: &str) -> bool {
    format!(" {} ", normalise(request)).contains(&format!(" {name} "))
}

fn is_spoken_of(name: &str, request: &str) -> bool {
    let said = telling(request);
    telling(name)
        .iter()
        .any(|w| said.iter().any(|s| crate::words::same(s, w)))
}

/// Whether the person wants something to be called differently, whatever it is.
fn asks_for_a_name(request: &str) -> bool {
    const STEMS: &str = "renam chang correct fix umbenenn ander korrig renombr cambi corrig renomm rinomin \
corregg renome mud";
    /// Something new gets a name in the same words, as in "a note called Lisbon".
    const CALLS: &str = "name title call nenn heiss llama appel chiama chama";
    const WITHIN: &[&str] = &["名前", "変え", "改名", "重命名", "שם", "שנה", "اسم", "غير"];
    let normal = normalise(request);
    let has = |stems: &str| {
        normal
            .split(' ')
            .any(|w| stems.split(' ').any(|s| w.starts_with(s)))
    };
    has(STEMS)
        || (has(CALLS) && !policy::asks_to_create(request))
        || WITHIN.iter().any(|w| request.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// One app with a few lists, as the witness would report it.
    #[derive(Default)]
    struct Desk {
        ledger: Ledger,
        lists: BTreeMap<&'static str, Vec<String>>,
        open: &'static str,
    }

    /// Every line stands for one element, and its words say which.
    fn ref_of(line: &str) -> Ref {
        Ref(line.bytes().fold(7, |r, b| r * 31 % 65_521 + u32::from(b)))
    }

    fn listed<S: AsRef<str>>(lines: &[S]) -> Vec<Listed<'_>> {
        let one = |l| Listed {
            r: ref_of(l),
            titles: vec![l],
            is_place: false,
        };
        lines.iter().map(|l| one(l.as_ref())).collect()
    }

    fn field(value: &str) -> Field {
        Field {
            name: "Name".into(),
            value: value.into(),
            ..Field::default()
        }
    }

    impl Desk {
        fn new(lists: &[(&'static str, &[&str])]) -> Self {
            let mut desk = Self::default();
            for (name, entries) in lists {
                desk.lists
                    .insert(name, entries.iter().map(|e| e.to_string()).collect());
            }
            desk
        }
        fn look(&mut self, before: &[String]) {
            let now = self.lists[self.open].clone();
            let mut gone = before.to_vec();
            gone.retain(|l| !now.contains(l));
            self.ledger.see(&Look {
                app: "Desk",
                place: &normalise(self.open),
                title: self.open,
                entries: listed(&now),
                is_naming: false,
                gone: listed(&gone),
            });
        }
        fn open(&mut self, list: &'static str) -> &mut Self {
            self.open = list;
            self.ledger.pressed("Desk", list, false, true);
            self.look(&[]);
            self
        }
        /// Change the list that is open, and look what has come of it.
        fn change(&mut self, change: impl FnOnce(&mut Vec<String>)) -> &mut Self {
            let list = self.lists.entry(self.open).or_default();
            let before = list.clone();
            change(list);
            self.look(&before);
            self
        }
        fn types(&mut self, old: &str, new: &str) {
            let place = normalise(self.open);
            self.ledger
                .typed(("Desk", &place, self.open), &[], &field(old), new);
        }
        fn make(&mut self, name: &str) -> &mut Self {
            self.ledger.pressed("Desk", "cmd+n", true, false);
            self.types("", name);
            self.change(|l| l.push(name.into()))
        }
        fn rename(&mut self, old: &str, new: &str) -> &mut Self {
            self.types(old, new);
            self.change(|l| {
                l.iter_mut()
                    .filter(|e| *e == old)
                    .for_each(|e| *e = new.into())
            })
        }
        fn delete(&mut self, name: &str) -> &mut Self {
            self.ledger.pressed("Desk", "delete", true, false);
            self.change(|l| {
                let at = l.iter().position(|e| e == name);
                at.map(|at| l.remove(at));
            })
        }
        fn untidy(&self, request: &str) -> Option<String> {
            self.ledger.is_untidy(request, |_, _| false)
        }
    }

    const REQUEST: &str = "add Tennis to the Sport list";

    fn desk() -> Desk {
        let mut desk = Desk::new(&[("Inbox", &["Call Lee"]), ("Sport", &["Swimming"])]);
        desk.open("Inbox");
        desk
    }

    #[test]
    fn something_made_in_two_lists_is_one_too_many_until_one_is_gone() {
        let mut d = desk();
        d.make("Tennis");
        assert_eq!(d.untidy(REQUEST), None);
        d.open("Sport").make("Tennis");
        let told = d.untidy(REQUEST).unwrap();
        assert!(
            told.contains("open \"Inbox\""),
            "the one in the list that nobody named: {told}"
        );
        assert_eq!(d.untidy("add two entries called Tennis"), None);
        assert_eq!(
            d.untidy("add Tennis to Inbox and to Sport"),
            None,
            "one in each"
        );
        d.open("Inbox").delete("Tennis");
        assert_eq!(d.untidy(REQUEST), None);
    }

    #[test]
    fn one_of_two_that_look_the_same_can_go() {
        let mut d = desk();
        d.make("Tennis").make("Tennis");
        assert!(d.untidy(REQUEST).is_some());
        d.delete("Tennis");
        assert_eq!(d.untidy(REQUEST), None);
        assert_eq!(d.ledger.names().collect::<Vec<_>>(), ["Tennis"]);
    }

    /// Escape after the name leaves the entry where it is, and another window that does not show it proves nothing.
    #[test]
    fn what_is_out_of_sight_is_not_gone() {
        let mut d = desk();
        d.make("Tennis");
        d.ledger.pressed("Desk", "escape", true, false);
        d.look(&["Call Lee".into(), "Tennis".into()]);
        d.open("Sport");
        d.ledger.pressed("Desk", "delete", true, false);
        d.look(&["Swimming".into()]);
        assert_eq!(d.ledger.names().collect::<Vec<_>>(), ["Tennis"]);
    }

    #[test]
    fn it_is_known_before_it_is_made_again() {
        let mut d = desk();
        let again = |d: &Desk, place: &str, request: &str| {
            d.ledger
                .again(("Desk", place), &field(""), "Tennis", request)
        };
        d.make("Tennis")
            .ledger
            .pressed("Desk", "cmd+n", true, false);
        assert_eq!(again(&d, "inbox", REQUEST), Some(Again::Here));
        assert_eq!(again(&d, "inbox", "add Tennis twice"), None);
        let elsewhere = |is_better_here| Again::Elsewhere {
            title: "Inbox".into(),
            is_better_here,
        };
        assert_eq!(again(&d, "sport", REQUEST), Some(elsewhere(true)));
        assert_eq!(again(&d, "work", REQUEST), Some(elsewhere(false)));
        d.delete("Tennis")
            .ledger
            .pressed("Desk", "cmd+n", true, false);
        assert_eq!(again(&d, "inbox", REQUEST), None, "it is gone");
    }

    #[test]
    fn what_was_there_before_keeps_its_name_and_its_place() {
        let mut d = desk();
        let theirs = |request: &str| {
            d.ledger
                .renames_theirs("Desk", &field("Call Lee"), "Tennis", request)
        };
        assert_eq!(theirs(REQUEST).as_deref(), Some("Call Lee"));
        assert_eq!(theirs("rename the first entry to Tennis"), None);
        assert_eq!(
            theirs("Lee is off, make it Tennis"),
            None,
            "they spoke of it"
        );
        d.rename("Call Lee", "Tennis");
        assert!(
            d.untidy(REQUEST)
                .unwrap()
                .contains("was called \"Call Lee\"")
        );
        d.rename("Tennis", "Call Lee");
        assert_eq!(d.untidy(REQUEST), None);
        let mut all = Desk::new(&[("Photos", &["Img 1", "Img 2"])]);
        all.open("Photos").rename("Img 1", "Beach 1");
        assert!(all.untidy("number my holiday").is_some(), "one is a slip");
        all.rename("Img 2", "Beach 2");
        assert_eq!(all.untidy("number my holiday"), None, "two are a plan");
        d.delete("Call Lee");
        assert!(d.untidy(REQUEST).unwrap().contains("still there"));
        assert_eq!(d.untidy("delete what is in my inbox"), None);
        assert_eq!(
            d.untidy("clear my inbox"),
            None,
            "nobody brings back what they wanted gone"
        );
    }

    /// "All, 26" becomes "All, 25" when something is taken away, and the place is still there.
    #[test]
    fn a_place_whose_counter_goes_down_is_not_taken_away() {
        let mut d = desk();
        d.make("Slip");
        d.ledger.pressed("Desk", "delete", true, false);
        let mut all = listed(&["Call Lee", "All"]);
        all[1].is_place = true;
        d.ledger.see(&Look {
            app: "Desk",
            place: "inbox",
            title: "Inbox",
            entries: all,
            is_naming: false,
            gone: listed(&["Slip", "All"]),
        });
        assert_eq!(d.untidy(REQUEST), None);
    }

    /// A day that was typed behind the name by mistake is a part of the name, until it is put right.
    #[test]
    fn what_is_added_to_a_name_is_a_part_of_it() {
        let mut d = desk();
        d.make("Tennis");
        let added = Field {
            is_added_to: true,
            ..field("Tennis")
        };
        d.ledger
            .typed(("Desk", "inbox", "Inbox"), &[], &added, " 17:00");
        d.change(|l| l[1] = "Tennis 17:00".into());
        assert_eq!(d.ledger.names().collect::<Vec<_>>(), ["Tennis 17:00"]);
        d.rename("Tennis 17:00", "Tennis");
        assert_eq!(d.ledger.names().collect::<Vec<_>>(), ["Tennis"]);
        assert_eq!(d.untidy(REQUEST), None);
    }

    #[test]
    fn what_they_wanted_and_tip_took_away_again_is_missing() {
        let mut d = desk();
        d.make("Tennis");
        assert!(
            d.ledger
                .is_the_only("Desk", "Tennis, 12:00 to 13:00", REQUEST)
        );
        d.delete("Tennis");
        assert!(d.untidy(REQUEST).unwrap().contains("took it away again"));
        let off = format!("{REQUEST}. no, get rid of it");
        assert_eq!(d.untidy(&off), None, "they have changed their mind");
        d.make("Tennis");
        assert_eq!(d.untidy(REQUEST), None, "and there it is");
        d.open("Sport").make("Tennis");
        assert!(
            !d.ledger.is_the_only("Desk", "Tennis", REQUEST),
            "one of two may go"
        );
        let mut d = desk();
        d.make("Slip").delete("Slip");
        assert_eq!(d.untidy(REQUEST), None, "nobody asked for that one");
    }

    #[test]
    fn a_copy_is_no_move() {
        let mut d = desk();
        d.open("Sport").make("Call Lee");
        let request = "move Call Lee to the Sport list";
        assert_eq!(d.ledger.copied(request), Some("Call Lee"));
        d.open("Inbox").delete("Call Lee");
        assert_eq!(d.ledger.copied(request), None);
    }

    #[test]
    fn only_what_tip_made_where_he_made_it_is_his() {
        let mut d = desk();
        d.make("Tennis");
        let is_own = |place: &str, all: &[&str], at: usize| {
            let entries = listed(all);
            d.ledger.is_own(("Desk", place), &entries, &entries[at])
        };
        assert!(is_own("inbox", &["Call Lee", "Tennis"], 1));
        assert!(!is_own("inbox", &["Call Lee", "Tennis"], 0));
        assert!(
            !is_own("sport", &["Tennis"], 0),
            "that one is somebody else's"
        );
        assert!(
            !is_own("inbox", &["Tennis", "Tennis"], 0),
            "nobody knows which one"
        );
    }

    /// The person has something of the same name, as with a lunch in every week. It comes into view later, in the same
    /// window, and Tip's own is out of sight by then.
    #[test]
    fn something_of_the_same_name_that_comes_into_view_is_not_his() {
        let entry = |r: u32, name: &'static str| Listed {
            r: Ref(r),
            titles: vec![name],
            is_place: false,
        };
        let look = |entries| Look {
            app: "Desk",
            place: "calendar",
            title: "Calendar",
            entries,
            is_naming: false,
            gone: Vec::new(),
        };
        let at = ("Desk", "calendar", "Calendar");
        let is_own = |l: &Ledger, r| {
            let one = entry(r, "Lunch");
            l.is_own(("Desk", "calendar"), &[entry(r, "Lunch")], &one)
        };
        for way in ["Next Week", "cmd+t", "Go to Today", "cmd+right"] {
            let mut l = Ledger::default();
            l.see(&look(vec![entry(1, "Yoga")]));
            l.pressed("Desk", "cmd+n", true, false);
            l.typed(at, &[entry(1, "Yoga")], &field(""), "Lunch");
            l.pressed("Desk", "return", true, false);
            l.see(&look(vec![entry(1, "Yoga"), entry(2, "Lunch")]));
            assert!(is_own(&l, 2), "that one came with his step");
            l.pressed("Desk", way, way == "cmd+t", false);
            l.see(&look(vec![entry(3, "Lunch")]));
            assert!(!is_own(&l, 3), "after {way}");
        }
    }

    #[test]
    fn what_he_has_not_named_is_not_his() {
        let mut d = desk();
        d.ledger.pressed("Desk", "cmd+n", true, false);
        d.change(|l| l.push("New tyres".into()));
        let entries = listed(&["Call Lee", "New tyres"]);
        let is_own = |d: &Desk| d.ledger.is_own(("Desk", "inbox"), &entries, &entries[1]);
        assert!(!is_own(&d));
        d.types("New tyres", "Tennis");
        assert!(
            !is_own(&d),
            "it is called something else than what he typed"
        );
    }

    /// The new entry did not come, and the field with the name is still the one of something of theirs.
    #[test]
    fn what_was_called_for_and_never_came_makes_nothing_his() {
        let mut d = desk();
        d.ledger.pressed("Desk", "cmd+n", true, false);
        d.look(&[]);
        assert!(!d.ledger.begins("Desk", &field("Call Lee")));
        assert_eq!(
            d.ledger
                .renames_theirs("Desk", &field("Call Lee"), "Tennis", REQUEST)
                .as_deref(),
            Some("Call Lee")
        );
    }
}
