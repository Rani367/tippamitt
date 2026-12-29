//! Hands out element references and remembers who can answer for each one.

use crate::{lock, pixels::Patch, process::ProcessId};
use contract::{AppInfo, Point, Rect, Ref, WindowRef};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

/// How to tell that a place found by sight still shows the same thing.
#[derive(Clone, Debug)]
pub(crate) enum Proof {
    Text(String),
    Looks(Box<Patch>),
}

/// Something visible that Accessibility does not describe.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub app: AppInfo,
    pub window: WindowRef,
    /// Where the window was. If it moves, the spot is stale.
    pub window_frame: Rect,
    pub at: Point,
    pub frame: Option<Rect>,
    pub role: &'static str,
    pub name: String,
    pub proof: Proof,
}

#[derive(Clone, Debug)]
pub(crate) enum Owner {
    /// The worker of this process holds the element.
    App(AppInfo, ProcessId),
    Spot(Arc<Spot>),
}

/// Old references are forgotten, and then stale, long before this costs real memory.
const MAX_REFS: usize = 50_000;

#[derive(Debug, Default)]
pub(crate) struct Refs {
    last: AtomicU32,
    owners: Mutex<BTreeMap<Ref, Owner>>,
}

impl Refs {
    pub fn add(&self, owner: Owner) -> Ref {
        let r = Ref(self.last.fetch_add(1, Relaxed) + 1);
        let mut owners = lock(&self.owners);
        owners.insert(r, owner);
        while owners.len() > MAX_REFS {
            owners.pop_first();
        }
        r
    }

    pub fn owner(&self, r: Ref) -> Option<Owner> {
        lock(&self.owners).get(&r).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_are_never_reused_and_old_ones_expire() {
        let refs = Refs::default();
        let owner = || {
            Owner::App(
                AppInfo {
                    bundle_id: String::new(),
                    name: String::new(),
                    pid: 1,
                },
                ProcessId::of(std::process::id() as i32).unwrap(),
            )
        };
        let first = refs.add(owner());
        for _ in 0..MAX_REFS {
            refs.add(owner());
        }
        assert!(refs.owner(first).is_none());
        let last = refs.add(owner());
        assert_eq!(last, Ref(MAX_REFS as u32 + 2));
        assert!(refs.owner(last).is_some());
    }
}
