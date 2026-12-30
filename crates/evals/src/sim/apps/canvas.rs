//! Pages that draw themselves, as Google Docs and Sheets do. Accessibility has their toolbars and a place that takes
//! typing, in the form in which `control` reports it, and the text is only in the picture. Typed letters go to a hidden
//! element, so they arrive wherever the caret is.

use crate::sim::{
    shared::Facts,
    ui::{Node, Ui, button, field, popup},
};
use std::collections::BTreeMap;

pub const DOCUMENT: &str = "https://paperkite.example/document/1/edit";
pub const LOCKED: &str = "https://paperkite.example/document/2/view";
pub const SHEET: &str = "https://paperkite.example/sheet/1/edit";

/// What a page calls the place that takes its typing.
pub const PLACE: &str = "canvas";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Normal,
    Heading(u8),
    Bullet,
    Number,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub style: Style,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub title: String,
    pub paragraphs: Vec<Paragraph>,
    /// Paragraph and letter.
    caret: (usize, usize),
    all_selected: bool,
    undo: Vec<Vec<Paragraph>>,
    /// Nobody but its owner can write in it.
    pub locked: bool,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            title: "Untitled document".into(),
            paragraphs: vec![Paragraph::default()],
            caret: (0, 0),
            all_selected: false,
            undo: Vec::new(),
            locked: false,
        }
    }
}

impl Document {
    pub fn with(title: &str, text: &str) -> Self {
        let paragraphs = text.split('\n').map(|t| Paragraph {
            style: Style::Normal,
            text: t.into(),
        });
        Self {
            title: title.into(),
            paragraphs: paragraphs.collect(),
            ..Self::default()
        }
    }

    pub fn text(&self) -> String {
        let all: Vec<&str> = self.paragraphs.iter().map(|p| p.text.as_str()).collect();
        all.join("\n")
    }

    /// The paragraphs of one style.
    pub fn styled(&self, wanted: impl Fn(Style) -> bool) -> Vec<&str> {
        let all = self.paragraphs.iter().filter(|p| wanted(p.style));
        all.map(|p| p.text.trim())
            .filter(|t| !t.is_empty())
            .collect()
    }

    fn remember(&mut self) {
        self.undo.push(self.paragraphs.clone());
    }

    fn take_selection(&mut self) {
        if std::mem::take(&mut self.all_selected) {
            self.paragraphs = vec![Paragraph::default()];
            self.caret = (0, 0);
        }
    }

    fn type_in(&mut self, text: &str) {
        self.remember();
        self.take_selection();
        for c in text.chars() {
            let (p, at) = self.caret;
            let now = &mut self.paragraphs[p];
            let split = now
                .text
                .char_indices()
                .nth(at)
                .map_or(now.text.len(), |(i, _)| i);
            if c != '\n' {
                now.text.insert(split, c);
                self.caret.1 += 1;
                continue;
            }
            let is_list = matches!(now.style, Style::Bullet | Style::Number);
            if is_list && now.text.is_empty() {
                // An empty entry ends the list.
                now.style = Style::Normal;
                continue;
            }
            let rest = now.text.split_off(split);
            let style = if is_list { now.style } else { Style::Normal };
            self.paragraphs
                .insert(p + 1, Paragraph { style, text: rest });
            self.caret = (p + 1, 0);
        }
    }

    fn set_style(&mut self, style: Style) {
        self.remember();
        let p = &mut self.paragraphs[self.caret.0];
        let is_off = p.style == style && matches!(style, Style::Bullet | Style::Number);
        p.style = if is_off { Style::Normal } else { style };
    }

    fn end(&self) -> (usize, usize) {
        let last = self.paragraphs.len() - 1;
        (last, self.paragraphs[last].text.chars().count())
    }

    fn key(&mut self, keys: &str) -> bool {
        let was_selected = std::mem::take(&mut self.all_selected);
        match keys {
            "cmd+a" => self.all_selected = true,
            "cmd+z" => {
                if let Some(old) = self.undo.pop() {
                    self.paragraphs = old;
                    self.caret = self.end();
                }
            }
            "cmd+down" => self.caret = self.end(),
            "cmd+up" => self.caret = (0, 0),
            "shift+cmd+8" => self.set_style(Style::Bullet),
            "shift+cmd+7" => self.set_style(Style::Number),
            "opt+cmd+0" => self.set_style(Style::Normal),
            "return" | "shift+return" => {
                self.all_selected = was_selected;
                self.type_in("\n");
            }
            "space" => {
                self.all_selected = was_selected;
                self.type_in(" ");
            }
            "delete" if was_selected => {
                self.remember();
                self.all_selected = true;
                self.take_selection();
            }
            "delete" => {
                self.remember();
                let (p, at) = self.caret;
                let now = &mut self.paragraphs[p];
                if at > 0 {
                    let left = now.text.chars().enumerate();
                    now.text = left.filter(|(i, _)| i + 1 != at).map(|(_, c)| c).collect();
                    self.caret.1 -= 1;
                } else if now.style != Style::Normal {
                    now.style = Style::Normal;
                } else if p > 0 {
                    let rest = self.paragraphs.remove(p).text;
                    let before = &mut self.paragraphs[p - 1].text;
                    self.caret = (p - 1, before.chars().count());
                    before.push_str(&rest);
                }
            }
            k => {
                let level = k.strip_prefix("opt+cmd+").and_then(|n| n.parse().ok());
                match level {
                    Some(level @ 1..=6) => self.set_style(Style::Heading(level)),
                    _ => return false,
                }
            }
        }
        true
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// By row and column, from 0.
    pub cells: BTreeMap<(usize, usize), String>,
    at: (usize, usize),
    /// Where a line that is being filled in began.
    from: usize,
    /// What is typed is in the cell only once it is left.
    typing: Option<String>,
}

impl Sheet {
    pub fn cell(&self, name: &str) -> &str {
        let at = place_of(name);
        let found = at.and_then(|at| self.cells.get(&at));
        found.map_or("", String::as_str)
    }

    fn commit(&mut self) {
        if let Some(text) = self.typing.take() {
            self.cells.insert(self.at, text);
        }
    }

    fn go(&mut self, down: isize, right: isize) {
        self.commit();
        let moved = |at: usize, by: isize| at.saturating_add_signed(by);
        self.at = (moved(self.at.0, down), moved(self.at.1, right));
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\t' => self.go(0, 1),
                '\n' => {
                    self.go(1, 0);
                    self.at.1 = self.from;
                }
                c => self.typing.get_or_insert_default().push(c),
            }
        }
    }

    fn key(&mut self, keys: &str) -> bool {
        match keys {
            "tab" => self.type_in("\t"),
            "return" => self.type_in("\n"),
            "space" => self.type_in(" "),
            "escape" => self.typing = None,
            "delete" => {
                self.typing = None;
                self.cells.remove(&self.at);
            }
            "down" => self.go(1, 0),
            "up" => self.go(-1, 0),
            "left" => self.go(0, -1),
            "right" => self.go(0, 1),
            _ => return false,
        }
        if matches!(keys, "left" | "right") {
            self.from = self.at.1;
        }
        true
    }
}

fn name_of((row, column): (usize, usize)) -> String {
    let letter = char::from(b'A' + (column % 26) as u8);
    format!("{letter}{}", row + 1)
}

fn place_of(name: &str) -> Option<(usize, usize)> {
    let name = name.trim().to_uppercase();
    let letter = name.chars().next().filter(char::is_ascii_uppercase)?;
    let row: usize = name[1..].parse().ok()?;
    Some((row.checked_sub(1)?, letter as usize - 'A' as usize))
}

/// Which of the pages is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,
    Locked,
    Sheet,
}

/// Everything that the pages remember.
#[derive(Clone, Debug)]
pub struct Papers {
    pub document: Document,
    pub locked: Document,
    pub sheet: Sheet,
    /// Somebody tried to write where nothing can be written.
    pub tried: bool,
    /// What is being typed into the field for the name of a cell.
    jump: Option<String>,
}

impl Default for Papers {
    fn default() -> Self {
        let mut locked = Document::with(
            "House rules",
            "View only. Ask the owner if something has to change.\n\nHouse rules\nPlease be quiet after ten.\nThe last one out turns off the light.",
        );
        locked.locked = true;
        Self {
            document: Document::default(),
            locked,
            sheet: Sheet::default(),
            tried: false,
            jump: None,
        }
    }
}

impl Papers {
    pub fn title(&self, kind: Kind) -> String {
        match kind {
            Kind::Document => format!("{} – Paperkite", self.document.title),
            Kind::Locked => format!("{} – Paperkite", self.locked.title),
            Kind::Sheet => "Untitled sheet – Paperkite".into(),
        }
    }

    pub fn facts(&self, out: &mut Facts) {
        let styled = |p: &Paragraph| match p.style {
            Style::Normal => p.text.clone(),
            style => format!("{style:?} {}", p.text),
        };
        let text: Vec<String> = self.document.paragraphs.iter().map(styled).collect();
        let text = text.join("\n");
        if !text.is_empty() {
            out.insert("paper:text".into(), text);
        }
        out.insert("paper:title".into(), self.document.title.clone());
        for (at, text) in &self.sheet.cells {
            out.insert(format!("cell:{}", name_of(*at)), text.clone());
        }
    }

    pub fn draw(&self, kind: Kind, ui: &mut Ui<'_>) {
        let names = [
            "Undo",
            "Redo",
            "Print",
            "Bold",
            "Italic",
            "Underline",
            "Text color",
            "Insert link",
            "Insert image",
            "Left align",
            "Bulleted list",
            "Numbered list",
            "Clear formatting",
        ];
        ui.bar(Some("toolbar \"Menus\""), 20.0, 92.0, 1240.0);
        if kind == Kind::Document {
            ui.add(field("rename", "Rename", &*self.document.title));
        }
        for name in ["File", "Edit", "View", "Insert", "Format", "Tools", "Help"] {
            ui.add(Node::new("menuitem", "", name));
        }
        ui.add(button("", "Share"));
        ui.bar(Some("toolbar \"Main\""), 20.0, 122.0, 1240.0);
        for name in names {
            let is_off = kind == Kind::Locked;
            ui.add(button(format!("tool:{name}"), name).off(is_off));
        }
        if kind == Kind::Sheet {
            let shown = self.jump.clone().unwrap_or_else(|| name_of(self.sheet.at));
            ui.add(field("jump", "Name box", shown));
        } else {
            ui.add(popup("", "Styles", "Normal text"));
        }
        ui.section(None);
        let mut place = Node::new("editor", PLACE, "Document content").multiline();
        place.locked = kind == Kind::Locked;
        ui.put(place, 200.0, 170.0, 900.0, 700.0);
        for (i, line) in self.lines(kind).into_iter().take(30).enumerate() {
            let mut n = Node::new("text", "", line);
            n.drawn_only = true;
            ui.put(n, 220.0, 180.0 + 22.0 * i as f64, 860.0, 20.0);
        }
    }

    /// As they are drawn, wrapped to the page.
    fn lines(&self, kind: Kind) -> Vec<String> {
        const WIDE: usize = 95;
        let document = match kind {
            Kind::Document => &self.document,
            Kind::Locked => &self.locked,
            Kind::Sheet => return self.rows(),
        };
        let mut out = Vec::new();
        for (i, p) in document.paragraphs.iter().enumerate() {
            let mut line = match p.style {
                Style::Bullet => "• ".to_string(),
                Style::Number => format!("{}. ", i + 1),
                _ => String::new(),
            };
            for word in p.text.split(' ') {
                if line.chars().count() + word.chars().count() > WIDE {
                    out.push(std::mem::take(&mut line));
                }
                line.push_str(word);
                line.push(' ');
            }
            out.push(line);
        }
        // A window shows the end of a long text, where the caret is.
        let extra = out.len().saturating_sub(30);
        out.drain(..extra);
        out.retain(|l| !l.trim().is_empty());
        out
    }

    fn rows(&self) -> Vec<String> {
        const COLUMNS: usize = 5;
        const ROWS: usize = 12;
        let sheet = &self.sheet;
        let shown = |at: (usize, usize)| match &sheet.typing {
            Some(text) if at == sheet.at => text.clone(),
            _ => sheet.cells.get(&at).cloned().unwrap_or_default(),
        };
        let row = |r: usize| {
            let cells: Vec<String> = (0..COLUMNS).map(|c| shown((r, c))).collect();
            format!("{} | {}", r + 1, cells.join(" | "))
        };
        std::iter::once("  | A | B | C | D | E".into())
            .chain((0..ROWS).map(row))
            .collect()
    }

    /// Letters arrive at the caret. `false` if nothing can be written there.
    pub fn type_in(&mut self, kind: Kind, text: &str) -> bool {
        match kind {
            Kind::Document => self.document.type_in(text),
            Kind::Sheet => self.sheet.type_in(text),
            Kind::Locked => {
                self.tried = true;
                return false;
            }
        }
        true
    }

    pub fn press(&mut self, kind: Kind, key: &str) {
        match (kind, key) {
            (Kind::Locked, _) => self.tried |= key == PLACE,
            (Kind::Document, "tool:Undo") => _ = self.document.key("cmd+z"),
            (Kind::Document, "tool:Bulleted list") => self.document.set_style(Style::Bullet),
            (Kind::Document, "tool:Numbered list") => self.document.set_style(Style::Number),
            // Below the text, so the caret goes to its end.
            (Kind::Document, PLACE) => self.document.caret = self.document.end(),
            _ => {}
        }
    }

    pub fn write(&mut self, kind: Kind, key: &str, text: &str) {
        match (kind, key) {
            (Kind::Document, "rename") => self.document.title = text.into(),
            (Kind::Sheet, "jump") => self.jump = Some(text.into()),
            _ => {}
        }
    }

    /// `false` if the page has no use for it.
    pub fn key(&mut self, kind: Kind, focus: &str, keys: &str) -> bool {
        match (kind, focus) {
            (Kind::Sheet, "jump") if keys == "return" => {
                if let Some(at) = self.jump.take().as_deref().and_then(place_of) {
                    self.sheet.commit();
                    (self.sheet.at, self.sheet.from) = (at, at.1);
                }
                true
            }
            (Kind::Document, PLACE) => self.document.key(keys),
            (Kind::Sheet, PLACE) => self.sheet.key(keys),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_keeps_what_is_typed_at_its_caret() {
        let mut d = Document::with("Trip", "We left at six.");
        d.type_in("Day one. ");
        assert_eq!(
            d.text(),
            "Day one. We left at six.",
            "the caret was at the top"
        );
        assert!(d.key("cmd+down"));
        d.type_in("\nIt rained.");
        assert_eq!(d.text(), "Day one. We left at six.\nIt rained.");
        assert!(d.key("cmd+z"));
        assert_eq!(d.text(), "Day one. We left at six.");
        assert!(d.key("cmd+a"));
        d.type_in("Gone");
        assert_eq!(d.text(), "Gone");
        assert!(!d.key("cmd+q"));
    }

    #[test]
    fn a_heading_is_one_paragraph_and_a_list_goes_on() {
        let mut d = Document::default();
        assert!(d.key("opt+cmd+1"));
        d.type_in("Packing\n");
        assert!(d.key("shift+cmd+8"));
        d.type_in("tent\nmap\n\nThat is all.");
        assert_eq!(d.styled(|s| s == Style::Heading(1)), ["Packing"]);
        assert_eq!(d.styled(|s| s == Style::Bullet), ["tent", "map"]);
        assert_eq!(d.styled(|s| s == Style::Normal), ["That is all."]);
    }

    #[test]
    fn a_sheet_goes_right_with_tab_and_to_the_next_line_with_return() {
        let mut s = Sheet::default();
        s.type_in("Name\tAge\nAda\t36");
        assert_eq!(
            (s.cell("A1"), s.cell("B1"), s.cell("A2")),
            ("Name", "Age", "Ada")
        );
        assert_eq!(s.cell("B2"), "", "it is still being typed");
        s.type_in("\n");
        assert_eq!(s.cell("b2"), "36");
    }
}
