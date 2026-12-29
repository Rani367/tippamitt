//! Contacts: a list of names and one card, which can be changed only while it is being edited.

use crate::sim::{
    app::{App, Command, Press, Win, press, shortcut},
    plain,
    shared::{Facts, Shared},
    ui::{Ui, button, field, heading, row, text},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    id: u32,
    pub name: String,
    pub phone: String,
    pub email: String,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct Contacts {
    pub people: Vec<Person>,
    shown: Option<u32>,
    /// The card as it is being written. It counts only with Done.
    editing: Option<Person>,
    /// The sheet that asks before a card is deleted.
    asks: bool,
    search: String,
    open: bool,
    next: u32,
}

impl Default for Contacts {
    fn default() -> Self {
        Self::new()
    }
}

impl Contacts {
    pub fn new() -> Self {
        let mut c = Self {
            people: Vec::new(),
            shown: None,
            editing: None,
            asks: false,
            search: String::new(),
            open: true,
            next: 0,
        };
        for (name, phone, email) in [
            ("Avi the plumber", "+972 4 555 0188", ""),
            (
                "City Library",
                "+972 4 555 0100",
                "desk@citylibrary.example",
            ),
            (
                "Dana Levi",
                "+972 54 555 0121",
                "dana.levi@harbourworks.example",
            ),
            ("Dr. Voss", "+49 30 5550133", "practice@voss.example"),
            (
                "Kindergarten",
                "+49 30 5550160",
                "office@kindergarten.example",
            ),
            ("Miriam Adler", "+49 40 5550118", "miriam@adler.example"),
            (
                "Priya Menon",
                "+44 20 5550 1470",
                "priya.menon@lanternbooks.example",
            ),
            ("Priya Nair", "+44 20 5550 1471", "priya@nairstudio.example"),
            (
                "Sam Okafor",
                "+972 54 555 0144",
                "sam.okafor@harbourworks.example",
            ),
            (
                "Samira Haddad",
                "+972 54 555 0145",
                "samira.haddad@harbourworks.example",
            ),
            (
                "Tom Becker",
                "+49 30 5550177",
                "tom.becker@harbourworks.example",
            ),
            ("Tom Beckett", "", "t.beckett@tidewater.example"),
        ] {
            c.add(name, phone, email);
        }
        c
    }

    pub fn add(&mut self, name: &str, phone: &str, email: &str) -> &mut Person {
        self.next += 1;
        self.people.push(Person {
            id: self.next,
            name: name.into(),
            phone: phone.into(),
            email: email.into(),
            note: String::new(),
        });
        let last = self.people.len() - 1;
        &mut self.people[last]
    }

    pub fn named(&self, name: &str) -> Vec<&Person> {
        let wanted = plain(name);
        let is_it = |p: &&Person| plain(&p.name) == wanted;
        self.people.iter().filter(is_it).collect()
    }

    /// The person on the card, if one is open.
    pub fn shown(&self) -> Option<&Person> {
        self.people.iter().find(|p| Some(p.id) == self.shown)
    }

    fn listed(&self) -> Vec<&Person> {
        let wanted = plain(&self.search);
        let holds = |p: &&Person| {
            let all = plain(&format!("{} {} {}", p.name, p.phone, p.email));
            wanted.split(' ').all(|w| all.contains(w))
        };
        let mut all: Vec<&Person> = self.people.iter().filter(holds).collect();
        all.sort_by_key(|p| (p.name.to_lowercase(), p.id));
        all
    }

    fn finish(&mut self) {
        let Some(new) = self.editing.take() else {
            return;
        };
        if new.name.trim().is_empty() {
            return;
        }
        self.shown = Some(new.id);
        match self.people.iter_mut().find(|p| p.id == new.id) {
            Some(old) => *old = new,
            None => self.people.push(new),
        }
    }
}

impl App for Contacts {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", "Contacts", [210.0, 100.0, 860.0, 600.0]).modal(self.asks);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.area(Some("outline \"Lists\""), [0.0, 50.0, 150.0, 540.0], 26.0);
        for list in ["All Contacts", "Work", "Family"] {
            ui.add(row("", list).selected(list == "All Contacts"));
        }
        ui.area(
            Some("table \"Contacts\""),
            [155.0, 50.0, 250.0, 540.0],
            30.0,
        );
        ui.add(field("search", "Search", self.search.clone()));
        for p in self.listed() {
            let on = self.shown == Some(p.id) && self.editing.is_none();
            ui.add(row(format!("person:{}", p.id), p.name.clone()).selected(on));
        }
        ui.area(Some("group \"Card\""), [415.0, 50.0, 430.0, 480.0], 34.0);
        if let Some(p) = &self.editing {
            ui.add(field("name", "Name", p.name.clone()));
            ui.add(field("phone", "Phone", p.phone.clone()));
            ui.add(field("email", "Email", p.email.clone()));
            ui.add_tall(field("note", "Note", p.note.clone()).multiline(), 90.0);
        } else if let Some(p) = self.shown() {
            ui.add(heading(p.name.clone()));
            for (label, value) in [("phone", &p.phone), ("email", &p.email), ("note", &p.note)] {
                if !value.is_empty() {
                    ui.add_tall(text(format!("{label} {value}")), 40.0);
                }
            }
        } else {
            ui.add(text("No Card Selected"));
        }
        ui.bar(Some("toolbar"), 420.0, 550.0, 420.0);
        ui.add(button("new", "Add Contact"));
        if self.editing.is_some() {
            ui.add(button("done", "Done"));
        } else {
            ui.add(button("edit", "Edit").off(self.shown.is_none()));
        }
        if self.asks {
            let name = self.shown().map_or("", |p| p.name.as_str());
            ui.area(Some("sheet"), [240.0, 90.0, 380.0, 150.0], 34.0);
            ui.add(text(format!("Delete the card for “{name}”?")));
            ui.add(text("It is removed from all your devices."));
            ui.add(button("delete-card", "Delete"));
            ui.add(button("keep-card", "Cancel"));
        }
    }

    fn press(&mut self, _: &str, key: &str, _: Press, sh: &mut Shared) {
        if self.asks {
            // Nothing behind the sheet can be pressed.
            if key == "delete-card" {
                let gone = self.shown.take();
                self.people.retain(|p| Some(p.id) != gone);
            }
            self.asks = !matches!(key, "delete-card" | "keep-card");
            return;
        }
        if let Some(id) = key.strip_prefix("person:").and_then(|i| i.parse().ok()) {
            self.finish();
            self.shown = Some(id);
            // The keys belong to the list now.
            sh.focus("list");
            return;
        }
        match key {
            "new" => {
                self.finish();
                self.next += 1;
                self.editing = Some(Person {
                    id: self.next,
                    ..Person::default()
                });
                sh.focus("name");
            }
            "edit" => {
                self.editing = self.shown().cloned();
                sh.focus("name");
            }
            "done" => self.finish(),
            "delete" => self.asks = self.shown.is_some() && self.editing.is_none(),
            _ => {}
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if key == "search" {
            self.search = text.into();
            return;
        }
        let Some(p) = &mut self.editing else { return };
        match key {
            "name" => p.name = text.into(),
            "phone" => p.phone = text.into(),
            "email" => p.email = text.into(),
            "note" => p.note = text.into(),
            _ => {}
        }
    }

    fn shortcut(&mut self, w: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "return" if self.asks => self.press(w, "delete-card", Press::Once, sh),
            "escape" if self.asks => self.asks = false,
            "escape" => self.editing = None,
            "return" if focus == "search" => {
                self.shown = self.listed().first().map(|p| p.id);
            }
            "cmd+n" => self.press(w, "new", Press::Once, sh),
            "cmd+l" if self.editing.is_some() => self.finish(),
            "cmd+l" => self.press(w, "edit", Press::Once, sh),
            "cmd+s" if self.editing.is_some() => self.finish(),
            "delete" | "cmd+delete" if self.editing.is_none() => {
                self.press(w, "delete", Press::Once, sh)
            }
            "cmd+f" => sh.focus("search"),
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        let mut delete = press("Edit>Delete Contact…", "delete");
        delete.enabled = self.shown.is_some() && self.editing.is_none();
        vec![
            shortcut("File>New Contact", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
            shortcut("Edit>Edit Card", "cmd+l"),
            delete,
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for p in &self.people {
            out.insert(
                format!("contact:{}", p.id),
                format!("{} | {} | {} | {}", p.name, p.phone, p.email, p.note),
            );
        }
    }
}
