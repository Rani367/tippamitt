//! Reminders: a few lists, and rows that are written by typing and Return.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    plain,
    shared::{Facts, Shared},
    ui::{Ui, button, checkbox, field, heading, row},
};

const LISTS: &[&str] = &["Reminders", "Packing", "Home", "Work"];

#[derive(Clone, Debug)]
pub struct Todo {
    id: u32,
    pub list: String,
    pub title: String,
    pub done: bool,
}

#[derive(Clone, Debug)]
pub struct Reminders {
    pub todos: Vec<Todo>,
    shown: String,
    /// The one that is being written.
    editing: Option<u32>,
    open: bool,
    next: u32,
}

impl Default for Reminders {
    fn default() -> Self {
        Self::new()
    }
}

impl Reminders {
    pub fn new() -> Self {
        let mut r = Self {
            todos: Vec::new(),
            shown: "Reminders".into(),
            editing: None,
            open: true,
            next: 0,
        };
        for (list, title) in [
            ("Reminders", "Call the plumber"),
            ("Packing", "Rain jacket"),
            ("Packing", "Sun cream"),
            ("Home", "New bulb for the hall"),
            ("Work", "Expenses for November"),
        ] {
            r.add(list, title);
        }
        r
    }

    fn add(&mut self, list: &str, title: &str) -> u32 {
        self.next += 1;
        self.todos.push(Todo {
            id: self.next,
            list: list.into(),
            title: title.into(),
            done: false,
        });
        self.next
    }

    /// What a list holds, in lower case. The empty line that is ready for the next one is no entry.
    pub fn on(&self, list: &str) -> Vec<String> {
        let is_entry = |t: &&Todo| t.list == list && !t.title.trim().is_empty();
        let mine = self.todos.iter().filter(is_entry);
        mine.map(|t| plain(&t.title)).collect()
    }

    fn write_new(&mut self, sh: &mut Shared) {
        let list = self.shown.clone();
        self.editing = Some(self.add(&list, ""));
        sh.focus("title");
    }

    /// Whatever was left empty is gone.
    fn finish(&mut self) -> bool {
        let was_empty = |t: &Todo| t.title.trim().is_empty();
        let is_done = self.editing.take().is_some() && !self.todos.last().is_some_and(was_empty);
        self.todos.retain(|t| !was_empty(t));
        is_done
    }
}

impl App for Reminders {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", self.shown.clone(), [180.0, 80.0, 900.0, 640.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 240.0, 8.0, 640.0);
        ui.add(button("new", "New Reminder"));
        ui.add(button("", "Share"));
        ui.area(Some("outline \"Lists\""), [0.0, 50.0, 210.0, 580.0], 28.0);
        for list in LISTS {
            ui.add(row(format!("list:{list}"), *list).selected(self.shown == *list));
        }
        ui.area(
            Some("table \"Reminders\""),
            [220.0, 50.0, 660.0, 580.0],
            32.0,
        );
        ui.add(heading(self.shown.clone()));
        for t in self.todos.iter().filter(|t| t.list == self.shown) {
            if self.editing == Some(t.id) {
                ui.add(field("title", "", t.title.clone()));
            } else {
                ui.add(row(format!("todo:{}", t.id), t.title.clone()));
                ui.beside(checkbox(format!("done:{}", t.id), "Completed", t.done).inside());
            }
        }
    }

    fn press(&mut self, _: &str, key: &str, _: Press, sh: &mut Shared) {
        if key == "title" {
            return;
        }
        self.finish();
        if let Some(list) = key.strip_prefix("list:") {
            self.shown = list.into();
        } else if let Some(id) = key
            .strip_prefix("done:")
            .and_then(|i| i.parse::<u32>().ok())
        {
            if let Some(t) = self.todos.iter_mut().find(|t| t.id == id) {
                t.done = !t.done;
            }
        } else if key == "new" {
            self.write_new(sh);
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        let editing = self.editing;
        if key == "title"
            && let Some(t) = self.todos.iter_mut().find(|t| Some(t.id) == editing)
        {
            t.title = text.into();
        }
    }

    fn shortcut(&mut self, _: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "cmd+n" => {
                self.finish();
                self.write_new(sh);
            }
            // As in the real one, the next line is ready at once.
            "return" if focus == "title" && self.finish() => self.write_new(sh),
            "return" | "escape" => {
                self.finish();
                sh.focus("");
            }
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("File>New Reminder", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for t in self.todos.iter().filter(|t| !t.title.trim().is_empty()) {
            let done = if t.done { " (done)" } else { "" };
            out.insert(
                format!("reminder:{}", t.id),
                format!("{}: {}{done}", t.list, t.title),
            );
        }
    }
}
