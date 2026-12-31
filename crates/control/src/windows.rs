//! The window server's list, and session-unique references to windows.

use crate::{coords, process::ProcessId, text};
use contract::{ControlError, Point, Rect, WindowRef};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowName, kCGWindowNumber,
    kCGWindowOwnerPID,
};
use std::{collections::HashMap, sync::Mutex};

#[derive(Clone, Debug)]
pub(crate) struct Listed {
    pub id: u32,
    pub pid: i32,
    pub layer: i32,
    /// Empty without Screen Recording permission.
    pub title: String,
    pub frame: Rect,
    pub alpha: f64,
}

/// Every on-screen window, front to back. Needs no permission except for titles.
pub(crate) fn on_screen() -> Vec<Listed> {
    list(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        0,
    )
}

/// The same with windows that are minimised, hidden or on another desktop, in no particular order.
pub(crate) fn everywhere() -> Vec<Listed> {
    list(
        CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements,
        0,
    )
}

/// Only finds windows that are on the screen.
pub(crate) fn by_id(id: u32) -> Option<Listed> {
    list(CGWindowListOption::OptionIncludingWindow, id)
        .into_iter()
        .find(|w| w.id == id)
}

/// Whether there is such a window at all, also minimized, hidden or on another desktop.
pub(crate) fn exists(id: u32) -> bool {
    list(CGWindowListOption::OptionAll, 0)
        .iter()
        .any(|w| w.id == id)
}

fn list(option: CGWindowListOption, relative_to: u32) -> Vec<Listed> {
    let Some(windows) = CGWindowListCopyWindowInfo(option, relative_to) else {
        return vec![];
    };
    // SAFETY: the header documents this array as holding CFDictionary values with CFString keys.
    let windows =
        unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(windows) };
    windows.iter().filter_map(|w| read(&w)).collect()
}

fn read(window: &CFDictionary<CFString, CFType>) -> Option<Listed> {
    let number = |key: &CFString| window.get(key)?.downcast::<CFNumber>().ok()?.as_f64();
    let string = |key: &CFString| {
        window
            .get(key)
            .and_then(|v| v.downcast::<CFString>().ok())
            .map(|s| text::line(&s.to_string(), text::MAX_NAME))
    };
    // SAFETY: these are immutable `CFStringRef` constants exported by CoreGraphics.
    let (id, pid, layer, alpha, title, bounds) = unsafe {
        (
            kCGWindowNumber,
            kCGWindowOwnerPID,
            kCGWindowLayer,
            kCGWindowAlpha,
            kCGWindowName,
            kCGWindowBounds,
        )
    };
    let mut frame = CGRect::ZERO;
    let bounds = window.get(bounds)?.downcast::<CFDictionary>().ok()?;
    // SAFETY: `bounds` is a live dictionary and `frame` is a valid out pointer.
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut frame) } {
        return None;
    }
    Some(Listed {
        id: number(id)? as u32,
        pid: number(pid)? as i32,
        layer: number(layer)? as i32,
        title: string(title).unwrap_or_default(),
        frame: coords::from_cg(frame),
        alpha: number(alpha).unwrap_or(1.0),
    })
}

/// The layers that apps use for windows, panels, sheets and menus.
const APP_LAYERS: [i32; 4] = [0, 3, 8, 101];

/// Window that a click at `p` would reach. Ours are click-through. The Dock, Notification Centre
/// and similar keep large transparent windows on other layers, so only those of apps count.
/// [`is_under_other_layers`] tells whether they show something there.
pub(crate) fn top_at(windows: &[Listed], p: Point, own_pid: i32) -> Option<&Listed> {
    windows.iter().find(|w| {
        w.pid != own_pid && w.alpha > 0.0 && APP_LAYERS.contains(&w.layer) && w.frame.contains(p)
    })
}

/// Whether the Dock, a notification or the like would take a real click that is meant for `app`. Their windows are mostly
/// clear, so only `hit`, the process that has something at `p`, can tell. It is not asked where there is no such window.
pub(crate) fn is_under_other_layers(
    windows: &[Listed],
    p: Point,
    app: i32,
    own_pid: i32,
    hit: impl FnOnce() -> Option<i32>,
) -> bool {
    let others: Vec<i32> = windows
        .iter()
        .filter(|w| w.alpha > 0.0 && !APP_LAYERS.contains(&w.layer) && w.frame.contains(p))
        .map(|w| w.pid)
        .filter(|pid| ![app, own_pid].contains(pid))
        .collect();
    !others.is_empty() && hit().is_some_and(|pid| others.contains(&pid))
}

/// Owners of every window over `p`, on any layer, for spotting system prompts.
pub(crate) fn owners_at(windows: &[Listed], p: Point) -> impl Iterator<Item = i32> + '_ {
    windows
        .iter()
        .filter(move |w| w.frame.contains(p))
        .map(|w| w.pid)
}

/// What a [`WindowRef`] stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct WindowId {
    pub process: ProcessId,
    /// `None` when the window server id could not be found, so only the app is known.
    pub id: Option<u32>,
}

#[derive(Debug, Default)]
pub(crate) struct WindowTable(Mutex<Table>);

#[derive(Debug, Default)]
struct Table {
    refs: HashMap<WindowId, WindowRef>,
    ids: HashMap<WindowRef, WindowId>,
}

impl WindowTable {
    pub fn reference(&self, id: WindowId) -> WindowRef {
        let mut table = crate::lock(&self.0);
        if let Some(r) = table.refs.get(&id) {
            return *r;
        }
        let r = WindowRef(table.ids.len() as u32 + 1);
        table.refs.insert(id, r);
        table.ids.insert(r, id);
        r
    }

    /// The window behind a reference, if its process is still the same one.
    pub fn lookup(&self, r: WindowRef) -> Result<WindowId, ControlError> {
        let id = crate::lock(&self.0).ids.get(&r).copied();
        id.filter(|id| id.process.is_alive())
            .ok_or_else(|| ControlError::NotFound {
                what: format!("window {r}"),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32, pid: i32, layer: i32, alpha: f64) -> Listed {
        Listed {
            id,
            pid,
            layer,
            title: String::new(),
            frame: Rect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
            alpha,
        }
    }

    #[test]
    fn hit_test_skips_us_and_invisible_overlays_but_sees_prompts() {
        let windows = [
            window(1, 9, 101, 1.0),
            window(2, 5, 21, 1.0),
            window(3, 6, 0, 0.0),
            window(4, 7, 0, 1.0),
            window(5, 8, 0, 1.0),
        ];
        let p = Point { x: 50.0, y: 50.0 };
        assert_eq!(top_at(&windows, p, 9).map(|w| w.id), Some(4));
        assert!(top_at(&windows, Point { x: 100.0, y: 50.0 }, 9).is_none());
        assert!(
            owners_at(&windows, p).any(|pid| pid == 5),
            "prompts can sit on any layer"
        );
    }

    #[test]
    fn the_dock_and_banners_count_only_where_they_show_something() {
        let windows = [
            window(1, 5, 21, 1.0),
            window(2, 9, 102, 1.0),
            window(3, 7, 0, 1.0),
        ];
        let p = Point { x: 50.0, y: 50.0 };
        let is_under = |windows: &[Listed], hit| is_under_other_layers(windows, p, 7, 9, || hit);
        assert!(is_under(&windows, Some(5)), "a banner");
        assert!(!is_under(&windows, Some(7)), "the clear part of its window");
        assert!(!is_under(&windows, None), "no answer changes nothing");
        assert!(!is_under(&windows, Some(9)), "our own pointer");
        let nobody_is_asked = || panic!("there is no such window");
        assert!(!is_under_other_layers(
            &windows[1..],
            p,
            7,
            9,
            nobody_is_asked
        ));
    }

    #[test]
    fn window_refs_are_stable_and_die_with_the_process() {
        let table = WindowTable::default();
        let process = ProcessId::of(std::process::id() as i32).unwrap();
        let a = table.reference(WindowId {
            process,
            id: Some(1),
        });
        let b = table.reference(WindowId {
            process,
            id: Some(2),
        });
        assert_ne!(a, b);
        assert_eq!(
            table.reference(WindowId {
                process,
                id: Some(1)
            }),
            a
        );
        assert_eq!(table.lookup(b).unwrap().id, Some(2));
        assert!(table.lookup(WindowRef(99)).is_err());

        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let process = ProcessId::of(child.id() as i32).unwrap();
        let gone = table.reference(WindowId {
            process,
            id: Some(3),
        });
        assert!(table.lookup(gone).is_ok());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(table.lookup(gone).is_err());
    }

    #[test]
    fn the_window_server_list_parses() {
        // Counts and shapes only. Nothing from the person's screen is printed.
        let shown = on_screen();
        assert!(shown.iter().all(|w| w.id > 0 && w.pid > 0));
        assert!(everywhere().len() >= shown.len());
        assert!(!exists(u32::MAX));
    }
}
