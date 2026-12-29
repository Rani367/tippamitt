//! An installed app that no task needs. It opens, and has little to offer.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    shared::{Facts, Shared},
    ui::{Ui, button, field, row, text},
};

#[derive(Clone, Debug)]
pub struct PlainApp {
    name: String,
    open: bool,
    search: String,
}

impl PlainApp {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            open: true,
            search: String::new(),
        }
    }
}

impl App for PlainApp {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", self.name.clone(), [160.0, 90.0, 900.0, 600.0]);
        self.open.then_some(main).into_iter().collect()
    }
    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 120.0, 8.0, 760.0);
        ui.add(button("", "Show Sidebar"));
        ui.add(field("search", "Search", self.search.clone()));
        ui.area(Some("outline \"Sidebar\""), [0.0, 50.0, 200.0, 550.0], 28.0);
        for name in ["All", "Recent", "Favourites", "Shared"] {
            ui.add(row("", name));
        }
        ui.area(None, [220.0, 50.0, 660.0, 550.0], 28.0);
        ui.add(text(format!("Welcome to {}", self.name)));
        ui.add(text("Nothing here yet"));
    }
    fn press(&mut self, _: &str, _: &str, _: Press, _: &mut Shared) {}
    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if key == "search" {
            self.search = text.into();
        }
    }
    fn shortcut(&mut self, _: &str, _: &str, keys: &str, _: &mut Shared) -> bool {
        if keys == "cmd+w" {
            self.open = false;
        }
        keys == "cmd+w"
    }
    fn commands(&self) -> Vec<Command> {
        vec![shortcut("File>Close", "cmd+w")]
    }
    fn reopen(&mut self) {
        self.open = true;
    }
    fn facts(&self, _: &mut Facts) {}
}
