//! Windows as lists of elements, in the form that `control` reports for real apps: wrappers are
//! already gone, rows are named by the words inside them, and everything has a place.

use contract::{Rect, States};
use std::collections::HashMap;

/// What a window shows at a place, for the picture used by the look step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    Circle([u8; 3]),
    Square([u8; 3]),
    Triangle([u8; 3]),
}

#[derive(Clone, Debug)]
pub struct Node {
    /// What the app calls it. Empty for things that cannot be operated.
    pub key: String,
    pub role: &'static str,
    pub name: String,
    pub identifier: Option<&'static str>,
    pub value: Option<String>,
    pub states: States,
    pub secure: bool,
    pub multiline: bool,
    /// Where typed text goes, in characters from the start. At the end if it is not known.
    pub caret: Option<usize>,
    /// Shows text but does not take the keyboard, as a file name that is not being renamed.
    pub locked: bool,
    pub url: Option<String>,
    pub paint: Option<Paint>,
    /// Comes up while the pointer rests on it.
    pub help: Option<&'static str>,
    /// Accessibility does not know about it. Only the picture shows it.
    pub drawn_only: bool,
    /// Drawn text that text recognition can read.
    pub ocr: bool,
    /// Web pages rebuild themselves. Everything from an earlier build is gone, even if it looks the same.
    pub build: u32,
    // Filled in by `Ui::add`.
    pub frame: Rect,
    pub group: Option<String>,
    pub depth: u16,
    pub visible: bool,
}

impl Node {
    pub fn new(role: &'static str, key: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            role,
            name: name.into(),
            identifier: None,
            value: None,
            states: States::default(),
            secure: false,
            multiline: false,
            caret: None,
            locked: false,
            url: None,
            paint: None,
            help: None,
            drawn_only: false,
            ocr: false,
            build: 0,
            frame: Rect::default(),
            group: None,
            depth: 3,
            visible: true,
        }
    }
    pub fn id(mut self, identifier: &'static str) -> Self {
        self.identifier = Some(identifier);
        self
    }
    pub fn help(mut self, words: &'static str) -> Self {
        self.help = Some(words);
        self
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }
    pub fn off(mut self, disabled: bool) -> Self {
        self.states.disabled = disabled;
        self
    }
    pub fn selected(mut self, on: bool) -> Self {
        self.states.selected = on;
        self
    }
    pub fn checked(mut self, on: bool) -> Self {
        self.states.checked = Some(on);
        self
    }
    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }
    pub fn caret(mut self, at: Option<usize>) -> Self {
        self.caret = at;
        self
    }
    /// The content with something typed at the caret.
    pub fn with_typed(&self, typed: &str) -> String {
        let old = self.value.as_deref().unwrap_or_default();
        let at = self.caret.and_then(|n| old.char_indices().nth(n));
        let (before, after) = old.split_at(at.map_or(old.len(), |(i, _)| i));
        format!("{before}{typed}{after}")
    }
    pub fn locked(mut self, on: bool) -> Self {
        self.locked = on;
        self
    }
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
    /// One level below the element before it, as a field inside a row.
    pub fn inside(mut self) -> Self {
        self.depth += 1;
        self
    }
}

pub fn button(key: impl Into<String>, name: impl Into<String>) -> Node {
    Node::new("button", key, name)
}
pub fn field(key: impl Into<String>, name: impl Into<String>, value: impl Into<String>) -> Node {
    Node::new("field", key, name).value(value)
}
/// Named by the words and pictures inside it, which the real reader cuts at this length.
pub fn row(key: impl Into<String>, name: impl Into<String>) -> Node {
    const LONGEST: usize = 120;
    let name: String = name.into();
    Node::new("row", key, name.chars().take(LONGEST).collect::<String>())
}
pub fn link(key: impl Into<String>, name: impl Into<String>) -> Node {
    Node::new("link", key, name)
}
pub fn popup(key: impl Into<String>, name: impl Into<String>, value: impl Into<String>) -> Node {
    Node::new("popup", key, name).value(value)
}
pub fn switch(key: impl Into<String>, name: impl Into<String>, on: bool) -> Node {
    Node::new("switch", key, name).checked(on)
}
pub fn checkbox(key: impl Into<String>, name: impl Into<String>, on: bool) -> Node {
    Node::new("checkbox", key, name).checked(on)
}
pub fn image(name: impl Into<String>) -> Node {
    Node::new("image", "", name)
}
pub fn heading(name: impl Into<String>) -> Node {
    Node::new("heading", "", name)
}
/// Words to read. As in the real reader, a long paragraph also keeps its full text as the value.
pub fn text(words: impl Into<String>) -> Node {
    const LONGEST_NAME: usize = 160;
    let words: String = words.into();
    let mut n = Node::new(
        "text",
        "",
        words.chars().take(LONGEST_NAME).collect::<String>(),
    );
    if words.chars().count() > LONGEST_NAME {
        n.value = Some(words);
    }
    n
}

/// How far each area of a window is scrolled, by window and group.
pub type Scrolls = HashMap<(String, String), f64>;

/// A part of the window that scrolls.
#[derive(Clone, Debug)]
pub struct Area {
    pub group: String,
    pub frame: Rect,
    pub content: f64,
    pub offset: f64,
}

/// Collects the elements of one window and gives each a place.
pub struct Ui<'a> {
    pub nodes: Vec<Node>,
    pub areas: Vec<Area>,
    frame: Rect,
    window: &'a str,
    scrolls: &'a Scrolls,
    group: Option<String>,
    at: Rect,
    /// Next free position, from the start of the area.
    next: f64,
    sideways: bool,
    line: f64,
    /// Space taken from the right edge of the current line by `beside`.
    taken: f64,
}

impl<'a> Ui<'a> {
    pub fn new(window: &'a str, frame: Rect, scrolls: &'a Scrolls) -> Self {
        Self {
            nodes: Vec::new(),
            areas: Vec::new(),
            frame,
            window,
            scrolls,
            group: None,
            at: frame,
            next: 0.0,
            sideways: false,
            line: 28.0,
            taken: 0.0,
        }
    }

    pub fn width(&self) -> f64 {
        self.frame.w
    }
    pub fn height(&self) -> f64 {
        self.frame.h
    }

    /// The three window buttons, with the names that `control` gives them, and the title.
    pub fn title_bar(&mut self) {
        self.bar(None, 12.0, 8.0, 80.0);
        for (key, name) in [
            ("close", "Close window"),
            ("minimise", "Minimize window"),
            ("zoom", "Zoom window"),
        ] {
            self.add(button(format!("window:{key}"), name)).frame.w = 14.0;
        }
    }

    /// Following elements go next to each other. Positions are relative to the window.
    pub fn bar(&mut self, group: Option<&str>, x: f64, y: f64, w: f64) {
        self.place(group, x, y, w, 32.0);
        self.sideways = true;
    }

    /// Following elements go below each other, each `line` high. The area scrolls if they do not fit.
    pub fn area(&mut self, group: Option<&str>, [x, y, w, h]: [f64; 4], line: f64) {
        self.place(group, x, y, w, h);
        self.line = line;
        let name = group.unwrap_or("window").to_string();
        let offset = self
            .scrolls
            .get(&(self.window.to_string(), name.clone()))
            .copied()
            .unwrap_or_default();
        self.areas.push(Area {
            group: name,
            frame: self.at,
            content: 0.0,
            offset,
        });
    }

    fn place(&mut self, group: Option<&str>, x: f64, y: f64, w: f64, h: f64) {
        self.group = group.map(str::to_string);
        self.at = Rect {
            x: self.frame.x + x,
            y: self.frame.y + y,
            w,
            h,
        };
        self.next = 0.0;
        self.sideways = false;
        self.taken = 0.0;
    }

    /// Name the part that follows without moving it, as sections of a page do.
    pub fn section(&mut self, group: Option<&str>) {
        self.group = group.map(str::to_string);
    }

    pub fn add(&mut self, node: Node) -> &mut Node {
        let line = self.line;
        self.add_tall(node, line)
    }

    pub fn add_tall(&mut self, mut node: Node, height: f64) -> &mut Node {
        self.taken = 0.0;
        node.group = self.group.clone();
        if self.sideways {
            let w = 26.0 + 7.0 * node.name.chars().count().min(24) as f64;
            node.frame = Rect {
                x: self.at.x + self.next,
                y: self.at.y,
                w,
                h: 26.0,
            };
            self.next += w + 6.0;
        } else {
            let offset = self.areas.last().map_or(0.0, |a| a.offset);
            node.frame = Rect {
                x: self.at.x,
                y: self.at.y + self.next - offset,
                w: self.at.w,
                h: height - 2.0,
            };
            self.next += height;
            if let Some(a) = self.areas.last_mut() {
                a.content = self.next;
            }
            node.visible = self.is_in_view(node.frame);
        }
        self.nodes.push(node);
        let last = self.nodes.len() - 1;
        &mut self.nodes[last]
    }

    /// On the same line as the element before it, starting from the right edge.
    pub fn beside(&mut self, mut node: Node) -> &mut Node {
        let w = 30.0 + 7.0 * node.name.chars().count().min(20) as f64;
        self.taken += w + 6.0;
        let last = self.nodes.last().map(|n| n.frame).unwrap_or_default();
        node.group = self.group.clone();
        node.frame = Rect {
            x: self.at.x + self.at.w - self.taken,
            w,
            h: last.h.min(26.0),
            ..last
        };
        node.visible = self.is_in_view(node.frame);
        self.nodes.push(node);
        let last = self.nodes.len() - 1;
        &mut self.nodes[last]
    }

    /// At an exact place inside the window.
    pub fn put(&mut self, mut node: Node, x: f64, y: f64, w: f64, h: f64) -> &mut Node {
        node.frame = Rect {
            x: self.frame.x + x,
            y: self.frame.y + y,
            w,
            h,
        };
        node.group = self.group.clone();
        self.nodes.push(node);
        let last = self.nodes.len() - 1;
        &mut self.nodes[last]
    }

    fn is_in_view(&self, f: Rect) -> bool {
        f.y + f.h > self.at.y + 1.0 && f.y < self.at.y + self.at.h - 1.0
    }
}
