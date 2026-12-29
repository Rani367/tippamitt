//! Small synthetic windows for unit tests.

use contract::{AppInfo, Element, Rect, Ref, Snapshot, Source, States, WindowInfo, WindowRef};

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

pub fn snapshot(app: &str, title: &str, elements: Vec<Element>) -> Snapshot {
    Snapshot {
        id: 1,
        app: AppInfo {
            bundle_id: format!("test.{app}"),
            name: app.into(),
            pid: 4_000_000,
        },
        window: WindowInfo {
            window: WindowRef(1),
            title: title.into(),
            frame: Rect::default(),
            modal: false,
        },
        focus: elements.iter().find(|e| e.states.focused).map(|e| e.r),
        elements,
        partial: false,
        coverage: 1.0,
    }
}
