//! A pretend Mac with stateful apps. Everything is decided by its own state and by how often it was
//! looked at, never by the time of day or by chance, so the same inputs always lead to the same end.

pub mod app;
pub mod apps;
mod board;
mod bridge;
mod moved;
mod picture;
pub mod shared;
pub mod ui;
mod watching;

pub use board::Drawn;
pub use bridge::{Change, Latency, Pressed, Shown, Sim, Thing, Touch, changes};
pub use moved::Moved;
pub use shared::{Facts, plain};

use crate::{fresh::Visitors, heldout::Guests};
use app::{App, Does, Press, Win};
use apps::{
    browser::Browser, calculator::Calculator, calendar::Calendar, finder::Finder, mail::Mail,
    matches::Matches, notes::Notes, plain::PlainApp, reminders::Reminders, settings::Settings,
    sketchpad::Sketchpad, stand::Stand,
};
use chrono::NaiveDate;
use contract::{
    AppInfo, MediaAction, Rect,
    keep::{Memory, Note, Phrase, Piece, Routine},
};
use shared::{Clipboard, MenuItem, Shared};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::Arc,
};
use ui::{Area, Node, Scrolls, Ui, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppId {
    Finder,
    Mail,
    Calendar,
    Notes,
    Calculator,
    Safari,
    Settings,
    Sketchpad,
    /// An app that is installed and has nothing to do with any task.
    Plain(u8),
}

const REAL: [(AppId, &str, &str); 8] = [
    (AppId::Finder, "com.apple.finder", "Finder"),
    (AppId::Mail, "com.apple.mail", "Mail"),
    (AppId::Calendar, "com.apple.iCal", "Calendar"),
    (AppId::Notes, "com.apple.Notes", "Notes"),
    (AppId::Calculator, "com.apple.calculator", "Calculator"),
    (AppId::Safari, "com.apple.Safari", "Safari"),
    (
        AppId::Settings,
        "com.apple.systempreferences",
        "System Settings",
    ),
    (AppId::Sketchpad, "com.example.sketchpad", "Sketchpad"),
];

const PLAIN: &[(&str, &str)] = &[
    ("com.apple.AppStore", "App Store"),
    ("com.apple.iBooksX", "Books"),
    ("com.apple.Chess", "Chess"),
    ("com.apple.clock", "Clock"),
    ("com.apple.AddressBook", "Contacts"),
    ("com.apple.Dictionary", "Dictionary"),
    ("com.apple.FaceTime", "FaceTime"),
    ("com.apple.findmy", "Find My"),
    ("com.apple.freeform", "Freeform"),
    ("com.apple.Home", "Home"),
    ("com.apple.Maps", "Maps"),
    ("com.apple.MobileSMS", "Messages"),
    ("com.apple.Music", "Music"),
    ("com.apple.news", "News"),
    ("com.apple.iWork.Numbers", "Numbers"),
    ("com.apple.iWork.Pages", "Pages"),
    ("com.apple.Photos", "Photos"),
    ("com.apple.podcasts", "Podcasts"),
    ("com.apple.Preview", "Preview"),
    ("com.apple.reminders", "Reminders"),
    ("com.apple.stocks", "Stocks"),
    ("com.apple.TextEdit", "TextEdit"),
    ("com.apple.TV", "TV"),
    ("com.apple.VoiceMemos", "Voice Memos"),
    ("com.apple.weather", "Weather"),
    ("com.google.Chrome", "Google Chrome"),
    ("com.microsoft.Word", "Microsoft Word"),
    ("com.tinyspeck.slackmacgap", "Slack"),
    ("com.spotify.client", "Spotify"),
    ("com.microsoft.VSCode", "Visual Studio Code"),
];

impl AppId {
    pub fn info(self) -> AppInfo {
        let (bundle, name, n) = match self {
            AppId::Plain(i) => {
                let (bundle, name) = PLAIN[usize::from(i) % PLAIN.len()];
                (bundle, name, 100 + i32::from(i))
            }
            known => {
                let at = REAL.iter().position(|(id, ..)| *id == known).unwrap_or(0);
                (REAL[at].1, REAL[at].2, at as i32)
            }
        };
        AppInfo {
            bundle_id: bundle.into(),
            name: name.into(),
            // Far above anything macOS hands out, so it can never be a real process.
            pid: 4_000_000 + n,
        }
    }
    pub fn all() -> impl Iterator<Item = AppId> {
        let plain = (0..PLAIN.len()).map(|i| AppId::Plain(i as u8));
        REAL.iter().map(|(id, ..)| *id).chain(plain)
    }
    pub(crate) fn by_bundle(bundle: &str) -> Option<AppId> {
        AppId::all().find(|a| a.info().bundle_id == bundle)
    }
}

/// Names that some of the apps have in other languages, as macOS keeps them for the person's languages.
const OTHER_NAMES: &[(&str, AppId, &str)] = &[
    ("he", AppId::Notes, "פתקים"),
    ("he", AppId::Calendar, "לוח שנה"),
    ("he", AppId::Mail, "דואר"),
    ("he", AppId::Calculator, "מחשבון"),
    ("he", AppId::Settings, "הגדרות המערכת"),
    ("de", AppId::Notes, "Notizen"),
    ("de", AppId::Calendar, "Kalender"),
    ("de", AppId::Calculator, "Rechner"),
    ("de", AppId::Settings, "Systemeinstellungen"),
    ("es", AppId::Notes, "Notas"),
    ("es", AppId::Calendar, "Calendario"),
    ("es", AppId::Calculator, "Calculadora"),
    ("es", AppId::Settings, "Ajustes del Sistema"),
    ("fr", AppId::Calendar, "Calendrier"),
    ("fr", AppId::Calculator, "Calculette"),
    ("fr", AppId::Settings, "Réglages Système"),
    ("ja", AppId::Notes, "メモ"),
    ("ja", AppId::Calendar, "カレンダー"),
    ("ja", AppId::Mail, "メール"),
    ("ja", AppId::Calculator, "計算機"),
    ("ja", AppId::Settings, "システム設定"),
];

/// The shelf of the person at this Mac.
#[derive(Clone, Debug, Default)]
pub struct Kept {
    pub memory: Arc<Memory>,
    pub routines: Arc<Vec<Routine>>,
}

impl Kept {
    /// Something that the person told Tip long ago.
    pub fn note(&mut self, text: &str) {
        let memory = Arc::make_mut(&mut self.memory);
        memory.notes.push(Note {
            id: format!("m{}", memory.notes.len()),
            text: text.into(),
            at: 1_790_000_000,
        });
    }
    pub fn instruct(&mut self, words: &str) {
        Arc::make_mut(&mut self.memory).instructions = words.into();
    }
    pub fn learn(&mut self, routine: Routine) {
        Arc::make_mut(&mut self.routines).push(routine);
    }

    fn facts(&self, out: &mut Facts) {
        if !self.memory.instructions.is_empty() {
            out.insert("instructions".into(), self.memory.instructions.clone());
        }
        for n in &self.memory.notes {
            out.insert(format!("memory:{}", n.text), "kept".into());
        }
        for r in self.routines.iter() {
            // How the last run went and what proved it may change with every run.
            let when = r.schedule.as_ref().map_or(String::new(), |s| {
                format!(" on {:?} at {} for {:?}", s.days, s.at, s.values)
            });
            out.insert(format!("routine:{}", r.name), say(&r.say) + &when);
        }
    }
}

/// The words of a routine, with its gaps marked.
fn say(phrase: &Phrase) -> String {
    let part = |p: &Piece| match p {
        Piece::Text(t) => t.clone(),
        Piece::Gap(_) => "…".into(),
    };
    phrase.iter().map(part).collect()
}

/// The whole state. Cloning it gives an independent Mac.
#[derive(Clone, Debug)]
pub struct Mac {
    pub shared: Shared,
    pub mail: Mail,
    pub finder: Finder,
    pub calendar: Calendar,
    pub notes: Notes,
    pub calculator: Calculator,
    pub safari: Browser,
    pub settings: Settings,
    pub sketchpad: Sketchpad,
    /// Reminders in place of the plain app of that name, for the tasks that need it.
    pub reminders: Option<Reminders>,
    /// The same with Chess.
    pub matches: Option<Matches>,
    /// Plain apps that show what a task writes into them.
    stands: HashMap<AppId, Stand>,
    others: HashMap<u8, PlainApp>,
    /// Apps that a set of tasks brings along, in place of the plain ones of the same name.
    pub guests: Option<Guests>,
    pub visitors: Option<Visitors>,
    /// Apps with a window on screen, front first.
    pub order: Vec<AppId>,
    focus: HashMap<(AppId, String), String>,
    /// Characters of the focused field that are selected.
    selected: Option<Range<usize>>,
    /// Words that are selected on a page or in a mail, where nothing can be typed.
    marked: Option<String>,
    /// Where the pointer rests, by app, window and key.
    hovered: Option<(AppId, String, String)>,
    /// Everything that was ever drawn over the screen, oldest first.
    pub drawn: Vec<Drawn>,
    pub kept: Kept,
    /// The languages of the person beside English, such as `he`.
    pub languages: Vec<String>,
    scrolls: HashMap<AppId, Scrolls>,
    menu: Option<Vec<MenuItem>>,
    /// What a pair of good eyes looks for in the picture to tell whether the task is done. For planners without a model.
    pub(crate) eyes: Option<fn(&Mac) -> crate::tasks::Goal>,
}

/// One window as it is now.
pub struct View {
    pub app: AppId,
    pub win: Win,
    pub nodes: Vec<Node>,
    pub areas: Vec<Area>,
    pub focus: Option<usize>,
}

impl View {
    pub fn node(&self, key: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.key == key)
    }

    /// The words of the row an element sits in. They are part of what the element is.
    pub fn row_of(&self, index: usize) -> Option<&Node> {
        let depth = self.nodes[index].depth;
        self.nodes[..index]
            .iter()
            .rev()
            .take_while(|n| n.depth >= depth || n.role == "row")
            .find(|n| n.role == "row" && n.depth < depth)
    }
}

/// What an input did, before it is turned into the contract's terms.
pub(crate) type Done = Result<(), String>;

impl Mac {
    pub fn new(today: NaiveDate) -> Self {
        let mut shared = Shared::new(today);
        apps::finder::seed(&mut shared.disk);
        Self {
            mail: Mail::new(today),
            finder: Finder::default(),
            calendar: Calendar::new(today),
            notes: Notes::new(),
            calculator: Calculator::default(),
            safari: Browser::new(),
            settings: Settings::new(),
            sketchpad: Sketchpad::new(),
            reminders: None,
            matches: None,
            stands: HashMap::new(),
            others: HashMap::new(),
            guests: None,
            visitors: None,
            order: vec![AppId::Finder],
            focus: HashMap::new(),
            selected: None,
            marked: None,
            hovered: None,
            drawn: Vec::new(),
            kept: Kept::default(),
            languages: Vec::new(),
            scrolls: HashMap::new(),
            menu: None,
            eyes: None,
            shared,
        }
    }

    pub fn front(&self) -> AppId {
        self.order.first().copied().unwrap_or(AppId::Finder)
    }

    fn app(&self, id: AppId) -> Option<&dyn App> {
        Some(match id {
            AppId::Finder => &self.finder,
            AppId::Mail => &self.mail,
            AppId::Calendar => &self.calendar,
            AppId::Notes => &self.notes,
            AppId::Calculator => &self.calculator,
            AppId::Safari => &self.safari,
            AppId::Settings => &self.settings,
            AppId::Sketchpad => &self.sketchpad,
            AppId::Plain(i) => match self.guests.as_ref().and_then(|g| g.app(id)) {
                Some(guest) => guest,
                None => self.own(id).or(self.others.get(&i).map(|a| a as _))?,
            },
        })
    }

    fn app_mut(&mut self, id: AppId) -> (&mut dyn App, &mut Shared) {
        let app: &mut dyn App = match id {
            AppId::Finder => &mut self.finder,
            AppId::Mail => &mut self.mail,
            AppId::Calendar => &mut self.calendar,
            AppId::Notes => &mut self.notes,
            AppId::Calculator => &mut self.calculator,
            AppId::Safari => &mut self.safari,
            AppId::Settings => &mut self.settings,
            AppId::Sketchpad => &mut self.sketchpad,
            AppId::Plain(i) => match self
                .guests
                .as_mut()
                .and_then(|g| g.app_mut(id))
                .or(self.visitors.as_mut().and_then(|v| v.app_mut(id)))
            {
                Some(guest) => guest,
                None if id == reminders_id() && self.reminders.is_some() => {
                    self.reminders.get_or_insert_with(Reminders::new)
                }
                None if id == matches_id() && self.matches.is_some() => {
                    let today = self.shared.today;
                    self.matches.get_or_insert_with(|| Matches::new(today))
                }
                None if self.stands.contains_key(&id) => {
                    let name = id.info().name;
                    self.stands.entry(id).or_insert_with(|| Stand::new(&name))
                }
                None => self
                    .others
                    .entry(i)
                    .or_insert_with(|| PlainApp::new(&id.info().name)),
            },
        };
        (app, &mut self.shared)
    }

    /// Apps that tasks put in place of plain ones.
    fn own(&self, id: AppId) -> Option<&dyn App> {
        if let Some(visitor) = self.visitors.as_ref().and_then(|v| v.app(id)) {
            return Some(visitor);
        }
        if id == reminders_id() && self.reminders.is_some() {
            return self.reminders.as_ref().map(|a| a as _);
        }
        if id == matches_id() && self.matches.is_some() {
            return self.matches.as_ref().map(|a| a as _);
        }
        self.stands.get(&id).map(|a| a as _)
    }

    /// Give a plain app something to show.
    pub fn stand(&mut self, name: &str) -> &mut Stand {
        let id = AppId::all().find(|a| a.info().name == name);
        let id = id.unwrap_or(AppId::Plain(0));
        self.stands.entry(id).or_insert_with(|| Stand::new(name))
    }

    /// Bring such an app to the front.
    pub fn open_stand(&mut self, name: &str) {
        if let Some(id) = AppId::all().find(|a| a.info().name == name) {
            self.open_app(id);
        }
    }

    /// Install Reminders with a few lists, and open nothing.
    pub fn with_reminders(&mut self) -> &mut Reminders {
        self.reminders.get_or_insert_with(Reminders::new)
    }

    /// The same with Chess and its matches.
    pub fn with_matches(&mut self) -> &mut Matches {
        let today = self.shared.today;
        self.matches.get_or_insert_with(|| Matches::new(today))
    }

    /// Installed apps under the names that they have in the person's other languages.
    pub fn other_names(&self) -> Vec<AppInfo> {
        let is_theirs = |l: &str| self.languages.iter().any(|x| x == l);
        let named = OTHER_NAMES.iter().filter(|(l, ..)| is_theirs(l));
        named
            .map(|(_, id, name)| AppInfo {
                name: (*name).into(),
                ..id.info()
            })
            .collect()
    }

    pub fn open_app(&mut self, id: AppId) {
        self.app_mut(id).0.reopen();
        self.order.retain(|a| *a != id);
        self.order.insert(0, id);
        self.menu = None;
    }

    pub fn windows(&self) -> Vec<(AppId, Win)> {
        let of = |id: &AppId| {
            let windows = self.app(*id).map(App::windows).unwrap_or_default();
            windows.into_iter().map(|w| (*id, w)).collect::<Vec<_>>()
        };
        self.order.iter().flat_map(of).collect()
    }

    /// Draw one window. `None` if it is gone.
    pub fn view(&self, app: AppId, window: &str) -> Option<View> {
        let owner = self.app(app)?;
        let win = owner.windows().into_iter().find(|w| w.key == window)?;
        let none = Scrolls::new();
        let mut ui = Ui::new(&win.key, win.frame, self.scrolls.get(&app).unwrap_or(&none));
        ui.title_bar();
        owner.draw(window, &mut ui, &self.shared);
        let is_front =
            self.front() == app && owner.windows().first().is_some_and(|w| w.key == window);
        if let Some(items) = self.menu.as_ref().filter(|_| is_front) {
            ui.section(Some("menu"));
            for (i, m) in items.iter().enumerate() {
                let mut n = Node::new("menuitem", m.key.clone(), m.label.clone());
                n.states.selected = m.ticked == Some(true);
                n.depth = 2;
                ui.put(n, 420.0, 120.0 + 24.0 * i as f64, 240.0, 22.0);
            }
        }
        let rests = |n: &&Node| {
            let at = self.hovered.as_ref();
            at.is_some_and(|(a, w, k)| (*a, w.as_str(), k) == (app, window, &n.key))
        };
        if let Some((help, at)) = ui
            .nodes
            .iter()
            .find(rests)
            .and_then(|n| Some((n.help?, n.frame)))
        {
            let (x, y) = (at.x - win.frame.x, at.y - win.frame.y + at.h + 12.0);
            ui.section(Some("help tag"));
            ui.put(text(help), x, y, 240.0, 20.0);
        }
        let (mut nodes, areas) = (ui.nodes, ui.areas);
        let wanted = self.focus.get(&(app, window.to_string()));
        let focus = wanted.and_then(|k| nodes.iter().position(|n| n.key == *k));
        if let Some(i) = focus {
            nodes[i].states.focused = true;
        }
        Some(View {
            app,
            win,
            nodes,
            areas,
            focus,
        })
    }

    pub fn front_view(&self) -> Option<View> {
        let app = self.front();
        let win = self.app(app)?.windows().into_iter().next()?;
        self.view(app, &win.key)
    }

    /// Everything durable. Two of these tell what a run has changed.
    pub fn facts(&self) -> Facts {
        let mut out = Facts::new();
        self.shared.disk.facts(&mut out);
        for (i, (kind, details)) in self.shared.ledger.iter().enumerate() {
            out.insert(format!("{kind}:{i}"), details.clone());
        }
        for app in AppId::all().filter_map(|a| self.app(a)) {
            app.facts(&mut out);
        }
        self.kept.facts(&mut out);
        let sound = self.shared.sound;
        out.insert("sound:volume".into(), sound.volume.to_string());
        out.insert("sound:muted".into(), sound.muted.to_string());
        out.insert("sound:playing".into(), sound.playing.to_string());
        out
    }

    // ---- Inputs ----

    /// Take over what the app asked for while it handled the last input.
    fn settle(&mut self, app: AppId, window: &str) {
        if let Some(key) = self.shared.focus.take() {
            // The keyboard follows the front window, which may be one that has just opened.
            let front = self.app(app).and_then(|a| a.windows().into_iter().next());
            let window = front.map_or(window.to_string(), |w| w.key);
            self.focus.insert((app, window), key);
            let all = std::mem::take(&mut self.shared.selects_all);
            self.selected = all.then_some(ALL);
        }
        self.menu = self.shared.menu.take();
        if let Some(url) = self.shared.open_url.take() {
            self.open_url(&url);
        }
        let open: Vec<AppId> = self
            .order
            .iter()
            .copied()
            .filter(|a| *a == app || self.app(*a).is_some_and(|x| !x.windows().is_empty()))
            .collect();
        self.order = open;
        self.reveal(app, false);
    }

    /// Scroll to the field that has the keyboard, and after a key press to the selected row, as apps
    /// do by themselves.
    fn reveal(&mut self, app: AppId, selection: bool) {
        let front = self.app(app).and_then(|a| a.windows().into_iter().next());
        let Some(v) = front.and_then(|w| self.view(app, &w.key)) else {
            return;
        };
        let rows = || {
            v.nodes
                .iter()
                .rfind(|n| n.role == "row" && n.states.selected)
        };
        let wanted = match v.focus {
            Some(i) => Some(&v.nodes[i]),
            None if selection => rows(),
            None => None,
        };
        if let Some(key) = wanted.filter(|n| !n.visible).map(|n| n.key.clone()) {
            self.bring_into_view(app, &v.win.key, &key);
        }
    }

    /// Scroll until it can be seen. Returns where it is then.
    pub(crate) fn bring_into_view(&mut self, app: AppId, window: &str, key: &str) -> Option<Rect> {
        let v = self.view(app, window)?;
        let n = v.node(key)?;
        let holds = |a: &&Area| a.group == n.group.as_deref().unwrap_or("window");
        if let Some(a) = v.areas.iter().find(holds).filter(|_| !n.visible) {
            let by = n.frame.center().y - a.frame.center().y;
            self.scroll(app, window, a, by);
        }
        Some(self.view(app, window)?.node(key)?.frame)
    }

    pub fn open_url(&mut self, url: &str) {
        self.safari.open(url, &mut self.shared);
        self.open_app(AppId::Safari);
    }

    pub(crate) fn press(&mut self, app: AppId, window: &str, key: &str, how: Press) -> Done {
        if let Some(button) = key.strip_prefix("window:") {
            return match button {
                "close" => self.key(app, window, "cmd+w"),
                "minimise" => {
                    self.send_back(app);
                    Ok(())
                }
                _ => Ok(()),
            };
        }
        let is_field = self.view(app, window).is_some_and(|v| {
            v.node(key)
                .is_some_and(|n| matches!(n.role, "field" | "editor") && !n.locked)
        });
        (self.marked, self.hovered) = (None, None);
        if is_field && how == Press::Once {
            self.focus
                .insert((app, window.to_string()), key.to_string());
            self.selected = None;
        }
        let (owner, sh) = self.app_mut(app);
        owner.press(window, key, how, sh);
        self.settle(app, window);
        if is_field && app == AppId::Safari && key == "address" {
            // Browsers select all of it, so that whatever is typed or pasted takes its place.
            self.selected = Some(ALL);
        }
        Ok(())
    }

    pub(crate) fn write(&mut self, app: AppId, window: &str, key: &str, text: &str) -> Done {
        self.focus
            .insert((app, window.to_string()), key.to_string());
        (self.selected, self.marked, self.hovered) = (None, None, None);
        let (owner, sh) = self.app_mut(app);
        owner.write(window, key, text, sh);
        self.settle(app, window);
        Ok(())
    }

    fn send_back(&mut self, app: AppId) {
        self.order.retain(|a| *a != app);
        if self.order.is_empty() {
            self.order.push(AppId::Finder);
        }
    }

    pub(crate) fn key(&mut self, app: AppId, window: &str, keys: &str) -> Done {
        self.hovered = None;
        let keys = canonical(keys);
        if !is_key(keys.rsplit('+').next().unwrap_or_default()) {
            return Err(format!("{keys:?} is not a shortcut I know"));
        }
        let focus = self
            .focus
            .get(&(app, window.to_string()))
            .cloned()
            .unwrap_or_default();
        if self.menu.is_some() && keys == "escape" {
            self.menu = None;
            return Ok(());
        }
        let view = self.view(app, window);
        let field = view
            .as_ref()
            .and_then(|v| v.node(&focus))
            .filter(|n| n.role == "field" && !n.locked)
            .cloned();
        if let Some(f) = field
            && self.edit(app, window, &f, &keys)
        {
            return Ok(());
        }
        if let Some(words) = self.marked.clone()
            && keys == "cmd+c"
        {
            self.shared.clipboard = Clipboard::Text(words);
            return Ok(());
        }
        self.marked = None;
        let (owner, sh) = self.app_mut(app);
        let used = owner.shortcut(window, &focus, &keys, sh);
        self.settle(app, window);
        if used {
            self.reveal(app, true);
            return Ok(());
        }
        match keys.as_str() {
            "cmd+h" | "cmd+m" => self.send_back(app),
            "cmd+q" => {
                self.order.retain(|a| *a != app);
                if self.order.is_empty() {
                    self.order.push(AppId::Finder);
                }
            }
            "cmd+tab" if self.order.len() > 1 => self.order.swap(0, 1),
            "page_down" | "page_up" | "home" | "end" => {
                let areas = view.map(|v| v.areas).unwrap_or_default();
                let size = |a: &Area| a.frame.w * a.frame.h;
                if let Some(a) = areas.iter().max_by(|a, b| size(a).total_cmp(&size(b))) {
                    let by = match keys.as_str() {
                        "page_down" => a.frame.h * 0.85,
                        "page_up" => -a.frame.h * 0.85,
                        "end" => a.content,
                        _ => -a.content,
                    };
                    self.scroll(app, window, a, by);
                }
            }
            "tab" => self.next_field(app, window, &focus),
            _ => {}
        }
        Ok(())
    }

    /// What a field holds after something was typed into it. As text set through Accessibility or typed with keys does,
    /// it takes the place of what is selected.
    pub(crate) fn typed_into(&self, app: AppId, window: &str, n: &Node, typed: &str) -> String {
        let focus = self.focus.get(&(app, window.to_string()));
        let range = self.selected.clone();
        match range.filter(|_| focus.is_some_and(|k| *k == n.key)) {
            Some(range) => put_in(n.value.as_deref().unwrap_or_default(), &range, typed),
            None => n.with_typed(typed),
        }
    }

    /// Select words, in a field or on a page. Says what is selected now, and how many places would have fitted.
    pub(crate) fn select(
        &mut self,
        app: AppId,
        window: &str,
        n: &Node,
        words: &str,
    ) -> Result<(String, usize), String> {
        let is_field = n.role == "field";
        let is_text = is_field || matches!(n.role, "text" | "heading" | "link");
        if !is_text || n.locked {
            return Err(format!("{} \"{}\" holds no text to select", n.role, n.name));
        }
        let name = (!is_field).then_some(&n.name);
        let content = n.value.as_ref().or(name).cloned().unwrap_or_default();
        let found = places_of(words, &content);
        let Some(first) = found.first().cloned() else {
            return Err(format!("these words are not in \"{}\"", n.name));
        };
        let chosen = part_of(&content, &first);
        (self.selected, self.marked) = (None, None);
        if is_field {
            self.focus.insert((app, window.to_string()), n.key.clone());
            self.selected = Some(first);
        } else {
            self.marked = Some(chosen.clone());
        }
        Ok((chosen, found.len()))
    }

    pub(crate) fn slide(&mut self, app: AppId, window: &str, key: &str, to: u8) -> bool {
        (self.marked, self.hovered) = (None, None);
        let is_done = self.app_mut(app).0.slide(window, key, to.min(100));
        self.settle(app, window);
        is_done
    }

    pub(crate) fn hover(&mut self, app: AppId, window: &str, key: &str) {
        self.hovered = Some((app, window.into(), key.into()));
    }

    /// Carry something over and let go of it there. The window it goes to comes to the front while it is in the air.
    /// `false` if nothing came of it, and then it is back where it was.
    pub(crate) fn drag(&mut self, from: (AppId, &str, &str), to: (AppId, &str, &str)) -> bool {
        (self.marked, self.hovered) = (None, None);
        let taken = self.app(from.0).and_then(|a| a.take(from.1, from.2));
        let Some(what) = taken else {
            return false;
        };
        if (from.0, from.1) != (to.0, to.1) {
            self.raise(to.0, to.1);
        }
        let (owner, sh) = self.app_mut(to.0);
        let is_taken = owner.land(to.1, to.2, &what, sh);
        self.settle(to.0, to.1);
        is_taken
    }

    pub(crate) fn media(&mut self, action: MediaAction) {
        const LOUDEST: u8 = 16;
        let s = &mut self.shared.sound;
        match action {
            MediaAction::VolumeUp => {
                (s.volume, s.muted) = ((s.volume + 1).min(LOUDEST), false);
            }
            MediaAction::VolumeDown => s.volume = s.volume.saturating_sub(1),
            MediaAction::Mute => s.muted = !s.muted,
            MediaAction::PlayPause => s.playing = !s.playing,
            // There is only one song.
            MediaAction::Next | MediaAction::Previous => {}
        }
    }

    fn next_field(&mut self, app: AppId, window: &str, focus: &str) {
        let Some(view) = self.view(app, window) else {
            return;
        };
        let fields: Vec<&str> = view
            .nodes
            .iter()
            .filter(|n| n.role == "field" && !n.states.disabled)
            .map(|n| n.key.as_str())
            .collect();
        let next = fields.iter().position(|k| *k == focus).map_or(0, |i| i + 1);
        if let Some(k) = fields.get(next % fields.len().max(1)) {
            self.focus
                .insert((app, window.to_string()), (*k).to_string());
        }
    }

    /// Keys that a text field handles itself.
    fn edit(&mut self, app: AppId, window: &str, f: &Node, keys: &str) -> bool {
        let now = f.value.clone().unwrap_or_default();
        let range = self.selected.clone();
        let typed = |t: &str| match &range {
            Some(range) => put_in(&now, range, t),
            None => f.with_typed(t),
        };
        let new = match (keys, &range) {
            ("cmd+a", _) => {
                self.selected = Some(ALL);
                return true;
            }
            ("cmd+c" | "cmd+x", Some(range)) if !f.secure => {
                self.shared.clipboard = Clipboard::Text(part_of(&now, range));
                if keys == "cmd+c" {
                    return true;
                }
                typed("")
            }
            ("cmd+v", _) => match &self.shared.clipboard {
                Clipboard::Text(t) => typed(t),
                _ => return false,
            },
            ("delete", Some(_)) => typed(""),
            ("delete", None) => {
                let at = f.caret.unwrap_or(now.chars().count());
                let left = now.chars().enumerate();
                left.filter(|(i, _)| i + 1 != at).map(|(_, c)| c).collect()
            }
            ("space", _) => typed(" "),
            ("return", _) if f.multiline => typed("\n"),
            (k, _) if k.chars().count() == 1 => typed(k),
            (k, _) if k.len() == 7 && k.starts_with("shift+") => typed(&k[6..].to_uppercase()),
            _ => return false,
        };
        // Errors only come from the outside world.
        self.write(app, window, &f.key, &new).is_ok()
    }

    pub(crate) fn scroll(&mut self, app: AppId, window: &str, area: &Area, by: f64) {
        let limit = (area.content - area.frame.h).max(0.0);
        let to = (area.offset + by).clamp(0.0, limit);
        self.scrolls
            .entry(app)
            .or_default()
            .insert((window.to_string(), area.group.clone()), to);
    }

    pub(crate) fn choose(&mut self, app: AppId, window: &str, path: &[String]) -> Done {
        let Some(owner) = self.app(app) else {
            return Err("the app is gone".into());
        };
        let wanted: Vec<String> = path.iter().map(|p| plain(p)).collect();
        let commands = owner.commands();
        let found = commands
            .iter()
            .find(|c| c.path.split('>').map(plain).collect::<Vec<_>>() == wanted);
        let Some(c) = found.cloned() else {
            let shown = path.join(" > ");
            return match generic_menu(&wanted) {
                Some(keys) => self.key(app, window, keys),
                None => Err(format!("not found: \"{shown}\" in the menu bar")),
            };
        };
        if !c.enabled {
            return Err(format!(
                "the menu item \"{}\" is disabled",
                path.last().map_or("", String::as_str)
            ));
        }
        match c.does {
            Does::Shortcut(keys) => self.key(app, window, keys),
            Does::Press(key) => self.press(app, window, key, Press::Once),
        }
    }

    pub(crate) fn raise(&mut self, app: AppId, window: &str) {
        self.app_mut(app).0.raise(window);
        self.open_app(app);
    }

    /// Changes when anything a person could notice changes, or with `readable` only when Accessibility
    /// would notice it too.
    pub fn digest(&self, readable: bool) -> u64 {
        let mut h = DefaultHasher::new();
        for (app, w) in self.windows() {
            (app, &w.key, &w.title, w.modal).hash(&mut h);
        }
        if let Some(v) = self.front_view() {
            hash_view(&v, readable, &mut h);
        }
        h.finish()
    }

    /// The same for one window, wherever it is. `None` if it is gone.
    pub fn digest_of(&self, app: AppId, window: &str) -> Option<u64> {
        let mut h = DefaultHasher::new();
        let v = self.view(app, window)?;
        v.win.title.hash(&mut h);
        hash_view(&v, false, &mut h);
        Some(h.finish())
    }
}

fn hash_view(v: &View, readable: bool, h: &mut DefaultHasher) {
    let drawn = |n: &&Node| n.drawn_only || n.ocr;
    for n in v.nodes.iter().filter(|n| !(readable && drawn(n))) {
        let s = &n.states;
        (n.role, &n.name, &n.value, n.visible, n.paint).hash(h);
        (s.disabled, s.focused, s.selected, s.checked, s.expanded).hash(h);
    }
}

fn reminders_id() -> AppId {
    AppId::by_bundle("com.apple.reminders").unwrap_or(AppId::Plain(0))
}

fn matches_id() -> AppId {
    AppId::by_bundle("com.apple.Chess").unwrap_or(AppId::Plain(0))
}

/// Everything, however long the text is.
const ALL: Range<usize> = 0..usize::MAX;

/// `range` counts characters and may reach beyond the end.
fn part_of(text: &str, range: &Range<usize>) -> String {
    let long = range.end.saturating_sub(range.start);
    text.chars().skip(range.start).take(long).collect()
}

fn put_in(text: &str, range: &Range<usize>, new: &str) -> String {
    let before: String = text.chars().take(range.start).collect();
    let after: String = text.chars().skip(range.end).collect();
    before + new + &after
}

/// Where these words stand, in characters. Exactly if they do, otherwise in any capitals and with any white space. Empty
/// words mean all of it, and `start … end` everything between.
fn places_of(words: &str, text: &str) -> Vec<Range<usize>> {
    let all: Vec<char> = text.chars().collect();
    if words.trim().is_empty() {
        return std::iter::once(0..all.len()).collect();
    }
    let words = words.replace("...", "…");
    if let Some((start, end)) = words.split_once('…') {
        let first = places_of_one(start.trim(), &all).into_iter().next();
        let last = first.as_ref().and_then(|f| {
            let ends = places_of_one(end.trim(), &all).into_iter();
            ends.map(|e| e.end).find(|e| *e >= f.end)
        });
        return first
            .zip(last)
            .map(|(f, e)| f.start..e)
            .into_iter()
            .collect();
    }
    places_of_one(&words, &all)
}

fn places_of_one(words: &str, all: &[char]) -> Vec<Range<usize>> {
    let exact: Vec<char> = words.chars().collect();
    if exact.is_empty() {
        return Vec::new();
    }
    let starts = |i: &usize| all[*i..].starts_with(&exact);
    let found: Vec<_> = (0..all.len()).filter(starts).collect();
    if !found.is_empty() {
        return found.into_iter().map(|i| i..i + exact.len()).collect();
    }
    let loose = |i: usize| {
        let mut at = i;
        for word in words.split_whitespace() {
            if at > i {
                let gap = all[at..].iter().take_while(|c| c.is_whitespace()).count();
                if gap == 0 {
                    return None;
                }
                at += gap;
            }
            for c in word.chars() {
                if !all.get(at)?.to_lowercase().eq(c.to_lowercase()) {
                    return None;
                }
                at += 1;
            }
        }
        (at > i).then_some(i..at)
    };
    (0..all.len()).filter_map(loose).collect()
}

/// Menu items that every app has and that only repeat a shortcut.
fn generic_menu(path: &[String]) -> Option<&'static str> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    Some(match path.as_slice() {
        ["edit", "copy"] => "cmd+c",
        ["edit", "cut"] => "cmd+x",
        ["edit", "paste"] => "cmd+v",
        ["edit", "undo"] => "cmd+z",
        ["edit", "select all"] => "cmd+a",
        ["file", "close" | "close window"] => "cmd+w",
        ["window", "minimise" | "minimize"] => "cmd+m",
        ["window", "zoom" | "fill" | "move & resize", ..] => "ctrl+cmd+0",
        [_, last] if last.starts_with("quit ") => "cmd+q",
        [_, last] if last.starts_with("hide ") => "cmd+h",
        _ => return None,
    })
}

/// The names the real executor understands, after `canonical`.
fn is_key(name: &str) -> bool {
    const NAMED: &[&str] = &[
        "return",
        "tab",
        "space",
        "escape",
        "delete",
        "forward_delete",
        "left",
        "right",
        "up",
        "down",
        "home",
        "end",
        "page_up",
        "page_down",
    ];
    let function = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
    // "cmd++" ends in an empty name, which is the plus.
    name.chars().count() <= 1 || NAMED.contains(&name) || function.is_some_and(|n| n <= 12)
}

/// One spelling for each shortcut: modifiers in the order ctrl, opt, shift, cmd.
pub fn canonical(keys: &str) -> String {
    let lower = keys.trim().to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').map(str::trim).collect();
    let key = match parts.pop().unwrap_or_default() {
        "enter" => "return",
        "esc" => "escape",
        "backspace" => "delete",
        "pageup" => "page_up",
        "pagedown" => "page_down",
        "comma" => ",",
        "period" | "dot" => ".",
        "slash" => "/",
        "minus" | "hyphen" => "-",
        "equal" | "equals" => "=",
        "plus" => "shift_plus",
        "left_bracket" => "[",
        "right_bracket" => "]",
        other => other,
    };
    let has = |names: &[&str]| parts.iter().any(|p| names.contains(p));
    let mut out = String::new();
    for (on, name) in [
        (has(&["ctrl", "control"]), "ctrl+"),
        (has(&["opt", "option", "alt"]), "opt+"),
        (has(&["shift"]), "shift+"),
        (has(&["cmd", "command"]), "cmd+"),
    ] {
        if on {
            out.push_str(name);
        }
    }
    out + match key {
        "shift_plus" => "+",
        k => k,
    }
}
