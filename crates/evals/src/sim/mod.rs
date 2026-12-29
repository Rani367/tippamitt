//! A pretend Mac with stateful apps. Everything is decided by its own state and by how often it was
//! looked at, never by the time of day or by chance, so the same inputs always lead to the same end.

pub mod app;
pub mod apps;
mod bridge;
mod picture;
pub mod shared;
pub mod ui;

pub use bridge::{Change, Latency, Pressed, Sim, changes};
pub use shared::{Facts, plain};

use crate::heldout::Guests;
use app::{App, Does, Press, Win};
use apps::{
    browser::Browser, calculator::Calculator, calendar::Calendar, finder::Finder, mail::Mail,
    notes::Notes, plain::PlainApp, settings::Settings, sketchpad::Sketchpad,
};
use chrono::NaiveDate;
use contract::AppInfo;
use shared::{Clipboard, MenuItem, Shared};
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};
use ui::{Area, Node, Scrolls, Ui};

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
    others: HashMap<u8, PlainApp>,
    /// Apps that a set of tasks brings along, in place of the plain ones of the same name.
    pub guests: Option<Guests>,
    /// Apps with a window on screen, front first.
    pub order: Vec<AppId>,
    focus: HashMap<(AppId, String), String>,
    /// The whole content of the focused field is selected.
    all_selected: bool,
    scrolls: HashMap<AppId, Scrolls>,
    menu: Option<Vec<MenuItem>>,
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
            others: HashMap::new(),
            guests: None,
            order: vec![AppId::Finder],
            focus: HashMap::new(),
            all_selected: false,
            scrolls: HashMap::new(),
            menu: None,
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
                None => self.others.get(&i)?,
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
            AppId::Plain(i) => match self.guests.as_mut().and_then(|g| g.app_mut(id)) {
                Some(guest) => guest,
                None => self
                    .others
                    .entry(i)
                    .or_insert_with(|| PlainApp::new(&id.info().name)),
            },
        };
        (app, &mut self.shared)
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
            self.all_selected = false;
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
        let Some(n) = wanted.filter(|n| !n.visible) else {
            return;
        };
        let area = v
            .areas
            .iter()
            .find(|a| a.group == n.group.as_deref().unwrap_or("window"));
        if let Some(a) = area.cloned() {
            let by = n.frame.center().y - a.frame.center().y;
            self.scroll(app, &v.win.key, &a, by);
        }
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
        let is_field = self
            .view(app, window)
            .is_some_and(|v| v.node(key).is_some_and(|n| n.role == "field" && !n.locked));
        if is_field && how == Press::Once {
            self.focus
                .insert((app, window.to_string()), key.to_string());
            self.all_selected = false;
        }
        let (owner, sh) = self.app_mut(app);
        owner.press(window, key, how, sh);
        self.settle(app, window);
        Ok(())
    }

    pub(crate) fn write(&mut self, app: AppId, window: &str, key: &str, text: &str) -> Done {
        self.focus
            .insert((app, window.to_string()), key.to_string());
        self.all_selected = false;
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

    /// Whether this field has the keyboard and its whole content is selected.
    pub(crate) fn has_all_selected(&self, app: AppId, window: &str, key: &str) -> bool {
        let focus = self.focus.get(&(app, window.to_string()));
        self.all_selected && focus.is_some_and(|k| k == key)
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
        let all = self.all_selected;
        let typed = |t: &str| if all { t.into() } else { f.with_typed(t) };
        let new = match keys {
            "cmd+a" => {
                self.all_selected = true;
                return true;
            }
            "cmd+c" | "cmd+x" if self.all_selected && !f.secure => {
                self.shared.clipboard = Clipboard::Text(now);
                if keys == "cmd+c" {
                    return true;
                }
                String::new()
            }
            "cmd+v" => match &self.shared.clipboard {
                Clipboard::Text(t) => typed(t),
                _ => return false,
            },
            "delete" if all => String::new(),
            "delete" => {
                let at = f.caret.unwrap_or(now.chars().count());
                let left = now.chars().enumerate();
                left.filter(|(i, _)| i + 1 != at).map(|(_, c)| c).collect()
            }
            "space" => typed(" "),
            "return" if f.multiline => typed("\n"),
            k if k.chars().count() == 1 => typed(k),
            k if k.len() == 7 && k.starts_with("shift+") => typed(&k[6..].to_uppercase()),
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
            let drawn = |n: &&Node| n.drawn_only || n.ocr;
            for n in v.nodes.iter().filter(|n| !(readable && drawn(n))) {
                let s = &n.states;
                (n.role, &n.name, &n.value, n.visible, n.paint).hash(&mut h);
                (s.disabled, s.focused, s.selected, s.checked, s.expanded).hash(&mut h);
            }
        }
        h.finish()
    }

    /// Bundle ids of all installed apps that take part in a task.
    pub fn everyday_apps(&self) -> HashSet<String> {
        let usual = REAL.iter().map(|(_, bundle, _)| *bundle);
        let guests = self.guests.iter().flat_map(|_| Guests::bundles());
        usual.chain(guests).map(str::to_string).collect()
    }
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
