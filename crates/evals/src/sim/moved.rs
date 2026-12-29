//! The same Mac after an update: groups stand in another order, everything has another place, and the names that
//! developers give to controls are gone. For routines, which must not depend on any of that.

use super::Sim;
use contract::{
    AppInfo, ControlError, Element, Entry, Frame, Perceive, Point, Ref, Snapshot, Target, Tell,
    Watched, WindowInfo, WindowRef,
};
use std::{sync::Arc, time::Duration};

pub struct Moved(pub Arc<Sim>);

fn rearrange(mut s: Snapshot) -> Snapshot {
    let mut groups: Vec<Vec<Element>> = Vec::new();
    for mut e in std::mem::take(&mut s.elements) {
        e.identifier = None;
        if let Some(f) = &mut e.frame {
            (f.x, f.y) = (f.x * 0.8 + 137.0, f.y + 91.0);
        }
        match groups.last_mut() {
            Some(g) if g[0].group == e.group => g.push(e),
            _ => groups.push(vec![e]),
        }
    }
    s.elements = groups.into_iter().rev().flatten().collect();
    s
}

impl Perceive for Moved {
    fn snapshot(&self, deadline: Duration) -> Result<Snapshot, ControlError> {
        self.0.snapshot(deadline).map(rearrange)
    }
    fn snapshot_of(&self, window: WindowRef, deadline: Duration) -> Result<Snapshot, ControlError> {
        self.0.snapshot_of(window, deadline).map(rearrange)
    }

    fn frontmost(&self) -> Result<AppInfo, ControlError> {
        self.0.frontmost()
    }
    fn windows(&self) -> Result<Vec<(AppInfo, WindowInfo)>, ControlError> {
        self.0.windows()
    }
    fn installed_apps(&self) -> Result<Vec<AppInfo>, ControlError> {
        self.0.installed_apps()
    }
    fn other_names(&self) -> Vec<AppInfo> {
        self.0.other_names()
    }
    fn find(&self, query: &str) -> Result<Vec<Element>, ControlError> {
        self.0.find(query)
    }
    fn resolve(&self, r: Ref) -> Result<Target, ControlError> {
        self.0.resolve(r)
    }
    fn home_of(&self, r: Ref) -> Result<(AppInfo, WindowRef), ControlError> {
        self.0.home_of(r)
    }
    fn capture(&self, window: WindowRef) -> Result<Frame, ControlError> {
        self.0.capture(window)
    }
    fn adopt_point(&self, frame: &Frame, point: Point, name: &str) -> Result<Target, ControlError> {
        self.0.adopt_point(frame, point, name)
    }
    fn app_for_url(&self, url: &str) -> Result<AppInfo, ControlError> {
        self.0.app_for_url(url)
    }
    fn entry(&self) -> Entry {
        self.0.entry()
    }
    fn watch(&self, what: Watched, tell: Tell) -> Result<Box<dyn Send>, ControlError> {
        self.0.watch(what, tell)
    }
}
