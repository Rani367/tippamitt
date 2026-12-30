//! Pages that draw themselves: Google Docs, Sheets and Slides, Office on the web, Figma, Overleaf, code editors.
//!
//! What accessibility says about them, from the sources of WebKit and Chromium and from Google's help pages:
//!
//! - The page is a canvas. WebKit leaves out a canvas without a name or fallback content, and Chromium reports it as a
//!   picture without a name. Only the toolbars around it are ordinary controls.
//! - Typing goes to a hidden element. Google's editors keep an editable element in an iframe called
//!   `docs-texteventtarget-iframe`, far outside the window. Monaco, which is in VS Code, uses a text area of one pixel,
//!   and older CodeMirror and Ace one of a few pixels at the caret.
//! - While that element has the keyboard, `AXFocusedUIElement` of the app is an `AXTextArea`, even if the page marks it as
//!   hidden: WebKit makes an exception for the focused element. If nothing has the keyboard, the answer is the
//!   `AXWebArea` itself. WebKit answers with the nearest element around the focused one if it leaves that one out.
//! - With the page's own support for screen readers switched on, Google's editors put the text around the caret into the
//!   hidden element. That is a setting of the person's account, so Tip reads it if it is there and never switches it on.
//!
//! A tree is read within the window only, so without this file none of it would ever be listed.

use super::{
    role::{self, Kind},
    tree::{Facts, Item, Tree},
};
use crate::{coords, text};
use contract::{Rect, States};

/// The name of a place to write that says nothing about itself.
const UNNAMED: &str = "the document";
/// Smaller text fields are made for a program and not for a person.
const TINY: f64 = 9.0;

/// Pages known to draw themselves, by host and the beginning of the path.
const DRAWN: &[(&str, &str)] = &[
    ("docs.google.com", "/document/"),
    ("docs.google.com", "/spreadsheets/"),
    ("docs.google.com", "/presentation/"),
    ("docs.google.com", "/drawings/"),
    ("figma.com", "/design/"),
    ("figma.com", "/board/"),
    ("figma.com", "/file/"),
    ("figma.com", "/slides/"),
    ("miro.com", "/app/board/"),
    ("canva.com", "/design/"),
    ("excel.cloud.microsoft", "/"),
    ("excel.officeapps.live.com", "/"),
];

/// Where one can write in a page that draws itself.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Editor {
    pub name: String,
    /// The part of the page that no control covers, which is where the text is. In global points.
    pub area: Rect,
}

impl Editor {
    /// As the planner sees it.
    pub fn item(&self, index: usize, has_caret: bool, value: Option<String>) -> Item {
        Item {
            index,
            role: "editor",
            name: self.name.clone(),
            identifier: None,
            value: value.filter(|v| !v.trim().is_empty()),
            states: States {
                focused: has_caret,
                ..States::default()
            },
            frame: Some(self.area),
            group: None,
            depth: 1,
            secure: false,
            multiline: true,
            url: None,
        }
    }
}

pub(crate) fn name_of(facts: &Facts) -> String {
    // Titles of pages belong to the window, which shows them already.
    let own = [&facts.description, &facts.label, &facts.placeholder];
    let named = own
        .iter()
        .map(|s| text::line(s, 80))
        .find(|s| !s.is_empty() && facts.role != "AXWebArea");
    named.unwrap_or_else(|| UNNAMED.into())
}

/// Whether this element only catches keys for something that is drawn elsewhere. A field of a form that is scrolled out
/// of view has the size of a field, and its page is where the window is.
pub(crate) fn catches_keys(facts: &Facts, page: Option<Rect>, window: Rect) -> bool {
    let (name, _) = facts.kind();
    if !role::is_editable(name) || facts.is_secure() {
        return false;
    }
    let Some(f) = facts.frame else {
        return true;
    };
    let is_tiny = f.w < TINY || f.h < TINY;
    let is_out = coords::intersect(f, window).is_none();
    let is_beside = f.x + f.w < window.x - window.w;
    let page_is_out = page.is_some_and(|p| coords::intersect(p, window).is_none());
    is_tiny || (is_out && (page_is_out || is_beside))
}

pub(crate) fn is_known(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let (host, path) = rest
        .find('/')
        .map_or((rest, "/"), |at| (&rest[..at], &rest[at..]));
    let host = host.strip_prefix("www.").unwrap_or(host);
    DRAWN
        .iter()
        .any(|(h, p)| (host == *h || host.ends_with(&format!(".{h}"))) && path.starts_with(p))
}

/// The page that fills most of the window, and what of it can be seen.
pub(crate) fn page_in(tree: &Tree, window: Rect) -> Option<(usize, Rect)> {
    let pages = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.facts.role == "AXWebArea");
    let seen = pages.filter_map(|(i, n)| Some((i, coords::intersect(n.facts.frame?, window)?)));
    seen.max_by(|(_, a), (_, b)| coords::area(*a).total_cmp(&coords::area(*b)))
}

/// The free part of a page of which only the toolbars can be read. `None` for a page that says what it shows.
pub(crate) fn drawn_part(
    tree: &Tree,
    items: &[Item],
    (page, shown): (usize, Rect),
    is_whole: bool,
) -> Option<Rect> {
    /// A page with that many tools and nothing in the middle is a workshop and not a text.
    const TOOLS: usize = 10;
    const FEW_TOOLS: usize = 3;
    const MOST_OF_IT: f64 = 0.4;
    const A_PICTURE: f64 = 0.3;
    /// Text of this size can be written in and read.
    const A_REAL_EDITOR: f64 = 0.15;
    let is_inside = |i: usize| tree.ancestors(i).any(|a| a == page);
    let inside: Vec<&Item> = items.iter().filter(|i| is_inside(i.index)).collect();
    let share = |f: Rect| {
        let seen = coords::intersect(f, shown).map_or(0.0, coords::area);
        seen / coords::area(shown).max(1.0)
    };
    let has_editor = inside.iter().any(|i| {
        role::is_editable(i.role)
            && i.multiline
            && i.frame.is_some_and(|f| share(f) > A_REAL_EDITOR)
    });
    if has_editor {
        return None;
    }
    let taken: Vec<Rect> = inside.iter().filter_map(|i| i.frame).collect();
    let free = largest_gap(shown, &taken);
    let url = &tree.nodes[page].facts.url;
    if is_known(url) {
        return Some(free.unwrap_or(shown));
    }
    let free = free.filter(|f| share(*f) >= MOST_OF_IT)?;
    let is_tool = |i: &&&Item| !matches!(i.role, "link" | "text" | "heading" | "image" | "row");
    let tools = inside.iter().filter(is_tool).count();
    let has_canvas = tree.nodes.iter().enumerate().any(|(at, n)| {
        n.facts.kind().1 == Kind::Picture
            && tree.name(at).is_empty()
            && n.facts.frame.is_some_and(|f| share(f) >= A_PICTURE)
            && is_inside(at)
    });
    ((has_canvas && tools >= FEW_TOOLS) || (is_whole && tools >= TOOLS)).then_some(free)
}

/// The largest rectangle that nothing in `taken` touches, on a grid of 32 by 32.
fn largest_gap(within: Rect, taken: &[Rect]) -> Option<Rect> {
    const N: usize = 32;
    let (w, h) = (within.w / N as f64, within.h / N as f64);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut is_taken = [[false; N]; N];
    let cells = |from: f64, to: f64, size: f64| {
        let at = |v: f64| (v / size).clamp(0.0, N as f64);
        (at(from).floor() as usize)..(at(to).ceil() as usize)
    };
    for f in taken.iter().filter_map(|f| coords::intersect(*f, within)) {
        let (x, y) = (f.x - within.x, f.y - within.y);
        for row in &mut is_taken[cells(y, y + f.h, h)] {
            row[cells(x, x + f.w, w)].fill(true);
        }
    }
    // For each row, how far up each column is free, and the widest run at every height.
    let mut up = [0usize; N];
    let mut best = (0, 0, 0, 0, 0);
    for (y, row) in is_taken.iter().enumerate() {
        for (free, taken) in up.iter_mut().zip(row) {
            *free = if *taken { 0 } else { *free + 1 };
        }
        for left in 0..N {
            let mut height = usize::MAX;
            for (more, free) in up[left..].iter().enumerate() {
                height = height.min(*free);
                let width = more + 1;
                if height * width > best.0 {
                    best = (height * width, left, y + 1 - height, width, height);
                }
            }
        }
    }
    let (size, x, y, wide, high) = best;
    (size > 0).then_some(Rect {
        x: within.x + x as f64 * w,
        y: within.y + y as f64 * h,
        w: wide as f64 * w,
        h: high as f64 * h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ax::tree::tests::{fixture, tree};

    const WINDOW: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1200.0,
        h: 900.0,
    };

    fn field(role: &str, [x, y, w, h]: [f64; 4]) -> Facts {
        Facts {
            role: role.into(),
            frame: Some(Rect { x, y, w, h }),
            ..Facts::default()
        }
    }

    /// Google Docs in Safari: the toolbars are there, the page is not, and the caret is in an element far above it.
    #[test]
    fn a_document_that_draws_itself_has_a_place_to_write() {
        for name in ["docs_safari", "docs_chrome"] {
            let t = tree(&fixture(name));
            let window = t.nodes[0].facts.frame.unwrap();
            let items = t.prune(window);
            assert!(
                items
                    .iter()
                    .all(|i| i.role != "field" || i.group.as_deref() == Some("toolbar")),
                "{name}: the address bar is the only field that is listed"
            );
            let page = page_in(&t, window).expect("a page");
            let area = drawn_part(&t, &items, page, true).expect(name);
            assert!(
                coords::area(area) > 0.4 * coords::area(page.1),
                "{name}: {area:?}"
            );
            let toolbar = items.iter().find(|i| i.name.starts_with("Bold")).unwrap();
            assert_eq!(
                coords::intersect(area, toolbar.frame.unwrap()),
                None,
                "{name}"
            );
        }
    }

    #[test]
    fn a_page_that_can_be_read_is_none() {
        let t = tree(&fixture("web_form"));
        let window = t.nodes[0].facts.frame.unwrap();
        let items = t.prune(window);
        let page = page_in(&t, window).unwrap();
        assert_eq!(drawn_part(&t, &items, page, true), None);
        let mail = tree(&fixture("mail"));
        assert_eq!(page_in(&mail, WINDOW), None, "no page at all");
    }

    #[test]
    fn an_unknown_page_needs_many_tools_and_a_free_middle() {
        let build = |tools: usize, extra: Option<Facts>| {
            let mut t = Tree::default();
            let window = t.push(None, field("AXWindow", [0.0, 0.0, 1200.0, 900.0]), None);
            let page = t.push(
                Some(window),
                field("AXWebArea", [0.0, 100.0, 1200.0, 800.0]),
                None,
            );
            for i in 0..tools {
                let mut b = field("AXButton", [10.0 + 30.0 * i as f64, 110.0, 24.0, 24.0]);
                b.title = format!("Tool {i}");
                t.push(Some(page), b, None);
            }
            if let Some(extra) = extra {
                t.push(Some(page), extra, None);
            }
            let items = t.prune(WINDOW);
            drawn_part(&t, &items, page_in(&t, WINDOW).unwrap(), true).is_some()
        };
        assert!(build(12, None));
        assert!(!build(4, None), "a page that is almost empty");
        assert!(
            build(4, Some(field("AXImage", [0.0, 200.0, 1200.0, 700.0]))),
            "a canvas"
        );
        let text = field("AXTextArea", [100.0, 200.0, 900.0, 600.0]);
        assert!(!build(12, Some(text)), "an editor that can be read");
    }

    #[test]
    fn hidden_and_tiny_fields_are_told_from_those_of_a_form() {
        let page = Some(Rect {
            y: 100.0,
            h: 5000.0,
            ..WINDOW
        });
        let is = |f: &Facts, page| catches_keys(f, page, WINDOW);
        let away = Some(Rect {
            x: 0.0,
            y: -10_000.0,
            w: 1.0,
            h: 1.0,
        });
        assert!(
            is(&field("AXTextArea", [0.0, -10_000.0, 500.0, 20.0]), away),
            "Google Docs"
        );
        assert!(
            is(&field("AXTextArea", [400.0, 300.0, 1.0, 18.0]), page),
            "Monaco"
        );
        assert!(
            is(&field("AXTextArea", [-9_999.0, 300.0, 200.0, 20.0]), page),
            "Figma"
        );
        assert!(
            !is(&field("AXTextArea", [100.0, 300.0, 600.0, 200.0]), page),
            "a form"
        );
        assert!(
            !is(&field("AXTextField", [100.0, 3_000.0, 300.0, 24.0]), page),
            "scrolled away"
        );
        assert!(
            !is(&field("AXGroup", [0.0, 0.0, 1.0, 1.0]), page),
            "takes no text"
        );
        let mut secret = field("AXTextField", [0.0, -10_000.0, 1.0, 1.0]);
        secret.subrole = "AXSecureTextField".into();
        assert!(!is(&secret, away), "a password");
    }

    #[test]
    fn known_pages_are_told_by_host_and_path() {
        for url in [
            "https://docs.google.com/document/d/abc/edit",
            "https://docs.google.com/spreadsheets/d/abc/edit#gid=0",
            "https://www.figma.com/design/abc/Untitled",
        ] {
            assert!(is_known(url), "{url}");
        }
        for url in [
            "https://docs.google.com/forms/d/abc",
            "https://evil.example/docs.google.com/document/",
            "https://notdocs.google.com.evil.example/document/",
            "https://notfigma.com/design/",
            "",
        ] {
            assert!(!is_known(url), "{url}");
        }
    }

    #[test]
    fn a_place_without_a_name_gets_one() {
        let mut f = field("AXTextArea", [0.0; 4]);
        assert_eq!(name_of(&f), "the document");
        f.description = "Document content".into();
        assert_eq!(name_of(&f), "Document content");
        f.role = "AXWebArea".into();
        assert_eq!(name_of(&f), "the document");
    }
}
