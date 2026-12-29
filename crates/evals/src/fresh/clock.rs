//! Clock with its alarms. A new one is written on a sheet, and an old one is changed there.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    apps::calendar::{clock, parse_time},
    shared::{Facts, MenuItem, Shared, item},
    ui::{Node, Ui, button, field, heading, popup, row, switch, text},
};

const TABS: [&str; 4] = ["World Clock", "Alarms", "Stopwatch", "Timers"];
pub const REPEATS: [&str; 4] = ["Never", "Every day", "Weekdays", "Weekends"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    id: u32,
    /// Minutes since midnight.
    pub at: u32,
    pub label: String,
    pub repeat: usize,
    pub is_on: bool,
}

/// The sheet, with the time as it was typed.
#[derive(Clone, Debug)]
struct Sheet {
    alarm: Alarm,
    typed: String,
    is_new: bool,
}

#[derive(Clone, Debug)]
pub struct Clock {
    pub alarms: Vec<Alarm>,
    tab: usize,
    sheet: Option<Sheet>,
    open: bool,
    next: u32,
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock {
    pub fn new() -> Self {
        let mut c = Self {
            alarms: Vec::new(),
            tab: 1,
            sheet: None,
            open: true,
            next: 0,
        };
        for (at, label, repeat, is_on) in [
            (6 * 60 + 15, "Swimming", 0, false),
            (6 * 60 + 45, "Early shift", 2, false),
            (7 * 60 + 30, "Wake up", 2, true),
            (9 * 60, "Lazy Sunday", 3, true),
            (18 * 60 + 45, "Pick up Lena", 0, false),
        ] {
            let mut a = c.fresh(at, label);
            (a.repeat, a.is_on) = (repeat, is_on);
            c.alarms.push(a);
        }
        c
    }

    fn fresh(&mut self, at: u32, label: &str) -> Alarm {
        self.next += 1;
        Alarm {
            id: self.next,
            at,
            label: label.into(),
            repeat: 0,
            is_on: true,
        }
    }

    pub fn labelled(&self, label: &str) -> Vec<&Alarm> {
        let is_it = |a: &&Alarm| crate::sim::plain(&a.label) == crate::sim::plain(label);
        self.alarms.iter().filter(is_it).collect()
    }

    fn save(&mut self) {
        let Some(mut s) = self.sheet.take() else {
            return;
        };
        let Some(at) = parse_time(&s.typed) else {
            // The real one does not accept it either.
            self.sheet = Some(s);
            return;
        };
        s.alarm.at = at;
        s.alarm.is_on = true;
        match self.alarms.iter_mut().find(|a| a.id == s.alarm.id) {
            Some(old) => *old = s.alarm,
            None => self.alarms.push(s.alarm),
        }
    }

    fn change(&mut self, alarm: Alarm, is_new: bool, sh: &mut Shared) {
        self.sheet = Some(Sheet {
            typed: clock(alarm.at),
            alarm,
            is_new,
        });
        sh.focus("time");
    }
}

impl App for Clock {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", TABS[self.tab], [250.0, 90.0, 720.0, 560.0])
            .modal(self.sheet.is_some());
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 110.0, 8.0, 560.0);
        for (i, name) in TABS.iter().enumerate() {
            let mut n = Node::new("radio", format!("tab:{i}"), *name);
            n.states.checked = Some(self.tab == i);
            ui.add(n);
        }
        ui.add(button("new", "Add Alarm").off(self.tab != 1));
        ui.area(Some("table \"Alarms\""), [20.0, 50.0, 680.0, 490.0], 44.0);
        if self.tab == 1 {
            let mut all: Vec<&Alarm> = self.alarms.iter().collect();
            all.sort_by_key(|a| (a.at, a.id));
            for a in all {
                let when = REPEATS[a.repeat % REPEATS.len()];
                let name = format!("{} {}, {when}", clock(a.at), a.label);
                ui.add(row(format!("alarm:{}", a.id), name));
                ui.beside(switch(format!("switch:{}", a.id), "On", a.is_on).inside());
            }
        } else {
            ui.add(heading(TABS[self.tab]));
            ui.add(text("Nothing here yet"));
        }
        if let Some(s) = &self.sheet {
            ui.area(Some("sheet"), [170.0, 80.0, 380.0, 330.0], 36.0);
            ui.add(heading(if s.is_new { "New Alarm" } else { "Edit Alarm" }));
            ui.add(field("time", "Time", s.typed.clone()));
            ui.add(field("label", "Label", s.alarm.label.clone()));
            let repeat = REPEATS[s.alarm.repeat % REPEATS.len()];
            ui.add(popup("repeat", "Repeat", repeat));
            ui.add(button("save", "Save"));
            ui.add(button("cancel", "Cancel"));
            if !s.is_new {
                ui.add(button("delete", "Delete Alarm"));
            }
        }
    }

    fn press(&mut self, _: &str, key: &str, how: Press, sh: &mut Shared) {
        if let Some(s) = &mut self.sheet {
            if let Some(i) = key.strip_prefix("repeat:").and_then(|i| i.parse().ok()) {
                s.alarm.repeat = i;
                return;
            }
            match key {
                "repeat" => {
                    let now = s.alarm.repeat;
                    let all = REPEATS.iter().enumerate().map(|(i, name)| MenuItem {
                        ticked: Some(i == now),
                        ..item(format!("repeat:{i}"), *name)
                    });
                    sh.menu = Some(all.collect());
                }
                "save" => self.save(),
                "cancel" => self.sheet = None,
                "delete" => {
                    let id = s.alarm.id;
                    self.alarms.retain(|a| a.id != id);
                    self.sheet = None;
                }
                _ => {}
            }
            return;
        }
        let number = |start: &str| key.strip_prefix(start).and_then(|i| i.parse::<u32>().ok());
        if let Some(i) = number("tab:") {
            self.tab = i as usize % TABS.len();
        } else if let Some(id) = number("switch:") {
            if let Some(a) = self.alarms.iter_mut().find(|a| a.id == id) {
                a.is_on = !a.is_on;
            }
        } else if let Some(id) = number("alarm:") {
            let found = self.alarms.iter().find(|a| a.id == id).cloned();
            if let Some(a) = found.filter(|_| how == Press::Twice) {
                self.change(a, false, sh);
            }
        } else if key == "new" && self.tab == 1 {
            let a = self.fresh(12 * 60, "Alarm");
            self.change(a, true, sh);
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        let Some(s) = &mut self.sheet else { return };
        match key {
            "time" => s.typed = text.into(),
            "label" => s.alarm.label = text.into(),
            _ => {}
        }
    }

    fn shortcut(&mut self, w: &str, _: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "return" if self.sheet.is_some() => self.save(),
            "escape" if self.sheet.is_some() => self.sheet = None,
            "cmd+n" => {
                self.tab = 1;
                self.press(w, "new", Press::Once, sh);
            }
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("File>New Alarm", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for a in &self.alarms {
            let is_on = if a.is_on { "on" } else { "off" };
            let repeat = REPEATS[a.repeat % REPEATS.len()];
            out.insert(
                format!("alarm:{}", a.id),
                format!("{} {} {repeat} {is_on}", clock(a.at), a.label),
            );
        }
    }
}
