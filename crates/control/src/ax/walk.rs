//! Reads a tree breadth first, so that a deadline costs detail and not whole regions.

use super::{
    Fault,
    role::{self, Kind},
    tree::{Facts, Tree, Value},
};
use crate::coords;
use contract::Rect;
use std::{collections::VecDeque, time::Instant};

/// Where nodes come from: a live app, or a fixture in tests.
pub(crate) trait Source {
    type Handle: Clone;
    fn facts(&self, h: &Self::Handle) -> Result<Facts, Fault>;
    /// Never called for secure fields.
    fn value(&self, h: &Self::Handle, facts: &Facts) -> Option<Value>;
    /// Never called for closed menus, because reading those runs the app's menu-building code.
    fn children(
        &self,
        h: &Self::Handle,
        facts: &Facts,
        max: usize,
    ) -> Result<Vec<Self::Handle>, Fault>;
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub nodes: usize,
    pub depth: u16,
    pub children: usize,
    /// Do not descend into parts outside this rectangle.
    pub clip: Option<Rect>,
    pub deadline: Instant,
}

impl Limits {
    pub fn new(deadline: Instant, clip: Option<Rect>) -> Self {
        Self {
            nodes: 4000,
            depth: 90,
            children: 500,
            clip,
            deadline,
        }
    }
}

pub(crate) struct Walk<H> {
    pub tree: Tree,
    /// Parallel to `tree.nodes`.
    pub handles: Vec<H>,
    /// Something was left out: time, size or an app that stopped answering.
    pub partial: bool,
}

struct Pending<H> {
    parent: Option<usize>,
    handle: H,
    /// Inside a control everything is read, because its words are part of its identity.
    in_control: bool,
}

/// Read every root and what is below it. Fails only when not even the first root can be read.
pub(crate) fn walk<S: Source>(
    source: &S,
    roots: Vec<S::Handle>,
    limits: Limits,
) -> Result<Walk<S::Handle>, Fault> {
    let mut out = Walk {
        tree: Tree::default(),
        handles: vec![],
        partial: false,
    };
    let mut queue: VecDeque<_> = roots
        .into_iter()
        .map(|handle| Pending {
            parent: None,
            handle,
            in_control: false,
        })
        .collect();
    while let Some(next) = queue.pop_front() {
        // The first one is read even when the time is up, so that there is always something to go by.
        let is_late = !out.handles.is_empty() && Instant::now() >= limits.deadline;
        if is_late || out.handles.len() >= limits.nodes {
            out.partial = true;
            break;
        }
        let facts = match source.facts(&next.handle) {
            Ok(facts) => facts,
            Err(fault) if out.handles.is_empty() => return Err(fault),
            Err(Fault::Denied | Fault::NoAnswer) => {
                // Asking a hung app for the next node would only wait again.
                out.partial = true;
                break;
            }
            Err(_) => continue,
        };
        let (name, kind) = facts.kind();
        if kind == Kind::Skip {
            continue;
        }
        let value = (role::has_value(name) && !facts.is_secure())
            .then(|| source.value(&next.handle, &facts))
            .flatten();
        let descend = has_readable_children(name, &facts, &out.tree, next.parent)
            && (next.in_control || is_in_view(&facts, limits.clip));
        let index = out.tree.push(next.parent, facts, value);
        out.handles.push(next.handle.clone());
        if !descend {
            continue;
        }
        if out.tree.nodes[index].depth >= limits.depth {
            out.partial = true;
            continue;
        }
        match source.children(&next.handle, &out.tree.nodes[index].facts, limits.children) {
            Ok(children) => {
                out.partial |= children.len() >= limits.children;
                let in_control = next.in_control || kind == Kind::Control;
                queue.extend(children.into_iter().map(|handle| Pending {
                    parent: Some(index),
                    handle,
                    in_control,
                }));
            }
            Err(Fault::Denied | Fault::NoAnswer) => {
                out.partial = true;
                break;
            }
            Err(_) => {}
        }
    }
    Ok(out)
}

fn has_readable_children(name: &str, facts: &Facts, tree: &Tree, parent: Option<usize>) -> bool {
    match name {
        "text" | "field" | "slider" | "stepper" | "progress" => false,
        "popup" => facts.expanded == Some(true),
        // An open submenu belongs to the highlighted item of a menu that is itself open.
        "menuitem" => {
            facts.selected && parent.is_some_and(|p| tree.nodes[p].facts.role == "AXMenu")
        }
        _ => true,
    }
}

/// Containers without a usable frame are read, since their contents may well be visible.
fn is_in_view(facts: &Facts, clip: Option<Rect>) -> bool {
    match (facts.frame, clip) {
        (Some(frame), Some(clip)) if coords::area(frame) > 0.0 && facts.role != "AXMenu" => {
            coords::intersect(frame, clip).is_some()
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ax::tree::tests::{Fixture, fixture, tree};
    use std::{cell::RefCell, time::Duration};

    #[derive(Default)]
    struct Fake {
        values: RefCell<Vec<String>>,
        children: RefCell<Vec<String>>,
        /// Stop answering after this many nodes.
        hang_after: Option<usize>,
        reads: RefCell<usize>,
        delay: Duration,
    }

    impl Source for Fake {
        type Handle = Fixture;
        fn facts(&self, h: &Fixture) -> Result<Facts, Fault> {
            *self.reads.borrow_mut() += 1;
            std::thread::sleep(self.delay);
            if self.hang_after.is_some_and(|n| *self.reads.borrow() > n) {
                Err(Fault::NoAnswer)
            } else {
                Ok(h.facts.clone())
            }
        }
        fn value(&self, h: &Fixture, facts: &Facts) -> Option<Value> {
            self.values.borrow_mut().push(facts.identifier.clone());
            h.value.clone()
        }
        fn children(&self, h: &Fixture, facts: &Facts, max: usize) -> Result<Vec<Fixture>, Fault> {
            self.children.borrow_mut().push(facts.role.clone());
            Ok(h.children.iter().take(max).cloned().collect())
        }
    }

    fn soon() -> Limits {
        Limits::new(Instant::now() + Duration::from_secs(5), None)
    }

    #[test]
    fn secure_fields_are_never_asked_for_their_value() {
        let fake = Fake::default();
        let walk = walk(&fake, vec![fixture("web_form")], soon()).unwrap();
        assert!(!walk.partial);
        let asked = fake.values.borrow();
        assert!(asked.iter().any(|i| i == "email"));
        assert!(
            !asked.iter().any(|i| i == "pw" || i == "again"),
            "{asked:?}"
        );
        assert!(
            walk.tree
                .nodes
                .iter()
                .all(|n| !matches!(&n.value, Some(Value::Text(t)) if t == "hunter2"))
        );
    }

    #[test]
    fn closed_menus_are_never_opened_by_reading() {
        let fake = Fake::default();
        let mut window = fixture("open_menu");
        window.children[0].facts.expanded = Some(false);
        let closed = walk(&fake, vec![window], soon()).unwrap();
        assert_eq!(closed.tree.nodes.len(), 2);
        assert_eq!(*fake.children.borrow(), ["AXWindow"]);
    }

    #[test]
    fn a_full_walk_matches_the_whole_tree() {
        let source = fixture("mail");
        let walked = walk(&Fake::default(), vec![source.clone()], soon()).unwrap();
        let clip = source.facts.frame.unwrap();
        let strip = |items: Vec<super::super::tree::Item>| {
            items
                .into_iter()
                .map(|i| (i.role, i.name, i.group))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            strip(walked.tree.prune(clip)),
            strip(tree(&source).prune(clip))
        );
    }

    #[test]
    fn reading_one_element_again_gives_the_same_identity_as_the_full_read() {
        for name in ["mail", "web_form", "open_menu"] {
            let window = fixture(name);
            let clip = window.facts.frame;
            let full = walk(&Fake::default(), vec![window], Limits { clip, ..soon() }).unwrap();
            for index in 0..full.tree.nodes.len() {
                let anchor = full.tree.row(index).unwrap_or(index);
                let inside = |i: usize| i == anchor || full.tree.ancestors(i).any(|a| a == anchor);
                let position = (0..index).filter(|i| inside(*i)).count();
                let again =
                    walk(&Fake::default(), vec![full.handles[anchor].clone()], soon()).unwrap();
                assert_eq!(
                    again.tree.fingerprint(position),
                    full.tree.fingerprint(index),
                    "{name} {index}"
                );
            }
        }
    }

    #[test]
    fn a_hung_app_gives_a_partial_tree_and_is_not_asked_again() {
        let fake = Fake {
            hang_after: Some(4),
            ..Fake::default()
        };
        let walked = walk(&fake, vec![fixture("mail")], soon()).unwrap();
        assert!(walked.partial);
        assert_eq!((walked.tree.nodes.len(), *fake.reads.borrow()), (4, 5));
        let dead = Fake {
            hang_after: Some(0),
            ..Fake::default()
        };
        assert_eq!(
            walk(&dead, vec![fixture("mail")], soon()).err(),
            Some(Fault::NoAnswer)
        );
    }

    #[test]
    fn the_deadline_cuts_detail_and_not_regions() {
        let fake = Fake {
            delay: Duration::from_millis(5),
            ..Fake::default()
        };
        let started = Instant::now();
        let walked = walk(
            &fake,
            vec![fixture("mail")],
            Limits::new(started + Duration::from_millis(40), None),
        )
        .unwrap();
        assert!(walked.partial && started.elapsed() < Duration::from_millis(200));
        let roles: Vec<_> = walked
            .tree
            .nodes
            .iter()
            .map(|n| n.facts.role.as_str())
            .collect();
        assert!(
            roles.contains(&"AXToolbar") && roles.contains(&"AXSplitGroup"),
            "{roles:?}"
        );
    }

    #[test]
    fn a_walk_that_begins_too_late_still_reads_the_window_itself() {
        let window = fixture("mail");
        let menu = fixture("open_menu");
        let late = Limits::new(Instant::now(), None);
        let walked = walk(&Fake::default(), vec![window, menu], late).unwrap();
        assert!(walked.partial);
        let roles = walked.tree.nodes.iter().map(|n| n.facts.role.as_str());
        assert_eq!(roles.collect::<Vec<_>>(), ["AXWindow"]);
        assert_eq!(walked.handles.len(), 1);
    }

    #[test]
    fn parts_outside_the_window_are_not_walked_but_rows_are_read_whole() {
        let mut window = fixture("mail");
        window.children[1].children[2].facts.frame = Some(Rect {
            x: 5000.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        });
        let clip = window.facts.frame;
        // One column of the first mailbox row is scrolled out of view. It still counts for identity.
        window.children[1].children[0].children[0].children[0].children[0]
            .facts
            .frame = Some(Rect {
            x: 5000.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        });
        let walked = walk(&Fake::default(), vec![window], Limits { clip, ..soon() }).unwrap();
        let names: Vec<_> = walked
            .tree
            .prune(clip.unwrap())
            .into_iter()
            .map(|i| i.name)
            .collect();
        assert!(names.iter().any(|n| n == "Inbox 3"), "{names:?}");
        assert!(!names.iter().any(|n| n.starts_with("Dana")));
    }
}
