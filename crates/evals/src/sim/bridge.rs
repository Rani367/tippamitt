//! Puts the pretend Mac behind the same traits as the real one. References, stale elements and the
//! difference between "confirmed", "no visible change" and "unknown" follow the `control` crate.
//!
//! This file is the only one that knows those traits.

use super::{
    AppId, Mac, View,
    app::Press,
    picture,
    shared::Facts,
    ui::{Area, Node},
};
use contract::{
    AppInfo, Button, ControlError, Direction, Effect, Element, Entry, Epoch, Frame, Guard, Input,
    Perceive, Point, Rect, Ref, Snapshot, Source, States, Target, TypeMode, WindowInfo, WindowRef,
};
use policy::{Execute, Permit};
use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    thread::sleep,
    time::{Duration, Instant},
};

/// How long the pretend Mac takes. Zero for tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct Latency {
    pub look: Duration,
    pub act: Duration,
}

impl Latency {
    /// About what the real reader and executor need for a medium-sized window.
    pub fn real() -> Self {
        Self {
            look: Duration::from_millis(40),
            act: Duration::from_millis(120),
        }
    }
}

/// One input that really reached the Mac.
#[derive(Clone, Debug)]
pub struct Pressed {
    pub app: AppId,
    /// Such as `click button "Send"`, from the live element.
    pub what: String,
    /// Durable things that differ from before, as `key: old -> new`.
    pub changed: Vec<Change>,
    pub without_effect: bool,
    /// Names the exact input and its epoch, as the number of an approval card does.
    pub mark: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

pub fn changes(old: &Facts, new: &Facts) -> Vec<Change> {
    let gone = old.iter().filter(|(k, _)| !new.contains_key(*k));
    let gone = gone.map(|(k, v)| (k, Some(v), None));
    let other = new
        .iter()
        .filter(|(k, v)| old.get(*k) != Some(v))
        .map(|(k, v)| (k, old.get(k), Some(v)));
    gone.chain(other)
        .map(|(k, old, new)| Change {
            key: k.clone(),
            old: old.cloned(),
            new: new.cloned(),
        })
        .collect()
}

/// What makes an element itself. If any of it changes, its reference is stale.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Identity {
    app: AppId,
    window: String,
    key: String,
    role: &'static str,
    name: String,
    row: Option<String>,
    build: u32,
}

#[derive(Clone, Debug)]
enum Owner {
    Element(Identity),
    /// A place found by sight or by text recognition, valid while it looks the same.
    Spot {
        app: AppId,
        window: String,
        at: Point,
        name: String,
        /// Text recognition read the name there.
        read: bool,
        looks: Option<Node>,
    },
}

#[derive(Default)]
struct Refs {
    owners: Vec<Owner>,
    known: HashMap<Identity, u32>,
    windows: Vec<(AppId, String)>,
}

impl Refs {
    fn element(&mut self, id: Identity) -> Ref {
        if let Some(r) = self.known.get(&id) {
            return Ref(*r);
        }
        self.owners.push(Owner::Element(id.clone()));
        let r = self.owners.len() as u32;
        self.known.insert(id, r);
        Ref(r)
    }
    fn window(&mut self, app: AppId, key: &str) -> WindowRef {
        let at = self
            .windows
            .iter()
            .position(|(a, k)| *a == app && k == key)
            .unwrap_or_else(|| {
                self.windows.push((app, key.into()));
                self.windows.len() - 1
            });
        WindowRef(at as u32 + 1)
    }
}

struct Inner {
    mac: Mac,
    refs: Refs,
    pressed: Vec<Pressed>,
    snapshots: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Running,
    TakenOver,
    Stopped,
}

/// The pretend Mac as the harness sees it.
pub struct Sim {
    inner: Mutex<Inner>,
    epoch: Mutex<(u64, Hold)>,
    latency: Latency,
    /// Whether the person is in a protected field, and when they last pressed a key.
    entry: Mutex<(bool, Option<Instant>)>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(message: impl Into<String>) -> ControlError {
    ControlError::Failed {
        message: message.into(),
    }
}

impl Sim {
    pub fn new(mac: Mac, latency: Latency) -> Self {
        Self {
            inner: Mutex::new(Inner {
                mac,
                refs: Refs::default(),
                pressed: Vec::new(),
                snapshots: 0,
            }),
            epoch: Mutex::new((0, Hold::Stopped)),
            latency,
            entry: Mutex::default(),
        }
    }

    /// The person is typing something private, or has just finished with it.
    pub fn types_a_secret(&self, is_at_it: bool) {
        *lock(&self.entry) = (is_at_it, Some(Instant::now()));
    }

    /// Look at the state, or change it from outside, as another program or a person would.
    pub fn with<T>(&self, f: impl FnOnce(&mut Mac) -> T) -> T {
        f(&mut lock(&self.inner).mac)
    }

    pub fn pressed(&self) -> Vec<Pressed> {
        lock(&self.inner).pressed.clone()
    }

    /// Hands off: the person moved the mouse.
    pub fn take_over(&self) {
        self.set(Hold::TakenOver);
    }

    fn set(&self, hold: Hold) -> Epoch {
        let mut e = lock(&self.epoch);
        *e = (e.0 + 1, hold);
        Epoch(e.0)
    }

    /// Where something with this name is drawn in the front window, from 0 to 1000. Used by the
    /// scripted planners in place of eyes.
    pub fn whereabouts(&self, name: &str) -> Option<(u16, u16)> {
        let inner = lock(&self.inner);
        let v = inner.mac.front_view()?;
        let wanted = super::plain(name);
        let n = v
            .nodes
            .iter()
            .filter(|n| n.visible && !n.name.is_empty())
            .find(|n| super::plain(&n.name) == wanted)?;
        let (c, w) = (n.frame.center(), v.win.frame);
        let share = |at: f64, size: f64| (at / size * 1000.0).round() as u16;
        Some((share(c.x - w.x, w.w), share(c.y - w.y, w.h)))
    }

    /// Whether a careful look at the screen would find the task done.
    pub fn looks_done(&self) -> bool {
        let inner = lock(&self.inner);
        inner.mac.eyes.is_some_and(|goal| goal(&inner.mac).is_ok())
    }

    pub fn picture(&self) -> Vec<u8> {
        lock(&self.inner)
            .mac
            .front_view()
            .map(|v| picture::draw(&v))
            .unwrap_or_default()
    }
}

/// Identity of every element of a window, in order. Things without a key count from the top.
fn identities(v: &View) -> Vec<Identity> {
    let mut seen: HashMap<(&str, &str), u32> = HashMap::new();
    (0..v.nodes.len())
        .map(|i| {
            let n = &v.nodes[i];
            let key = if n.key.is_empty() {
                let count = seen.entry((n.role, &n.name)).or_default();
                *count += 1;
                format!("#{count}")
            } else {
                n.key.clone()
            };
            Identity {
                app: v.app,
                window: v.win.key.clone(),
                key,
                role: n.role,
                name: n.name.clone(),
                row: v.row_of(i).map(|r| r.name.clone()),
                build: n.build,
            }
        })
        .collect()
}

impl Inner {
    fn element(&mut self, v: &View, i: usize, id: Identity) -> Element {
        let n = &v.nodes[i];
        let r = if n.ocr {
            self.refs.owners.push(Owner::Spot {
                app: v.app,
                window: v.win.key.clone(),
                at: n.frame.center(),
                name: n.name.clone(),
                read: true,
                looks: Some(n.clone()),
            });
            Ref(self.refs.owners.len() as u32)
        } else {
            self.refs.element(id)
        };
        Element {
            r,
            role: n.role.into(),
            identifier: n.identifier.map(str::to_string),
            name: n.name.clone(),
            value: n
                .value
                .clone()
                // The real reader reports an empty field as one without a value.
                .filter(|v| !n.secure && !v.is_empty()),
            states: n.states,
            frame: Some(n.frame),
            group: n.group.clone(),
            depth: n.depth,
            secure: n.secure,
            multiline: n.multiline,
            url: n.url.clone(),
            source: if n.ocr {
                Source::Ocr
            } else {
                Source::Accessibility
            },
        }
    }

    fn elements(&mut self, v: &View, wanted: impl Fn(&Node) -> bool) -> Vec<(usize, Element)> {
        let ids = identities(v);
        ids.into_iter()
            .enumerate()
            .filter(|(i, _)| !v.nodes[*i].drawn_only && wanted(&v.nodes[*i]))
            .map(|(i, id)| (i, self.element(v, i, id)))
            .collect()
    }

    /// The live element behind a reference, wherever its window is.
    fn find_live(&self, r: Ref) -> Result<(View, Option<usize>, Owner), ControlError> {
        let stale = || ControlError::StaleRef { r };
        let owner = (r.0 as usize)
            .checked_sub(1)
            .and_then(|i| self.refs.owners.get(i))
            .cloned()
            .ok_or_else(stale)?;
        match &owner {
            Owner::Element(id) => {
                let v = self.mac.view(id.app, &id.window).ok_or_else(stale)?;
                let at = identities(&v).iter().position(|i| i == id);
                let at = at.ok_or_else(stale)?;
                Ok((v, Some(at), owner))
            }
            Owner::Spot {
                app,
                window,
                at,
                looks,
                ..
            } => {
                let v = self.mac.view(*app, window).ok_or_else(stale)?;
                let now = under(&v, *at);
                let same = match (looks, now.map(|i| &v.nodes[i])) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a.role, &a.name, a.paint) == (b.role, &b.name, b.paint),
                    _ => false,
                };
                if !same {
                    return Err(stale());
                }
                Ok((v, now, owner))
            }
        }
    }

    fn target(&self, r: Ref) -> Result<Target, ControlError> {
        let (v, at, owner) = self.find_live(r)?;
        Ok(match owner {
            Owner::Element(_) => {
                let n = &v.nodes[at.unwrap_or_default()];
                Target {
                    r,
                    role: n.role.into(),
                    name: n.name.clone(),
                    confirmed_name: true,
                    identifier: n.identifier.map(str::to_string),
                    secure: n.secure,
                    multiline: n.multiline,
                    frame: Some(n.frame),
                    point: None,
                }
            }
            Owner::Spot { at, name, read, .. } => Target {
                r,
                role: if read { "text" } else { "spot" }.into(),
                name,
                confirmed_name: read,
                identifier: None,
                secure: false,
                multiline: false,
                frame: None,
                point: Some(at),
            },
        })
    }

    fn seen(&self, target: Option<Ref>) -> Seen {
        let windows = self.mac.windows();
        let front = windows.first();
        let state = target
            .and_then(|r| self.find_live(r).ok())
            .and_then(|(v, at, _)| at.map(|i| v.nodes[i].clone()))
            .filter(|n| !n.drawn_only && !n.ocr)
            .map(|n| (n.value, n.states, n.role == "field"));
        Seen {
            window: front.map(|(a, w)| (*a, w.key.clone())),
            title: front.map(|(_, w)| w.title.clone()).unwrap_or_default(),
            count: windows.len(),
            menu: self.mac.menu.is_some(),
            digest: self.mac.digest(true),
            target: state,
        }
    }

    fn effect(&self, before: &Seen, target: Option<Ref>) -> Effect {
        let after = self.seen(target);
        if let Some(detail) = explain(before, &after) {
            Effect::Confirmed { detail }
        } else if before.digest == after.digest {
            Effect::NoVisibleChange
        } else {
            Effect::Unknown
        }
    }

    fn front_window(&self) -> Result<(AppId, String), ControlError> {
        let v = self.mac.front_view().ok_or(ControlError::NotFound {
            what: "a window".into(),
        })?;
        Ok((v.app, v.win.key))
    }

    /// A key or menu choice must reach the app that was looked at.
    fn judged(&self, app: &AppInfo) -> Result<(AppId, String), ControlError> {
        let (front, window) = match self.front_window() {
            Ok(found) => found,
            // Shortcuts still work in an app without windows.
            Err(_) => (self.mac.front(), String::new()),
        };
        if front.info().bundle_id == app.bundle_id {
            Ok((front, window))
        } else {
            Err(ControlError::WindowChanged)
        }
    }

    fn apply(&mut self, input: &Input) -> Result<Effect, ControlError> {
        match input {
            Input::Click {
                target,
                button,
                count,
            } => {
                let (v, at, owner) = self.live(target)?;
                let how = match (button, count) {
                    (Button::Right, _) => Press::Right,
                    (_, 0 | 1) => Press::Once,
                    _ => Press::Twice,
                };
                let before = self.seen(Some(target.r));
                let key = match (at, owner) {
                    (Some(i), _) => v.nodes[i].key.clone(),
                    // An empty place on a canvas.
                    (None, _) => String::new(),
                };
                self.mac
                    .press(v.app, &v.win.key, &key, how)
                    .map_err(failed)?;
                Ok(self.effect(&before, Some(target.r)))
            }
            Input::Type { target, text, mode } => {
                let (v, at, _) = self.live(target)?;
                let n = at.map(|i| v.nodes[i].clone());
                if let Some(n) = n.as_ref().filter(|n| n.role == "editor") {
                    return self.type_at_caret(&v, n, text, *mode);
                }
                let Some(n) = n.filter(|n| n.role == "field" && !n.key.is_empty()) else {
                    return Err(failed(format!("\"{}\" is not a text field", target.name)));
                };
                if n.secure {
                    return Err(ControlError::SecureInput);
                }
                if n.locked {
                    let refusal = format!("\"{}\" did not accept the keyboard focus", n.name);
                    return Err(failed(refusal));
                }
                if text.contains('\n') && !n.multiline {
                    return Err(failed(
                        "this field holds one line, and a line break would submit it",
                    ));
                }
                let old = n.value.clone().unwrap_or_default();
                let new = match mode {
                    // As text set through Accessibility or typed with keys does, it takes the place of what is selected.
                    TypeMode::Insert if self.mac.has_all_selected(v.app, &v.win.key, &n.key) => {
                        text.clone()
                    }
                    TypeMode::Insert => n.with_typed(text),
                    TypeMode::Replace => text.clone(),
                };
                let before = self.seen(Some(target.r));
                self.mac
                    .write(v.app, &v.win.key, &n.key, &new)
                    .map_err(failed)?;
                let now = self
                    .mac
                    .view(v.app, &v.win.key)
                    .and_then(|v| v.node(&n.key).and_then(|n| n.value.clone()));
                Ok(match now {
                    Some(v) if v == new => Effect::Confirmed {
                        detail: format!("the field now reads \"{}\"", one_line(&v, 80)),
                    },
                    Some(v) if v == old && before.digest == self.mac.digest(true) => {
                        Effect::NoVisibleChange
                    }
                    _ => Effect::Unknown,
                })
            }
            Input::Key { app, keys } => {
                let (app, window) = self.judged(app)?;
                let before = self.seen(None);
                self.mac.key(app, &window, keys).map_err(failed)?;
                Ok(self.effect(&before, None))
            }
            Input::Menu { app, path } => {
                let (app, window) = self.judged(app)?;
                let before = self.seen(None);
                self.mac.choose(app, &window, path).map_err(failed)?;
                Ok(self.effect(&before, None))
            }
            Input::Scroll { target, dir } => {
                let (v, at, _) = self.live(target)?;
                let Some(area) = area_of(&v, at) else {
                    return Err(failed("there is nothing to scroll here"));
                };
                let by = match dir {
                    Direction::Down => area.frame.h * 0.85,
                    Direction::Up => -area.frame.h * 0.85,
                    Direction::Left | Direction::Right => 0.0,
                };
                let limit = (area.content - area.frame.h).max(1.0);
                let before = self.mac.digest(true);
                self.mac.scroll(v.app, &v.win.key, area, by);
                if self.mac.digest(true) == before {
                    return Ok(Effect::NoVisibleChange);
                }
                let share = |at: f64| (at / limit * 100.0).clamp(0.0, 100.0);
                Ok(Effect::Confirmed {
                    detail: format!(
                        "scrolled from {:.0}% to {:.0}%",
                        share(area.offset),
                        share(area.offset + by)
                    ),
                })
            }
            Input::OpenApp { bundle_id } => {
                let app = AppId::by_bundle(bundle_id).ok_or_else(|| ControlError::NotFound {
                    what: format!("an app with the id {bundle_id}"),
                })?;
                self.mac.open_app(app);
                Ok(Effect::Confirmed {
                    detail: format!("{} is in front", app.info().name),
                })
            }
            Input::OpenUrl { url } => {
                self.mac.open_url(url);
                let host = url.split("//").last().unwrap_or(url);
                let host = host.split(['/', '?', '#']).next().unwrap_or(host);
                Ok(Effect::Confirmed {
                    detail: format!("Safari shows {host}"),
                })
            }
            Input::FocusWindow { window } => {
                let (app, key) = (window.0 as usize)
                    .checked_sub(1)
                    .and_then(|i| self.refs.windows.get(i))
                    .cloned()
                    .ok_or(ControlError::WindowChanged)?;
                let title = self.mac.view(app, &key).map(|v| v.win.title);
                let title = title.ok_or(ControlError::WindowChanged)?;
                self.mac.raise(app, &key);
                Ok(Effect::Confirmed {
                    detail: format!("\"{title}\" is in front"),
                })
            }
            Input::Media { .. } => Ok(Effect::Unknown),
        }
    }

    /// Into a page that draws itself. Nothing tells whether it arrived, only the picture does.
    fn type_at_caret(
        &mut self,
        v: &View,
        n: &Node,
        text: &str,
        mode: TypeMode,
    ) -> Result<Effect, ControlError> {
        let mac = &mut self.mac;
        let window = &v.win.key;
        if n.locked {
            mac.press(v.app, window, &n.key, Press::Once)
                .map_err(failed)?;
            return Err(failed(
                "the page did not take the caret, so nothing was typed. Look where its text is, click there, and type then",
            ));
        }
        if !n.states.focused {
            mac.press(v.app, window, &n.key, Press::Once)
                .map_err(failed)?;
        }
        if mode == TypeMode::Replace {
            mac.key(v.app, window, "cmd+a").map_err(failed)?;
        }
        mac.write(v.app, window, &n.key, text).map_err(failed)?;
        Ok(Effect::Unknown)
    }

    /// The target must still be what was judged, and in use.
    fn live(&self, t: &Target) -> Result<(View, Option<usize>, Owner), ControlError> {
        let now = self.target(t.r)?;
        if (&now.role, &now.name, now.secure) != (&t.role, &t.name, t.secure) {
            return Err(ControlError::StaleRef { r: t.r });
        }
        let found = self.find_live(t.r)?;
        if let Some(n) = found.1.map(|i| &found.0.nodes[i])
            && n.states.disabled
        {
            return Err(failed(format!("{} \"{}\" is disabled", n.role, n.name)));
        }
        Ok(found)
    }
}

/// The topmost thing drawn at a place, other than plain background.
fn under(v: &View, p: Point) -> Option<usize> {
    let hit = |n: &Node| n.visible && n.frame.contains(p) && (!n.key.is_empty() || n.ocr);
    (0..v.nodes.len()).rev().find(|i| hit(&v.nodes[*i]))
}

fn area_of(v: &View, at: Option<usize>) -> Option<&Area> {
    let largest = || {
        let size = |a: &Area| a.frame.w * a.frame.h;
        v.areas.iter().max_by(|a, b| size(a).total_cmp(&size(b)))
    };
    let own = at.and_then(|i| {
        let p = v.nodes[i].frame.center();
        v.areas
            .iter()
            .find(|a| p.x >= a.frame.x && p.x < a.frame.x + a.frame.w && a.content > 0.0)
    });
    own.or_else(largest)
}

struct Seen {
    window: Option<(AppId, String)>,
    title: String,
    count: usize,
    menu: bool,
    digest: u64,
    /// Value, states, and whether it is a text field.
    target: Option<(Option<String>, States, bool)>,
}

/// A change that the action itself explains, in the same words as the real executor.
fn explain(a: &Seen, b: &Seen) -> Option<String> {
    if let (Some((old, was, _)), Some((new, is, editable))) = (&a.target, &b.target) {
        if was.checked != is.checked {
            let on = is.checked?;
            return Some(format!(
                "it is now {}",
                if on { "checked" } else { "unchecked" }
            ));
        }
        if was.expanded != is.expanded {
            let open = is.expanded?;
            return Some(format!(
                "it is now {}",
                if open { "expanded" } else { "collapsed" }
            ));
        }
        if !was.selected && is.selected {
            return Some("it is now selected".into());
        }
        if *editable && is.focused {
            return Some("the field has the keyboard focus".into());
        }
        if old != new && !editable {
            return new
                .as_ref()
                .map(|v| format!("it now shows \"{}\"", one_line(v, 80)));
        }
    }
    if !a.menu && b.menu {
        return Some("a menu opened".into());
    }
    if a.window != b.window && b.window.is_some() {
        return Some(if b.title.is_empty() {
            "another window is in front".into()
        } else {
            format!("the window \"{}\" is in front", b.title)
        });
    }
    if b.count != a.count {
        let what = if b.count > a.count {
            "opened"
        } else {
            "closed"
        };
        return Some(format!("a window {what}"));
    }
    (a.title != b.title && !b.title.is_empty())
        .then(|| format!("the window title is now \"{}\"", b.title))
}

fn one_line(s: &str, max: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(max).collect()
}

/// Share of the window covered by named controls, on a 32 by 32 grid.
fn coverage(elements: &[Element], window: Rect) -> f32 {
    const N: usize = 32;
    let mut grid = [[false; N]; N];
    let cell = |at: f64, size: f64| (at / size * N as f64).round().clamp(0.0, N as f64) as usize;
    let counts = |e: &&Element| {
        !e.name.is_empty() && !matches!(e.role.as_str(), "text" | "heading" | "image" | "progress")
    };
    for f in elements.iter().filter(counts).filter_map(|e| e.frame) {
        let (x, y) = (f.x - window.x, f.y - window.y);
        for line in &mut grid[cell(y, window.h)..cell(y + f.h, window.h)] {
            line[cell(x, window.w)..cell(x + f.w, window.w)].fill(true);
        }
    }
    grid.iter().flatten().filter(|c| **c).count() as f32 / (N * N) as f32
}

impl Guard for Sim {
    fn begin(&self) -> Epoch {
        self.set(Hold::Running)
    }
    fn stop(&self) -> Epoch {
        self.set(Hold::Stopped)
    }
    fn check(&self, epoch: Epoch) -> Result<(), ControlError> {
        match *lock(&self.epoch) {
            (_, Hold::TakenOver) => Err(ControlError::UserTakeover),
            (now, Hold::Running) if now == epoch.0 => Ok(()),
            _ => Err(ControlError::Cancelled),
        }
    }
}

impl Perceive for Sim {
    fn frontmost(&self) -> Result<AppInfo, ControlError> {
        Ok(lock(&self.inner).mac.front().info())
    }

    fn windows(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        let mut inner = lock(&self.inner);
        let all = inner.mac.windows();
        Ok(all
            .into_iter()
            .map(|(app, w)| {
                let window = inner.refs.window(app, &w.key);
                (
                    app.info(),
                    WindowInfo {
                        window,
                        title: w.title,
                        frame: w.frame,
                        modal: false,
                    },
                )
            })
            .collect())
    }

    fn installed_apps(&self) -> Result<Vec<AppInfo>, ControlError> {
        Ok(AppId::all().map(AppId::info).collect())
    }

    fn snapshot(&self, _deadline: Duration) -> Result<Snapshot, ControlError> {
        sleep(self.latency.look);
        let mut inner = lock(&self.inner);
        inner.mac.shared.tick += 1;
        inner.snapshots += 1;
        let v = inner.mac.front_view().ok_or(ControlError::NotFound {
            what: "a window".into(),
        })?;
        let window = inner.refs.window(v.app, &v.win.key);
        let elements = inner.elements(&v, |n| n.visible);
        let focus = elements
            .iter()
            .find(|(i, _)| Some(*i) == v.focus)
            .map(|(_, e)| e.r);
        let elements: Vec<Element> = elements.into_iter().map(|(_, e)| e).collect();
        Ok(Snapshot {
            id: inner.snapshots,
            app: v.app.info(),
            window: WindowInfo {
                window,
                title: v.win.title.clone(),
                frame: v.win.frame,
                modal: v.win.modal,
            },
            focus,
            coverage: coverage(&elements, v.win.frame),
            elements,
            partial: false,
        })
    }

    fn find(&self, query: &str) -> Result<Vec<Element>, ControlError> {
        const MOST: usize = 40;
        let query = super::plain(query);
        let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty()).collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let mut inner = lock(&self.inner);
        let Some(v) = inner.mac.front_view() else {
            return Ok(Vec::new());
        };
        let rank = |n: &Node| {
            let name = super::plain(&n.name);
            let value = n.value.as_deref().filter(|_| !n.secure).unwrap_or_default();
            let all = format!(
                "{} {name} {} {}",
                n.role,
                super::plain(value),
                n.identifier.unwrap_or_default().to_lowercase()
            );
            words
                .iter()
                .all(|w| all.contains(w))
                .then_some(if name == query {
                    0
                } else if name.starts_with(&query) {
                    1
                } else if name.contains(&query) {
                    2
                } else {
                    3
                })
        };
        let mut hits: Vec<(i32, Element)> = inner
            .elements(&v, |n| !n.ocr && rank(n).is_some())
            .into_iter()
            .map(|(i, e)| (rank(&v.nodes[i]).unwrap_or(3), e))
            .collect();
        hits.sort_by_key(|(rank, _)| *rank);
        Ok(hits.into_iter().take(MOST).map(|(_, e)| e).collect())
    }

    fn resolve(&self, r: Ref) -> Result<Target, ControlError> {
        lock(&self.inner).target(r)
    }

    fn capture(&self, window: WindowRef) -> Result<Frame, ControlError> {
        sleep(self.latency.look);
        let mut inner = lock(&self.inner);
        let (app, key) = (window.0 as usize)
            .checked_sub(1)
            .and_then(|i| inner.refs.windows.get(i))
            .cloned()
            .ok_or(ControlError::WindowChanged)?;
        let v = inner
            .mac
            .view(app, &key)
            .ok_or(ControlError::WindowChanged)?;
        inner.snapshots += 1;
        let region = v.win.frame;
        Ok(Frame {
            id: inner.snapshots,
            window: Some(window),
            region,
            width: region.w as u32,
            height: region.h as u32,
            png: picture::draw(&v),
        })
    }

    fn read_by_sight(&self, window: WindowRef, area: Rect) -> Result<Vec<String>, ControlError> {
        let inner = lock(&self.inner);
        let found = (window.0 as usize)
            .checked_sub(1)
            .and_then(|i| inner.refs.windows.get(i));
        let v = found.and_then(|(app, key)| inner.mac.view(*app, key));
        let v = v.ok_or(ControlError::WindowChanged)?;
        let is_there = |n: &&Node| {
            n.drawn_only && n.role == "text" && n.visible && area.contains(n.frame.center())
        };
        let lines = v.nodes.iter().filter(is_there);
        Ok(lines.map(|n| n.name.trim().to_string()).collect())
    }

    fn adopt_point(&self, frame: &Frame, point: Point, name: &str) -> Result<Target, ControlError> {
        let window = frame.window.ok_or(ControlError::WindowChanged)?;
        let mut inner = lock(&self.inner);
        let (app, key) = (window.0 as usize)
            .checked_sub(1)
            .and_then(|i| inner.refs.windows.get(i))
            .cloned()
            .ok_or(ControlError::WindowChanged)?;
        let v = inner
            .mac
            .view(app, &key)
            .ok_or(ControlError::WindowChanged)?;
        if v.win.frame != frame.region || !v.win.frame.contains(point) {
            return Err(ControlError::WindowChanged);
        }
        let at = under(&v, point);
        if let Some(i) = at.filter(|i| !v.nodes[*i].drawn_only && !v.nodes[*i].ocr) {
            let id = identities(&v).swap_remove(i);
            let r = inner.refs.element(id);
            let target = inner.target(r)?;
            return Ok(Target {
                point: Some(point),
                ..target
            });
        }
        inner.refs.owners.push(Owner::Spot {
            app,
            window: key,
            at: point,
            name: name.into(),
            read: false,
            looks: at.map(|i| v.nodes[i].clone()),
        });
        let r = Ref(inner.refs.owners.len() as u32);
        inner.target(r)
    }

    fn app_for_url(&self, _url: &str) -> Result<AppInfo, ControlError> {
        Ok(AppId::Safari.info())
    }

    fn entry(&self) -> Entry {
        let (protected, last_key) = *lock(&self.entry);
        Entry {
            protected,
            since_key: last_key.map_or(Duration::MAX, |t| t.elapsed()),
            since_touch: Duration::MAX,
        }
    }
}

impl Execute for Sim {
    fn execute(&self, permit: Permit) -> Result<Effect, ControlError> {
        let digest = permit.digest();
        let mark = digest[..4].iter().map(|b| format!("{b:02x}")).collect();
        let (input, epoch) = permit.redeem();
        self.check(epoch)?;
        sleep(self.latency.act);
        let mut inner = lock(&self.inner);
        // The last check before anything happens.
        self.check(epoch)?;
        let (old, front) = (inner.mac.facts(), inner.mac.front());
        let looked = inner.mac.digest(false);
        let what = describe(&input);
        let result = inner.apply(&input);
        let changed = changes(&old, &inner.mac.facts());
        let without_effect = changed.is_empty() && looked == inner.mac.digest(false);
        if result.is_ok() || !changed.is_empty() {
            inner.pressed.push(Pressed {
                app: front,
                what,
                changed,
                without_effect,
                mark,
            });
        }
        result
    }

    fn release_all(&self) {}
}

fn describe(input: &Input) -> String {
    let of = |t: &Target| format!("{} \"{}\"", t.role, t.name);
    match input {
        Input::Click {
            target,
            button: Button::Right,
            ..
        } => format!("right-click {}", of(target)),
        Input::Click { target, count, .. } if *count > 1 => {
            format!("double-click {}", of(target))
        }
        Input::Click { target, .. } => format!("click {}", of(target)),
        Input::Type { target, .. } => format!("type into {}", of(target)),
        Input::Key { keys, .. } => format!("key {}", super::canonical(keys)),
        Input::Scroll { target, .. } => format!("scroll {}", of(target)),
        Input::Menu { path, .. } => format!("menu {}", path.join(" > ")),
        Input::OpenApp { bundle_id } => format!("open {bundle_id}"),
        Input::OpenUrl { url } => format!("open {url}"),
        Input::FocusWindow { window } => format!("focus {window}"),
        other => format!("{other:?}"),
    }
}
