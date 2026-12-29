//! An app with one window that shows what a task writes into it, and goes on changing while Tip waits: a call that has not
//! begun, a film that is being exported.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    shared::{Facts, Shared},
    ui::{Ui, button, text},
};

#[derive(Clone, Debug)]
pub struct Stand {
    name: String,
    title: String,
    lines: Vec<String>,
    /// Each with the line that takes the place of all others once it is pressed. Without one, nothing is seen to happen.
    buttons: Vec<(String, Option<String>)>,
    /// Every button that was pressed, in order.
    pub pressed: Vec<String>,
    open: bool,
}

impl Stand {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            title: name.into(),
            lines: Vec::new(),
            buttons: Vec::new(),
            pressed: Vec::new(),
            open: true,
        }
    }

    pub fn titled(&mut self, title: &str) -> &mut Self {
        self.title = title.into();
        self
    }

    /// These lines, and none of those before.
    pub fn says(&mut self, lines: &[&str]) -> &mut Self {
        self.lines = lines.iter().map(|l| (*l).into()).collect();
        self
    }

    /// One more button that leads nowhere.
    pub fn with(&mut self, button: &str) -> &mut Self {
        self.buttons.push((button.into(), None));
        self
    }

    /// One more button, and what the window says once it has been pressed.
    pub fn offers(&mut self, button: &str, then: &str) -> &mut Self {
        self.buttons.push((button.into(), Some(then.into())));
        self
    }
}

impl App for Stand {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", self.title.clone(), [240.0, 110.0, 820.0, 520.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.area(Some("group \"Status\""), [40.0, 60.0, 740.0, 300.0], 30.0);
        for line in &self.lines {
            ui.add(text(line.clone()));
        }
        ui.bar(Some("toolbar"), 40.0, 440.0, 740.0);
        for (name, _) in &self.buttons {
            ui.add(button(name.clone(), name.clone()));
        }
    }

    fn press(&mut self, _: &str, key: &str, _: Press, _: &mut Shared) {
        let Some(at) = self.buttons.iter().position(|(name, _)| name == key) else {
            return;
        };
        self.pressed.push(key.into());
        if let Some(then) = self.buttons[at].1.take() {
            self.lines = vec![then];
            self.buttons.remove(at);
        }
    }

    fn write(&mut self, _: &str, _: &str, _: &str, _: &mut Shared) {}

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

    fn facts(&self, out: &mut Facts) {
        for (i, name) in self.pressed.iter().enumerate() {
            out.insert(format!("pressed:{}:{i}", self.name), name.clone());
        }
    }
}
