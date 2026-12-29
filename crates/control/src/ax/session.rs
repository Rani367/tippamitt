//! What we know about one running app. Lives on that app's worker thread.

use super::{
    Fault,
    chromium::{self, WebAccess},
    element::{Element, Live},
    tree::{Fingerprint, Item, coverage},
    walk::{self, Limits, Walk},
};
use crate::{
    coords, process,
    process::ProcessId,
    refs::{Owner, Refs},
    text, windows,
    windows::{WindowId, WindowTable},
};
use contract::{AppInfo, ControlError, Point, Rect, Ref, Source, Target, WindowInfo, WindowRef};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};

/// An element that somebody has a reference to.
pub(crate) struct Entry {
    pub element: Element,
    key: usize,
    pub fingerprint: Fingerprint,
    pub window: WindowRef,
}

/// Elements remembered per app before the oldest are dropped.
const MAX_ENTRIES: usize = 8_000;

pub(crate) struct Session {
    pub app: AppInfo,
    pub root: Element,
    pub(super) process: ProcessId,
    pub(super) live: Live,
    refs: Arc<Refs>,
    pub(super) windows: Arc<WindowTable>,
    pub(crate) entries: BTreeMap<Ref, Entry>,
    by_key: HashMap<usize, Vec<Ref>>,
    pub(super) web: WebAccess,
    /// What the last look showed. Shortcuts and menu choices were judged against it.
    judged: Option<Stage>,
    /// Digest of the last complete look, for noticing that an action changed nothing.
    last_digest: Option<(Element, u64)>,
}

/// Where a key press would land.
#[derive(Clone, Debug, PartialEq)]
struct Stage {
    window: Element,
    /// A sheet covers the window, so that Return presses one of its buttons.
    sheet: bool,
    focus: Option<Element>,
}

impl Stage {
    fn is_still(&self, now: &Stage, focus_matters: bool) -> bool {
        self.window == now.window
            && self.sheet == now.sheet
            && (!focus_matters || self.focus == now.focus)
    }
}

/// The front window as read just now.
pub(crate) struct Look {
    pub window: WindowInfo,
    pub focus: Option<Ref>,
    pub elements: Vec<contract::Element>,
    pub partial: bool,
    pub coverage: f32,
}

/// An element that was read again and is still what its reference promised.
pub(crate) struct Resolved {
    pub element: Element,
    pub item: Item,
    pub window: WindowRef,
}

impl Resolved {
    pub fn target(&self, r: Ref) -> Target {
        let Item {
            role,
            name,
            identifier,
            secure,
            multiline,
            frame,
            ..
        } = &self.item;
        Target {
            r,
            role: (*role).into(),
            name: name.clone(),
            confirmed_name: true,
            identifier: identifier.clone(),
            secure: *secure,
            multiline: *multiline,
            frame: *frame,
            point: None,
        }
    }
}

impl Session {
    pub fn open(
        app: AppInfo,
        process: ProcessId,
        refs: Arc<Refs>,
        windows: Arc<WindowTable>,
    ) -> Self {
        let root = Element::app(app.pid);
        let executable = process::executable_path(app.pid);
        let mut web = WebAccess::new(chromium::is_chromium(
            &app.bundle_id,
            executable.as_deref().and_then(chromium::bundle_of),
        ));
        web.enable(&root);
        Self {
            app,
            root,
            process,
            live: Live::new(),
            refs,
            windows,
            entries: BTreeMap::new(),
            by_key: HashMap::new(),
            web,
            judged: None,
            last_digest: None,
        }
    }

    pub(super) fn fail(&self, fault: Fault) -> ControlError {
        fault.into_error(&self.app)
    }

    pub fn front_window(&self) -> Result<Element, ControlError> {
        for attribute in ["AXFocusedWindow", "AXMainWindow"] {
            match self.root.element(attribute) {
                Ok(window) => return Ok(window),
                Err(fault @ (Fault::Denied | Fault::NoAnswer)) => return Err(self.fail(fault)),
                Err(_) => {}
            }
        }
        let first = self
            .root
            .list("AXWindows", 1)
            .map_err(|f| self.fail(f))?
            .into_iter()
            .next();
        first.ok_or_else(|| ControlError::NotFound {
            what: format!("an open window in {}", self.app.name),
        })
    }

    pub fn window_ref(&self, window: &Element, frame: Rect) -> WindowRef {
        // Without the private call, a window at the same place in the same app is the one.
        let id = window.window_id().or_else(|| {
            windows::on_screen()
                .iter()
                .find(|w| w.pid == self.app.pid && coords::same_place(w.frame, frame))
                .map(|w| w.id)
        });
        self.windows.reference(WindowId {
            process: self.process,
            id,
        })
    }

    /// Window server id behind a reference, when there is one.
    pub fn window_id(&self, r: WindowRef) -> Result<Option<u32>, ControlError> {
        Ok(self.windows.lookup(r)?.id)
    }

    /// The accessibility element for a window server id.
    pub fn window_element(&self, id: u32) -> Option<Element> {
        self.root
            .list("AXWindows", 200)
            .ok()?
            .into_iter()
            .find(|w| w.window_id() == Some(id))
    }

    pub fn focused(&self) -> Option<Element> {
        self.root.element("AXFocusedUIElement").ok()
    }

    /// Fails unless the window in front, and with it the focus, is the one the last look showed.
    /// A dialog that opened since would receive a key that was meant for something harmless.
    pub fn still_as_judged(&self, focus_matters: bool) -> Result<(), ControlError> {
        const MAX_CHILDREN: usize = 500;
        let window = self.front_window()?;
        let sheet = window
            .list("AXChildren", MAX_CHILDREN)
            .map_err(|f| self.fail(f))?
            .iter()
            .any(|c| c.text("AXRole").as_deref() == Some("AXSheet"));
        let now = Stage {
            window,
            sheet,
            focus: self.focused(),
        };
        match &self.judged {
            Some(judged) if judged.is_still(&now, focus_matters) => Ok(()),
            _ => Err(ControlError::WindowChanged),
        }
    }

    /// The outermost menu around the focused item. Open menus are not part of any window.
    fn open_menu(&self) -> Option<Element> {
        let mut at = self.focused()?;
        let mut menu = None;
        while matches!(at.text("AXRole")?.as_str(), "AXMenu" | "AXMenuItem") {
            let parent = at.element("AXParent").ok();
            menu = Some(at);
            match parent {
                Some(p) => at = p,
                None => break,
            }
        }
        menu
    }

    fn read_front(
        &mut self,
        deadline: Instant,
        clipped: bool,
    ) -> Result<(Element, Rect, Walk<Element>), ControlError> {
        self.read(None, deadline, clipped)
    }

    /// The window in front together with an open menu, or one that is named by its window server id.
    pub(super) fn read(
        &mut self,
        only: Option<u32>,
        deadline: Instant,
        clipped: bool,
    ) -> Result<(Element, Rect, Walk<Element>), ControlError> {
        self.web.enable(&self.root);
        self.web.flush(&self.root);
        loop {
            let window = match only {
                Some(id) => self
                    .window_element(id)
                    .ok_or_else(|| ControlError::NotFound {
                        what: format!("that window of {}", self.app.name),
                    })?,
                None => self.front_window()?,
            };
            let frame = window.frame();
            let menu = if only.is_none() {
                self.open_menu()
            } else {
                None
            };
            let roots = std::iter::once(window.clone()).chain(menu).collect();
            let limits = Limits::new(deadline, frame.filter(|_| clipped));
            let mut walk = walk::walk(&self.live, roots, limits).map_err(|f| self.fail(f))?;
            let page = walk
                .tree
                .nodes
                .iter()
                .find(|n| n.facts.role == "AXWebArea" && !n.children.is_empty())
                .and_then(|n| n.facts.frame);
            self.web.saw_page(page);
            let pause = Duration::from_millis(100);
            if self.web.is_building() {
                walk.partial = true;
                if Instant::now() + 2 * pause < deadline {
                    std::thread::sleep(pause);
                    continue;
                }
            }
            return Ok((window, frame.unwrap_or_default(), walk));
        }
    }

    pub fn look(&mut self, deadline: Instant) -> Result<Look, ControlError> {
        let (window, frame, walk) = self.read_front(deadline, true)?;
        let focus = self.focused();
        self.judged = Some(Stage {
            window: window.clone(),
            sheet: has_sheet(&walk),
            focus: focus.clone(),
        });
        self.last_digest = (!walk.partial).then(|| (window.clone(), walk.tree.digest()));
        Ok(self.describe_all(&window, frame, &walk, focus.as_ref()))
    }

    /// Everything worth showing of a window that was read, with references.
    pub(super) fn describe_all(
        &mut self,
        window: &Element,
        frame: Rect,
        walk: &Walk<Element>,
        focused: Option<&Element>,
    ) -> Look {
        let window_ref = self.window_ref(window, frame);
        let items = walk.tree.prune(frame);
        let coverage = coverage(&items, frame);
        let facts = &walk.tree.nodes[0].facts;
        let modal = has_sheet(walk)
            || matches!(facts.subrole.as_str(), "AXDialog" | "AXSystemDialog")
            || window.flag("AXModal") == Some(true);
        let info = WindowInfo {
            window: window_ref,
            title: text::line(&facts.title, text::MAX_NAME),
            frame,
            modal,
        };
        let mut focus = None;
        let mut elements: Vec<contract::Element> = Vec::with_capacity(items.len());
        for item in items {
            let handle = &walk.handles[item.index];
            let r = self.reference(handle, walk.tree.fingerprint(item.index), window_ref);
            // An open pop-up menu can be reached both from its button and as a menu.
            if elements.iter().rev().take(200).any(|e| e.r == r) {
                continue;
            }
            if focused == Some(handle) {
                focus = Some(r);
            }
            elements.push(describe(r, item));
        }
        Look {
            window: info,
            focus,
            elements,
            partial: walk.partial,
            coverage,
        }
    }

    /// Search everything in the front window, including what is scrolled out of view.
    pub fn find(
        &mut self,
        query: &str,
        deadline: Instant,
    ) -> Result<Vec<contract::Element>, ControlError> {
        const MAX_HITS: usize = 20;
        let (window, frame, walk) = self.read_front(deadline, false)?;
        let window_ref = self.window_ref(&window, frame);
        let hits = walk.tree.search(query, MAX_HITS).into_iter();
        Ok(hits
            .map(|item| {
                describe(
                    self.reference(
                        &walk.handles[item.index],
                        walk.tree.fingerprint(item.index),
                        window_ref,
                    ),
                    item,
                )
            })
            .collect())
    }

    /// The same element with the same identity keeps its reference. Anything else gets a new one.
    pub(super) fn reference(
        &mut self,
        element: &Element,
        fingerprint: Fingerprint,
        window: WindowRef,
    ) -> Ref {
        let key = element.key();
        let known = self.by_key.get(&key).into_iter().flatten().rev().copied();
        for r in known {
            if self.entries.get(&r).is_some_and(|e| {
                e.element == *element && e.fingerprint == fingerprint && e.window == window
            }) {
                return r;
            }
        }
        let r = self.refs.add(Owner::App(self.app.clone(), self.process));
        self.entries.insert(
            r,
            Entry {
                element: element.clone(),
                key,
                fingerprint,
                window,
            },
        );
        self.by_key.entry(key).or_default().push(r);
        while self.entries.len() > MAX_ENTRIES
            && let Some((old, entry)) = self.entries.pop_first()
        {
            if let Some(refs) = self.by_key.get_mut(&entry.key) {
                refs.retain(|r| *r != old);
                if refs.is_empty() {
                    self.by_key.remove(&entry.key);
                }
            }
        }
        r
    }

    /// Read one element again. Fails unless it is still what the reference stood for.
    pub fn resolve(&self, r: Ref, deadline: Instant) -> Result<Resolved, ControlError> {
        let entry = self.entries.get(&r).ok_or(ControlError::StaleRef { r })?;
        let (walk, index) = self.reread(&entry.element, deadline).map_err(|f| {
            if f == Fault::Gone {
                ControlError::StaleRef { r }
            } else {
                self.fail(f)
            }
        })?;
        if walk.tree.fingerprint(index) != entry.fingerprint {
            return Err(ControlError::StaleRef { r });
        }
        Ok(Resolved {
            element: entry.element.clone(),
            item: walk.tree.item(index),
            window: entry.window,
        })
    }

    /// Reads an element together with the row it is in, which is part of its identity.
    fn reread(
        &self,
        element: &Element,
        deadline: Instant,
    ) -> Result<(Walk<Element>, usize), Fault> {
        const MAX_PARENTS: usize = 90;
        let mut anchor = element.clone();
        let mut at = element.clone();
        for _ in 0..MAX_PARENTS {
            at = match at.element("AXParent") {
                Ok(parent) => parent,
                Err(Fault::Unsupported | Fault::Other(_)) => break,
                Err(fault) => return Err(fault),
            };
            match at.text("AXRole").as_deref() {
                Some("AXRow") => {
                    anchor = at;
                    break;
                }
                Some("AXWindow" | "AXSheet" | "AXApplication") | None => break,
                _ => {}
            }
        }
        let walk = walk::walk(&self.live, vec![anchor], Limits::new(deadline, None))?;
        let index = walk.handles.iter().position(|h| h == element);
        match index {
            Some(index) => Ok((walk, index)),
            None if walk.partial => Err(Fault::NoAnswer),
            None => Err(Fault::Gone),
        }
    }

    /// The control at a screen position, according to the app. `None` when the app only knows
    /// about a container there, such as a canvas.
    pub fn control_at(
        &mut self,
        p: Point,
        window: WindowRef,
        deadline: Instant,
    ) -> Result<Option<(Ref, Resolved)>, ControlError> {
        use super::role::Kind;
        const MAX_PARENTS: usize = 6;
        let mut at = match self.root.hit_test(p) {
            Ok(hit) => hit,
            Err(fault @ (Fault::Denied | Fault::NoAnswer)) => return Err(self.fail(fault)),
            Err(_) => return Ok(None),
        };
        for _ in 0..MAX_PARENTS {
            let Ok((walk, index)) = self.reread(&at, deadline) else {
                return Ok(None);
            };
            let item = walk.tree.item(index);
            let is_control = walk.tree.nodes[index].facts.kind().1 == Kind::Control;
            if is_control && item.frame.is_none_or(|f| f.contains(p)) {
                let r = self.reference(&at, walk.tree.fingerprint(index), window);
                return Ok(Some((
                    r,
                    Resolved {
                        element: at,
                        item,
                        window,
                    },
                )));
            }
            match at.element("AXParent") {
                Ok(parent) => at = parent,
                Err(_) => break,
            }
        }
        Ok(None)
    }

    /// Whether a click at `p` would land on `element` or something inside it.
    pub fn is_at(&self, element: &Element, p: Point) -> bool {
        const MAX_PARENTS: usize = 12;
        let mut at = self.root.hit_test(p).ok();
        for _ in 0..MAX_PARENTS {
            match at {
                Some(e) if e == *element => return true,
                Some(e) => at = e.element("AXParent").ok(),
                None => return false,
            }
        }
        false
    }

    /// Compare the front window with the last complete look. `None` when that cannot be told.
    pub fn has_changed(&mut self, deadline: Instant) -> Option<bool> {
        let (before_window, before) = self.last_digest.take()?;
        let (window, _, walk) = self.read_front(deadline, true).ok()?;
        if walk.partial {
            return None;
        }
        let now = walk.tree.digest();
        let changed = window != before_window || now != before;
        self.last_digest = Some((window, now));
        Some(changed)
    }
}

fn has_sheet(walk: &Walk<Element>) -> bool {
    let nodes = &walk.tree.nodes;
    let mut children = nodes[0].children.iter();
    children.any(|c| nodes[*c].facts.role == "AXSheet")
}

pub(super) fn describe(r: Ref, item: Item) -> contract::Element {
    let Item {
        role,
        name,
        identifier,
        value,
        states,
        frame,
        group,
        depth,
        secure,
        multiline,
        url,
        ..
    } = item;
    contract::Element {
        r,
        role: role.into(),
        name,
        identifier,
        value,
        states,
        frame,
        group,
        depth,
        secure,
        multiline,
        url,
        source: Source::Accessibility,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_only_for_the_window_and_focus_that_were_judged() {
        // Handles only. Nothing is asked of any app.
        let [window, field, other] = [1, 2, 3].map(Element::app);
        let judged = Stage {
            window: window.clone(),
            sheet: false,
            focus: Some(field),
        };
        assert!(judged.is_still(&judged.clone(), true));
        let moved = Stage {
            focus: Some(other.clone()),
            ..judged.clone()
        };
        assert!(!judged.is_still(&moved, true));
        assert!(
            judged.is_still(&moved, false),
            "a menu does not use the focus"
        );
        for changed in [
            Stage {
                sheet: true,
                ..judged.clone()
            },
            Stage {
                window: other,
                ..judged.clone()
            },
        ] {
            assert!(!judged.is_still(&changed, false));
        }
    }
}
