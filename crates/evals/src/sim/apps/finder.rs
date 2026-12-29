//! Finder in list view. As in the real one, a row is named by its columns and keeps the file name
//! in a field below it, which can be edited only after Return.

use crate::sim::{
    app::{App, Carried, Command, Press, Win, shortcut},
    plain,
    shared::{Clipboard, Disk, Facts, Shared, item, leaf, parent},
    ui::{Node, Ui, button, field, popup, row, text},
};

const PLACES: &[(&str, &str)] = &[
    ("AirDrop", ""),
    ("Recents", ""),
    ("Applications", "/Applications"),
    ("Desktop", "~/Desktop"),
    ("Documents", "~/Documents"),
    ("Downloads", "~/Downloads"),
    ("Pictures", "~/Pictures"),
    ("noa", "~"),
    ("iCloud Drive", ""),
    ("Shared", ""),
    ("Macintosh HD", ""),
    ("Network", ""),
    ("Red", ""),
    ("Orange", ""),
    ("Yellow", ""),
    ("Green", ""),
    ("Blue", ""),
    ("Purple", ""),
    ("Grey", ""),
    ("All Tags…", ""),
];

pub fn seed(d: &mut Disk) {
    for f in [
        "~",
        "~/Desktop",
        "~/Documents",
        "~/Downloads",
        "~/Pictures",
        "~/.Trash",
        "/Applications",
        "~/Documents/Invoices",
        "~/Documents/Contracts",
        "~/Documents/School",
        "~/Documents/Harbour Works",
        "~/Downloads/Fonts",
        "~/Pictures/2025",
        "~/Pictures/2026",
    ] {
        d.add_folder(f);
    }
    for (path, size) in [
        ("~/Desktop/Screenshot 2026-12-01.png", "1.4 MB"),
        ("~/Desktop/Screenshot 2026-12-09.png", "980 KB"),
        ("~/Desktop/packing list.txt", "2 KB"),
        ("~/Desktop/seating plan.key", "6.1 MB"),
        ("~/Documents/Q3 report.pdf", "1.2 MB"),
        ("~/Documents/Q3 report draft.docx", "310 KB"),
        ("~/Documents/Q2 report.pdf", "1.1 MB"),
        ("~/Documents/Budget 2026.xlsx", "88 KB"),
        ("~/Documents/Budget 2027.xlsx", "91 KB"),
        ("~/Documents/CV Noa Adler.pdf", "140 KB"),
        ("~/Documents/Insurance.pdf", "420 KB"),
        ("~/Documents/Recipes.txt", "12 KB"),
        ("~/Documents/Meeting notes.md", "9 KB"),
        ("~/Documents/Wedding speech.docx", "36 KB"),
        ("~/Documents/Invoices/2025-11 Nordlicht.pdf", "77 KB"),
        ("~/Documents/Invoices/2025-12 Kranich.pdf", "81 KB"),
        ("~/Documents/Contracts/Office lease.pdf", "640 KB"),
        ("~/Documents/Contracts/Phone.pdf", "210 KB"),
        ("~/Documents/School/Timetable.pdf", "95 KB"),
        ("~/Documents/Harbour Works/Floor plan.pdf", "3.2 MB"),
        ("~/Downloads/scan0041.pdf", "310 KB"),
        ("~/Downloads/scan0042.pdf", "240 KB"),
        ("~/Downloads/scan0043.pdf", "254 KB"),
        ("~/Downloads/invoice nordlicht october.pdf", "82 KB"),
        ("~/Downloads/invoice kranich october.pdf", "79 KB"),
        ("~/Downloads/invoice halden october.pdf", "90 KB"),
        ("~/Downloads/boarding pass.pdf", "120 KB"),
        ("~/Downloads/kettle manual.pdf", "2.6 MB"),
        ("~/Downloads/Sketchpad 4.2.dmg", "88 MB"),
        ("~/Downloads/holiday-photos.zip", "412 MB"),
        ("~/Downloads/participants.csv", "14 KB"),
        ("~/Downloads/logo-final.png", "220 KB"),
        ("~/Downloads/logo-final-2.png", "224 KB"),
        ("~/Downloads/IMG_2204.jpg", "3.1 MB"),
        ("~/Downloads/IMG_2205.jpg", "3.0 MB"),
        ("~/Downloads/IMG_2206.jpg", "2.9 MB"),
        ("~/Downloads/webinar.mov", "96 MB"),
        ("~/Downloads/menu.pdf", "180 KB"),
        ("~/Downloads/Fonts/Harbour Sans.zip", "4 MB"),
        ("~/Pictures/2026/beach.jpg", "4.4 MB"),
        ("~/Pictures/2026/harbour.jpg", "4.0 MB"),
    ] {
        d.add(path, size, "14 December 2026 at 09:12");
    }
    // What piles up over the years.
    for i in 1..=36 {
        let (name, size) = match i % 6 {
            0 => (format!("receipt-{}.pdf", 4100 + i * 7), "58 KB"),
            1 => (format!("IMG_{}.jpg", 2210 + i), "2.7 MB"),
            2 => (format!("export ({i}).csv"), "31 KB"),
            3 => (format!("Presentation {i}.key"), "8.8 MB"),
            4 => (format!("statement-2025-{:02}.pdf", i % 12 + 1), "102 KB"),
            _ => (format!("unnamed-{i}.png"), "340 KB"),
        };
        let day = i % 28 + 1;
        d.add(
            &format!("~/Downloads/{name}"),
            size,
            &format!("{day} March 2025 at 16:40"),
        );
    }
}

#[derive(Clone, Debug)]
struct Renaming {
    path: String,
    text: String,
}

#[derive(Clone, Debug)]
pub struct Finder {
    pub folder: String,
    pub selected: Vec<String>,
    renaming: Option<Renaming>,
    search: String,
    before: Vec<String>,
    open: bool,
}

impl Default for Finder {
    fn default() -> Self {
        Self {
            folder: "~".into(),
            selected: Vec::new(),
            renaming: None,
            search: String::new(),
            before: Vec::new(),
            open: true,
        }
    }
}

impl Finder {
    pub fn go(&mut self, folder: &str) {
        let left = std::mem::replace(&mut self.folder, folder.into());
        self.before.push(left);
        self.selected.clear();
        self.renaming = None;
        self.search.clear();
    }

    fn listed(&self, disk: &Disk) -> Vec<String> {
        let wanted = plain(&self.search);
        if wanted.is_empty() {
            let inside = disk.list(&self.folder);
            let shown = inside
                .into_iter()
                .filter(|(p, _)| !leaf(p).starts_with('.'));
            return shown.map(|(p, _)| p.clone()).collect();
        }
        let hit = |p: &&String| plain(leaf(p)).contains(&wanted) && !p.contains("/.Trash/");
        disk.files.keys().filter(hit).cloned().collect()
    }

    fn open(&mut self, path: &str, sh: &mut Shared) {
        if sh.disk.files.get(path).is_some_and(|f| f.folder) {
            self.go(path);
        }
    }

    fn rename(&mut self, path: &str, sh: &mut Shared) {
        self.selected = vec![path.into()];
        self.renaming = Some(Renaming {
            path: path.into(),
            text: leaf(path).into(),
        });
        sh.focus(format!("name:{path}"));
        // As in the real one, where typing replaces the name at once.
        sh.selects_all = true;
    }

    fn finish_rename(&mut self, sh: &mut Shared) {
        let Some(r) = self.renaming.take() else {
            return;
        };
        let mut name = r.text.trim().replace('/', ":");
        // Finder keeps the ending when only the name was typed.
        if let Some((_, ending)) = leaf(&r.path).rsplit_once('.')
            && !name
                .to_lowercase()
                .ends_with(&format!(".{}", ending.to_lowercase()))
        {
            name = format!("{name}.{ending}");
        }
        let to = format!("{}/{name}", parent(&r.path));
        if !r.text.trim().is_empty() && sh.disk.relocate(&r.path, &to) {
            self.selected = vec![to];
        }
        sh.focus("list");
    }

    fn new_folder(&mut self, sh: &mut Shared) {
        let path = sh.disk.free_name(&self.folder, "untitled folder");
        sh.disk.add_folder(&path);
        self.rename(&path, sh);
    }

    fn paste(&mut self, moving: bool, sh: &mut Shared) {
        let Clipboard::Files(files) = sh.clipboard.clone() else {
            return;
        };
        self.selected.clear();
        for f in files {
            let to = format!("{}/{}", self.folder, leaf(&f));
            if moving {
                sh.disk.relocate(&f, &to);
            } else if let Some(file) = sh.disk.files.get(&f).cloned() {
                let to = if sh.disk.has(&to) {
                    sh.disk
                        .free_name(&self.folder, &format!("{} copy", leaf(&f)))
                } else {
                    to
                };
                sh.disk.files.insert(to, file);
            }
        }
        if moving {
            sh.clipboard = Clipboard::Empty;
        }
    }

    fn step(&mut self, down: bool, extend: bool, disk: &Disk) {
        let listed = self.listed(disk);
        let at = self
            .selected
            .last()
            .and_then(|s| listed.iter().position(|p| p == s));
        let next = match (at, down) {
            (None, _) => 0,
            (Some(i), true) => i + 1,
            (Some(i), false) => i.saturating_sub(1),
        };
        if let Some(p) = listed.get(next).filter(|p| !self.selected.contains(p)) {
            if !extend {
                self.selected.clear();
            }
            self.selected.push(p.clone());
        }
    }
}

impl App for Finder {
    fn windows(&self) -> Vec<Win> {
        let title = match self.folder.as_str() {
            "~" => "noa",
            f => leaf(f),
        };
        let title = if self.search.is_empty() {
            title.to_string()
        } else {
            format!("Searching “{title}”")
        };
        let main = Win::new("main", title, [140.0, 80.0, 1040.0, 740.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, sh: &Shared) {
        let none = self.selected.is_empty();
        ui.bar(Some("toolbar"), 220.0, 8.0, 800.0);
        ui.add(button("back", "Back").off(self.before.is_empty()));
        ui.add(button("forward", "Forward").off(true));
        ui.add(popup("", "View", "List"));
        ui.add(popup("", "Group", "None"));
        ui.add(button("", "Share").off(none));
        ui.add(button("", "Edit Tags").off(none));
        ui.add(popup("", "Action", ""));
        ui.add(field("search", "Search", self.search.clone()));

        ui.area(Some("outline \"Sidebar\""), [0.0, 50.0, 200.0, 690.0], 24.0);
        for (name, path) in PLACES {
            let on = !path.is_empty() && self.folder == *path;
            ui.add(row(format!("place:{path}"), *name).selected(on));
        }

        ui.bar(Some("outline \"List\""), 210.0, 50.0, 820.0);
        for name in ["Name", "Date Modified", "Size", "Kind"] {
            ui.add(button("", name));
        }
        ui.area(Some("outline \"List\""), [210.0, 80.0, 820.0, 620.0], 20.0);
        for path in self.listed(&sh.disk) {
            let Some(f) = sh.disk.files.get(&path) else {
                continue;
            };
            let columns = format!("{} {} {}", f.modified, f.size, f.kind);
            let on = self.selected.contains(&path);
            ui.add(row(format!("item:{path}"), columns).selected(on));
            let editing = self.renaming.as_ref().filter(|r| r.path == path);
            let name = editing.map_or(leaf(&path), |r| r.text.as_str());
            let name = field(format!("name:{path}"), "", name).locked(editing.is_none());
            ui.beside(name.inside());
            if f.folder {
                let mut arrow = Node::new("disclosure", "", "").inside();
                arrow.states.expanded = Some(false);
                ui.beside(arrow);
            }
        }
        ui.bar(None, 210.0, 708.0, 800.0);
        ui.add(text(format!(
            "{} items, 214.6 GB available",
            self.listed(&sh.disk).len()
        )));
    }

    fn press(&mut self, _: &str, key: &str, how: Press, sh: &mut Shared) {
        if let Some(path) = key
            .strip_prefix("item:")
            .or_else(|| key.strip_prefix("name:"))
        {
            if self.renaming.as_ref().is_some_and(|r| r.path == path) {
                return;
            }
            self.finish_rename(sh);
            if !sh.disk.has(path) {
                return;
            }
            if !(how == Press::Right && self.selected.iter().any(|p| p == path)) {
                self.selected = vec![path.into()];
            }
            sh.focus("list");
            match how {
                Press::Once => {}
                Press::Twice => self.open(path, sh),
                Press::Right => {
                    sh.menu = Some(
                        [
                            ("open", "Open"),
                            ("trash", "Move to Bin"),
                            ("info", "Get Info"),
                            ("rename", "Rename"),
                            ("copy", "Copy"),
                            ("share", "Share…"),
                        ]
                        .map(|(k, l)| item(k, l))
                        .into(),
                    );
                }
            }
            return;
        }
        if let Some(path) = key.strip_prefix("place:") {
            if !path.is_empty() {
                self.go(path);
            }
            return;
        }
        let first = self.selected.first().cloned();
        match (key, first) {
            ("back", _) => {
                if let Some(f) = self.before.pop() {
                    self.go(&f);
                    self.before.pop();
                }
            }
            ("open", Some(p)) => self.open(&p, sh),
            ("rename", Some(p)) => self.rename(&p, sh),
            ("trash", _) => {
                self.shortcut("", "", "cmd+delete", sh);
            }
            ("copy", _) => {
                self.shortcut("", "", "cmd+c", sh);
            }
            _ => {}
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if key == "search" {
            self.search = text.into();
            self.selected.clear();
        } else if let Some(r) = &mut self.renaming {
            r.text = text.into();
        }
    }

    fn shortcut(&mut self, _: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        if self.renaming.is_some() {
            match keys {
                "return" | "tab" => self.finish_rename(sh),
                "escape" => self.renaming = None,
                _ => return false,
            }
            return true;
        }
        let first = self.selected.first().cloned();
        match keys {
            "return" if focus == "search" => {}
            "return" => {
                if let Some(p) = first {
                    self.rename(&p, sh);
                }
            }
            "cmd+down" | "cmd+o" => {
                if let Some(p) = first {
                    self.open(&p, sh);
                }
            }
            "cmd+up" => {
                let up = parent(&self.folder).to_string();
                if !up.is_empty() {
                    self.go(&up);
                }
            }
            "cmd+[" => self.press("", "back", Press::Once, sh),
            "down" | "up" => self.step(keys == "down", false, &sh.disk),
            "shift+down" | "shift+up" => self.step(keys == "shift+down", true, &sh.disk),
            "cmd+a" => self.selected = self.listed(&sh.disk),
            "cmd+c" if first.is_some() => {
                sh.clipboard = Clipboard::Files(self.selected.clone());
            }
            "cmd+v" => self.paste(false, sh),
            "opt+cmd+v" => self.paste(true, sh),
            "cmd+delete" => {
                for p in std::mem::take(&mut self.selected) {
                    sh.disk.trash(&p);
                }
            }
            "shift+cmd+n" => self.new_folder(sh),
            "opt+cmd+l" => self.go("~/Downloads"),
            "shift+cmd+o" => self.go("~/Documents"),
            "shift+cmd+d" => self.go("~/Desktop"),
            "shift+cmd+h" => self.go("~"),
            "cmd+f" => sh.focus("search"),
            "escape" => self.search.clear(),
            "cmd+w" => self.open = false,
            "cmd+n" => self.open = true,
            _ => return false,
        }
        true
    }

    fn take(&self, _: &str, key: &str) -> Option<Carried> {
        let path = key
            .strip_prefix("item:")
            .or_else(|| key.strip_prefix("name:"))?;
        if self.renaming.as_ref().is_some_and(|r| r.path == path) {
            return None;
        }
        // Whatever is selected together comes along.
        Some(Carried::Files(if self.selected.iter().any(|p| p == path) {
            self.selected.clone()
        } else {
            vec![path.into()]
        }))
    }

    fn land(&mut self, _: &str, key: &str, what: &Carried, sh: &mut Shared) -> bool {
        let Carried::Files(files) = what else {
            return false;
        };
        let folder = ["item:", "name:", "place:"]
            .iter()
            .find_map(|p| key.strip_prefix(p))
            .filter(|f| sh.disk.files.get(*f).is_some_and(|f| f.folder));
        let Some(folder) = folder else {
            return false;
        };
        let moved = files.iter().filter(|f| {
            let to = format!("{folder}/{}", leaf(f));
            sh.disk.relocate(f, &to)
        });
        let is_done = moved.count() > 0;
        self.selected.retain(|p| sh.disk.has(p));
        is_done
    }

    fn commands(&self) -> Vec<Command> {
        let mut all = vec![
            shortcut("File>New Finder Window", "cmd+n"),
            shortcut("File>New Folder", "shift+cmd+n"),
            shortcut("File>Open", "cmd+o"),
            shortcut("File>Rename", "return"),
            shortcut("File>Move to Bin", "cmd+delete"),
            shortcut("File>Move to Trash", "cmd+delete"),
            shortcut("File>Close Window", "cmd+w"),
            shortcut("Edit>Copy", "cmd+c"),
            shortcut("Edit>Paste", "cmd+v"),
            shortcut("Edit>Move Item Here", "opt+cmd+v"),
            shortcut("Edit>Move Items Here", "opt+cmd+v"),
            shortcut("Edit>Select All", "cmd+a"),
            shortcut("Go>Back", "cmd+["),
            shortcut("Go>Enclosing Folder", "cmd+up"),
            shortcut("Go>Downloads", "opt+cmd+l"),
            shortcut("Go>Documents", "shift+cmd+o"),
            shortcut("Go>Desktop", "shift+cmd+d"),
            shortcut("Go>Home", "shift+cmd+h"),
        ];
        let has_selection = !self.selected.is_empty();
        for c in &mut all {
            if matches!(
                c.path,
                "File>Rename" | "File>Move to Bin" | "File>Open" | "Edit>Copy"
            ) {
                c.enabled = has_selection;
            }
        }
        all
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    // The files themselves are listed by the disk.
    fn facts(&self, _: &mut Facts) {}
}
