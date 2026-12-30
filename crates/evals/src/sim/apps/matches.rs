//! Chess as a club uses it: games that are planned, in a few lists, each with a form for its day and its times. The form
//! is of the stubborn kind. It takes a day in one way of writing it only, an end that comes after the beginning, and a
//! value counts only once the tab key or Return has confirmed it. Whatever is not confirmed is gone as soon as anything
//! else is touched.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    apps::calendar::clock,
    plain,
    shared::{Facts, Shared, item},
    ui::{Ui, button, field, heading, popup, row},
};
use chrono::NaiveDate;

pub const LISTS: &[&str] = &["Club", "League", "Friends"];
const NEW: &str = "New Match";
const WAY: &str = "%d/%m/%Y";

#[derive(Clone, Debug)]
pub struct Match {
    id: u32,
    pub name: String,
    pub list: String,
    pub day: NaiveDate,
    /// Minutes since midnight.
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug)]
pub struct Matches {
    pub all: Vec<Match>,
    shown: String,
    selected: Option<u32>,
    /// Shown in the form.
    opened: Option<u32>,
    /// What stands in a field of the form and has not been confirmed.
    draft: Option<(String, String)>,
    today: NaiveDate,
    open: bool,
    next: u32,
}

fn minutes(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

impl Matches {
    pub fn new(today: NaiveDate) -> Self {
        let mut c = Self {
            all: Vec::new(),
            shown: LISTS[0].into(),
            selected: None,
            opened: None,
            draft: None,
            today,
            open: true,
            next: 0,
        };
        for (list, name, day, start) in [
            ("Club", "Open evening", 3, 19),
            ("Club", "Game against Ines", 6, 18),
            ("Club", "Endgame practice", 9, 17),
            ("League", "Harbour Rooks at home", 5, 14),
            ("League", "North Pawns away", 12, 14),
            ("Friends", "Rematch with Omar", 2, 20),
        ] {
            let day = today + chrono::Days::new(day);
            c.add(list, name, day, start * 60);
        }
        c
    }

    fn add(&mut self, list: &str, name: &str, day: NaiveDate, start: u32) -> u32 {
        self.next += 1;
        self.all.push(Match {
            id: self.next,
            name: name.into(),
            list: list.into(),
            day,
            start,
            end: start + 90,
        });
        self.next
    }

    pub fn named(&self, name: &str) -> Vec<&Match> {
        let wanted = plain(name);
        self.all
            .iter()
            .filter(|m| plain(&m.name) == wanted)
            .collect()
    }

    fn opened(&mut self) -> Option<&mut Match> {
        let id = self.opened;
        self.all.iter_mut().find(|m| Some(m.id) == id)
    }

    /// The tab key and Return keep what was typed, if the field accepts it.
    fn confirm(&mut self) {
        let Some((key, text)) = self.draft.take() else {
            return;
        };
        let Some(m) = self.opened() else {
            return;
        };
        match key.as_str() {
            "day" => m.day = NaiveDate::parse_from_str(text.trim(), WAY).unwrap_or(m.day),
            "start" => {
                if let Some(t) = minutes(&text) {
                    (m.start, m.end) = (t, t + (m.end - m.start));
                }
            }
            "end" => m.end = minutes(&text).filter(|t| *t > m.start).unwrap_or(m.end),
            _ => {}
        }
    }

    fn inspect(&mut self, id: u32, sh: &mut Shared) {
        (self.selected, self.opened) = (Some(id), Some(id));
        sh.focus("name");
    }

    fn draw_form(&self, m: &Match, ui: &mut Ui<'_>) {
        let named = |key: &str, name: &str, value: String| {
            let draft = self.draft.as_ref().filter(|(k, _)| k == key);
            field(key, name, draft.map_or(value, |(_, text)| text.clone()))
        };
        ui.area(Some("group \"Match\""), [560.0, 90.0, 300.0, 300.0], 34.0);
        ui.add(field("name", "Name", m.name.clone()));
        ui.add(named("day", "Day", m.day.format(WAY).to_string()));
        ui.add(named("start", "Begins", clock(m.start)));
        ui.add(named("end", "Ends", clock(m.end)));
        ui.add(popup("list", "List", m.list.clone()));
    }
}

impl App for Matches {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", self.shown.clone(), [160.0, 70.0, 900.0, 600.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 240.0, 8.0, 600.0);
        ui.add(button("new", NEW));
        ui.add(button("", "Share"));
        ui.area(Some("outline \"Sidebar\""), [0.0, 50.0, 200.0, 540.0], 28.0);
        for list in LISTS {
            ui.add(row(format!("list:{list}"), *list).selected(self.shown == *list));
        }
        ui.area(Some("table \"Matches\""), [210.0, 50.0, 340.0, 540.0], 32.0);
        ui.add(heading(self.shown.clone()));
        for m in self.all.iter().filter(|m| m.list == self.shown) {
            let when = format!(
                "{} {} to {}",
                m.day.format(WAY),
                clock(m.start),
                clock(m.end)
            );
            let line = row(format!("match:{}", m.id), format!("{} {when}", m.name));
            ui.add(line.selected(self.selected == Some(m.id)));
        }
        if let Some(m) = self.all.iter().find(|m| Some(m.id) == self.opened) {
            self.draw_form(m, ui);
        }
    }

    fn press(&mut self, _: &str, key: &str, how: Press, sh: &mut Shared) {
        self.draft = None;
        if let Some(list) = key.strip_prefix("list:") {
            self.shown = list.into();
            (self.selected, self.opened) = (None, None);
        } else if let Some(id) = key.strip_prefix("match:").and_then(|i| i.parse().ok()) {
            (self.selected, self.opened) = (Some(id), None);
            sh.focus("table");
            if how == Press::Twice {
                self.inspect(id, sh);
            }
        } else if let Some(list) = key.strip_prefix("into:") {
            if let Some(m) = self.opened() {
                m.list = list.into();
            }
        } else if key == "list" {
            sh.menu = Some(
                LISTS
                    .iter()
                    .map(|l| item(format!("into:{l}"), *l))
                    .collect(),
            );
        } else if key == "new" {
            let list = self.shown.clone();
            let id = self.add(&list, NEW, self.today, 12 * 60);
            self.inspect(id, sh);
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        self.draft = None;
        if key == "name" {
            if let Some(m) = self.opened() {
                m.name = text.into();
            }
            return;
        }
        // What can never be right is not even shown.
        let is_day = key == "day" && NaiveDate::parse_from_str(text.trim(), WAY).is_ok();
        let begins = self.opened().map_or(0, |m| m.start);
        let is_time = minutes(text).is_some_and(|t| key == "start" || (key == "end" && t > begins));
        if is_day || is_time {
            self.draft = Some((key.into(), text.into()));
        }
    }

    fn shortcut(&mut self, window: &str, _: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "tab" => {
                self.confirm();
                // Going on to the next field is up to the system.
                return false;
            }
            "return" => {
                self.confirm();
                self.opened = None;
                sh.focus("table");
            }
            "escape" => {
                (self.draft, self.opened) = (None, None);
                sh.focus("table");
            }
            "cmd+n" => self.press(window, "new", Press::Once, sh),
            "delete" | "cmd+delete" if self.opened.is_none() => {
                let gone = self.selected.take();
                self.all.retain(|m| Some(m.id) != gone);
            }
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        let mut delete = shortcut("Edit>Delete", "delete");
        delete.enabled = self.selected.is_some() && self.opened.is_none();
        vec![
            shortcut("File>New Match", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
            delete,
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for m in &self.all {
            let when = format!("{} {}-{}", m.day, clock(m.start), clock(m.end));
            out.insert(
                format!("match:{}", m.id),
                format!("{}: {} {when}", m.list, m.name),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_counts_once_it_is_confirmed_and_only_if_it_fits() {
        let today = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
        let (mut c, mut sh) = (Matches::new(today), Shared::new(today));
        c.press("main", "new", Press::Once, &mut sh);
        let now = |c: &Matches| c.all.last().map(|m| (m.day, m.start, m.end)).unwrap();
        c.write("main", "start", "18:30", &mut sh);
        c.write("main", "end", "20:15", &mut sh);
        assert_eq!(now(&c), (today, 720, 810), "nothing was confirmed");
        for (key, text) in [
            ("start", "18:30"),
            ("end", "20:15"),
            ("end", "18:00"),
            ("day", "2027-03-09"),
        ] {
            c.write("main", key, text, &mut sh);
            assert!(!c.shortcut("main", key, "tab", &mut sh));
        }
        assert_eq!(now(&c), (today, 1_110, 1_215));
        c.write("main", "day", "09/03/2027", &mut sh);
        c.shortcut("main", "day", "return", &mut sh);
        assert_eq!(now(&c).0.format("%-d").to_string(), "9");
    }
}
