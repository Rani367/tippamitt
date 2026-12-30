//! Builders for synthetic windows. Nothing here reads a real screen.
#![allow(dead_code)] // Each test file uses a different part.

use contract::*;
use policy::{AppRule, Context, Gate, Verdict};

pub fn app(bundle_id: &str, name: &str) -> AppInfo {
    AppInfo {
        bundle_id: bundle_id.into(),
        name: name.into(),
        pid: 4_000_000,
    }
}
pub fn mail() -> AppInfo {
    app("com.apple.mail", "Mail")
}
pub fn safari() -> AppInfo {
    app("com.apple.Safari", "Safari")
}
pub fn slack() -> AppInfo {
    app("com.tinyspeck.slackmacgap", "Slack")
}
pub fn finder() -> AppInfo {
    app("com.apple.finder", "Finder")
}
pub fn terminal() -> AppInfo {
    app("com.apple.Terminal", "Terminal")
}
pub fn notes() -> AppInfo {
    app("com.apple.Notes", "Notes")
}
pub fn settings() -> AppInfo {
    app("com.apple.systempreferences", "System Settings")
}

pub fn el(r: u32, role: &str, name: &str) -> Element {
    Element {
        r: Ref(r),
        role: role.into(),
        identifier: None,
        name: name.into(),
        value: None,
        states: States::default(),
        frame: None,
        group: None,
        depth: 1,
        secure: false,
        multiline: false,
        url: None,
        source: Source::Accessibility,
    }
}
pub fn valued(r: u32, role: &str, name: &str, value: &str) -> Element {
    Element {
        value: Some(value.into()),
        ..el(r, role, name)
    }
}

pub fn window(app: &AppInfo, title: &str, elements: Vec<Element>) -> Snapshot {
    Snapshot {
        id: 1,
        app: app.clone(),
        window: WindowInfo {
            window: WindowRef(1),
            title: title.into(),
            frame: Rect {
                x: 0.0,
                y: 0.0,
                w: 900.0,
                h: 700.0,
            },
            modal: false,
        },
        focus: elements.iter().find(|e| e.states.focused).map(|e| e.r),
        elements,
        partial: false,
        coverage: 0.8,
    }
}
pub fn dialog(app: &AppInfo, title: &str, elements: Vec<Element>) -> Snapshot {
    let mut s = window(app, title, elements);
    s.window.modal = true;
    s
}
pub fn focused(mut s: Snapshot, r: u32) -> Snapshot {
    s.focus = Some(Ref(r));
    s
}

pub fn target(e: &Element) -> Target {
    Target {
        r: e.r,
        role: e.role.clone(),
        name: e.name.clone(),
        identifier: e.identifier.clone(),
        confirmed_name: true,
        secure: e.secure,
        multiline: e.multiline,
        frame: e.frame,
        point: None,
    }
}
pub fn click(e: &Element) -> Input {
    Input::Click {
        target: target(e),
        button: Button::Left,
        count: 1,
    }
}
pub fn typed(e: &Element, text: &str) -> Input {
    Input::Type {
        target: target(e),
        text: text.into(),
        mode: TypeMode::Insert,
    }
}
/// For the app in front, which [`judge`] fills in.
pub fn key(k: &str) -> Input {
    Input::Key {
        app: app("", ""),
        keys: k.into(),
    }
}
pub fn menu(path: &[&str]) -> Input {
    Input::Menu {
        app: app("", ""),
        path: path.iter().map(|p| p.to_string()).collect(),
    }
}
/// A shortcut or menu choice for the app that this window belongs to.
pub fn aimed(mut input: Input, s: &Snapshot) -> Input {
    if let Input::Key { app, .. } | Input::Menu { app, .. } = &mut input {
        *app = s.app.clone();
    }
    input
}
pub fn link(r: u32, name: &str, url: &str) -> Element {
    Element {
        url: Some(url.into()),
        ..el(r, "link", name)
    }
}

pub fn gate(words: &str) -> Gate {
    let mut g = Gate::default();
    g.begin_task(words, Epoch(1));
    g
}

/// Judge in an app the person always allows, so that only the action itself is tested.
pub fn judge(g: &mut Gate, s: &Snapshot, input: Input) -> Verdict {
    g.judge(
        aimed(input, s),
        &Context {
            app: &s.app,
            rule: AppRule::Allow,
            snapshot: s,
            receiver: None,
        },
        Epoch(1),
    )
}

/// What the person notices of a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// It just happens.
    Runs,
    /// They are told, and it happens.
    Tells,
    Asks,
    HandOff,
    Refuses,
    /// It does not run, because it has no place in the request.
    LeavesOut,
}
pub use Way::*;

pub fn way(v: &Verdict) -> Way {
    match v {
        Verdict::Allow(_) => Runs,
        Verdict::HeadsUp(_) => Tells,
        Verdict::Ask(_) => Asks,
        Verdict::HandOff { .. } => HandOff,
        Verdict::Refuse { .. } | Verdict::IsOut => Refuses,
        Verdict::Unfit(_) => LeavesOut,
    }
}

pub fn way_of(words: &str, s: &Snapshot, input: Input) -> Way {
    way(&judge(&mut gate(words), s, input))
}
