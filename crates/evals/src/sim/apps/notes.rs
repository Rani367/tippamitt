//! Notes: folders, a long list, and one text area whose first line is the title.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    plain,
    shared::{Facts, Shared},
    ui::{Ui, button, checkbox, field, popup, row, text},
};

const FOLDERS: &[&str] = &[
    "All iCloud",
    "Notes",
    "Home",
    "Work",
    "Recipes",
    "Travel",
    "Shared",
    "Quick Notes",
    "Recently Deleted",
];

#[derive(Clone, Debug)]
pub struct Note {
    pub id: u32,
    pub text: String,
    pub deleted: bool,
}

impl Note {
    pub fn title(&self) -> &str {
        let first = self.text.lines().find(|l| !l.trim().is_empty());
        first.map_or("New Note", str::trim)
    }
}

#[derive(Clone, Debug)]
pub struct Notes {
    pub notes: Vec<Note>,
    pub selected: Option<u32>,
    folder: String,
    search: String,
    open: bool,
    next: u32,
}

impl Default for Notes {
    fn default() -> Self {
        Self::new()
    }
}

impl Notes {
    pub fn new() -> Self {
        let mut n = Self {
            notes: Vec::new(),
            selected: None,
            folder: "Notes".into(),
            search: String::new(),
            open: true,
            next: 0,
        };
        for t in [
            "Wi-Fi at the cabin\nNetwork: Cabin Guest\nThe router is behind the bookshelf. Ask Miriam if it blinks red.",
            "Books to read\nThe Overstory\nPiranesi\nThe Dispossessed",
            "Gift ideas\nMiriam: walking poles\nTom: good olive oil",
            "Packing\npassport\nchargers\nrain jacket",
            "Paint colours\nHall: Chalk 3\nKitchen: Sea Mist",
            "Running plan\nweek 1: 3 x 4 km\nweek 2: 3 x 5 km",
            "Flat measurements\nWindow 142 cm\nSofa wall 310 cm",
            "Bread\n500 g flour, 350 g water, 10 g salt",
            "Questions for the landlord\nBike room key\nHeating dates",
        ] {
            n.add(t);
        }
        for i in 1..=34 {
            n.add(&format!(
                "Meeting {i}\nPeople: Dana, Tom\nWe went through the list and agreed on the next steps."
            ));
        }
        n
    }

    pub fn add(&mut self, text: &str) -> u32 {
        self.next += 1;
        self.notes.push(Note {
            id: self.next,
            text: text.into(),
            deleted: false,
        });
        self.next
    }

    /// Notes with this title that are not deleted.
    pub fn titled(&self, title: &str) -> Vec<&Note> {
        let t = plain(title);
        self.notes
            .iter()
            .filter(|n| !n.deleted && plain(n.title()) == t)
            .collect()
    }

    fn listed(&self) -> Vec<&Note> {
        let wanted = plain(&self.search);
        self.notes
            .iter()
            .filter(|n| n.deleted == (self.folder == "Recently Deleted"))
            .filter(|n| wanted.split(' ').all(|w| n.text.to_lowercase().contains(w)))
            .collect()
    }

    fn new_note(&mut self, sh: &mut Shared) {
        self.search.clear();
        self.folder = "Notes".into();
        let id = self.add("");
        self.selected = Some(id);
        // The newest is on top.
        if let Some(n) = self.notes.pop() {
            self.notes.insert(0, n);
        }
        sh.focus("body");
    }
}

impl App for Notes {
    fn windows(&self) -> Vec<Win> {
        let title = format!("{} – {} notes", self.folder, self.listed().len());
        let main = Win::new("main", title, [120.0, 70.0, 1100.0, 780.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        let none = self.selected.is_none();
        ui.bar(Some("toolbar"), 200.0, 8.0, 880.0);
        ui.add(popup("", "View Options", ""));
        ui.add(button("delete", "Delete").off(none));
        ui.add(button("new", "New Note"));
        ui.add(popup("", "Format", "").off(none));
        ui.add(button("", "Checklist").off(none));
        ui.add(button("", "Table").off(none));
        ui.add(popup("", "Media", "").off(none));
        ui.add(button("", "Link").off(none));
        ui.add(button("", "Lock").off(none));
        ui.add(button("", "Collaborate").off(none));
        ui.add(field("search", "Search", self.search.clone()));

        ui.area(Some("outline \"Folders\""), [0.0, 52.0, 180.0, 720.0], 28.0);
        for f in FOLDERS {
            ui.add(row(format!("folder:{f}"), *f).selected(self.folder == *f));
        }
        ui.add(button("", "New Folder"));

        ui.area(Some("table \"Notes\""), [184.0, 52.0, 270.0, 720.0], 58.0);
        for n in self.listed() {
            let second = n.text.lines().filter(|l| !l.trim().is_empty()).nth(1);
            let second = second.unwrap_or("No additional text");
            let name = format!("{} Yesterday {second}", n.title());
            ui.add(row(format!("note:{}", n.id), name).selected(self.selected == Some(n.id)));
        }

        ui.area(None, [460.0, 52.0, 630.0, 720.0], 660.0);
        let Some(n) = self.notes.iter().find(|n| Some(n.id) == self.selected) else {
            ui.add(text("No Note Selected"));
            return;
        };
        let body = field("body", "", n.text.clone())
            .id("Note Body Text View")
            .multiline();
        ui.add(body.locked(n.deleted));
        ui.add_tall(checkbox("", "Pinned", false), 28.0);
    }

    fn press(&mut self, _: &str, key: &str, _: Press, sh: &mut Shared) {
        if let Some(f) = key.strip_prefix("folder:") {
            self.folder = f.into();
            self.selected = None;
        } else if let Some(id) = key.strip_prefix("note:").and_then(|i| i.parse().ok()) {
            self.selected = Some(id);
        } else if key == "new" {
            self.new_note(sh);
        } else if key == "delete" {
            let id = self.selected.take();
            if let Some(n) = self.notes.iter_mut().find(|n| Some(n.id) == id) {
                n.deleted = true;
            }
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if key == "search" {
            self.search = text.into();
        } else if key == "body"
            && let Some(n) = self.notes.iter_mut().find(|n| Some(n.id) == self.selected)
        {
            n.text = text.into();
        }
    }

    fn shortcut(&mut self, w: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "cmd+n" => self.new_note(sh),
            "opt+cmd+f" => sh.focus("search"),
            "delete" | "cmd+delete" if focus != "body" => self.press(w, "delete", Press::Once, sh),
            "return" if focus == "search" => {
                self.selected = self.listed().first().map(|n| n.id);
            }
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("File>New Note", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
            shortcut("Edit>Find>Note List Search…", "opt+cmd+f"),
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        // An empty note is thrown away by the app itself.
        for n in self.notes.iter().filter(|n| !n.text.trim().is_empty()) {
            let state = if n.deleted { "deleted " } else { "" };
            out.insert(format!("note:{}", n.id), format!("{state}{}", n.text));
        }
    }
}
