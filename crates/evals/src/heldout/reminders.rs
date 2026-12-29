//! Reminders: smart lists, the person's own lists, titles that are edited in their rows, and a
//! popover with the details of one reminder.

use crate::sim::{
    app::{App, Command, Press, Win, press, shortcut},
    apps::calendar::{clock, parse_day, parse_time},
    plain,
    shared::{Facts, Shared, item},
    ui::{Ui, button, checkbox, field, heading, image, popup, row, text},
};
use chrono::{Days, NaiveDate};

const PRIORITIES: &[&str] = &["None", "Low", "Medium", "High"];
const NOON: u32 = 12 * 60;

#[derive(Clone, Debug)]
pub struct Reminder {
    pub id: u32,
    pub title: String,
    pub notes: String,
    /// The number of its list.
    list: u32,
    pub day: Option<NaiveDate>,
    /// Minutes since midnight.
    pub time: Option<u32>,
    pub flagged: bool,
    pub done: bool,
    priority: usize,
}

#[derive(Clone, Debug)]
struct List {
    id: u32,
    name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Today,
    Scheduled,
    All,
    Flagged,
    Completed,
    List(u32),
}

const SMART: [(Shown, &str); 5] = [
    (Shown::Today, "Today"),
    (Shown::Scheduled, "Scheduled"),
    (Shown::All, "All"),
    (Shown::Flagged, "Flagged"),
    (Shown::Completed, "Completed"),
];

#[derive(Clone, Debug)]
pub struct Reminders {
    items: Vec<Reminder>,
    lists: Vec<List>,
    shown: Shown,
    today: NaiveDate,
    selected: Option<u32>,
    /// Its title is a field in its row.
    editing: Option<u32>,
    /// Shown in the popover.
    opened: Option<u32>,
    /// The name being typed for a new list.
    naming: Option<String>,
    search: String,
    /// Ticked just now. They stay in sight until another list is shown.
    fresh: Vec<u32>,
    shows_done: bool,
    open: bool,
    next: u32,
}

impl Reminders {
    pub fn new(today: NaiveDate) -> Self {
        let mut r = Self {
            items: Vec::new(),
            lists: Vec::new(),
            shown: Shown::Today,
            today,
            selected: None,
            editing: None,
            opened: None,
            naming: None,
            search: String::new(),
            fresh: Vec::new(),
            shows_done: false,
            open: true,
            next: 0,
        };
        for (list, titles) in [
            (
                "Reminders",
                &[
                    "Renew the parking permit",
                    "Call the insurance",
                    "Thank Miriam for the book",
                    "Back up the photos",
                    "Cancel the gym trial",
                ][..],
            ),
            (
                "Errands",
                &[
                    "Buy stamps",
                    "Pick up the dry cleaning",
                    "Return the drill to Tom",
                    "Water filter for the kitchen",
                    "Birthday card for Dana",
                    "Batteries for the smoke alarm",
                ],
            ),
            (
                "Home",
                &[
                    "Sweep the balcony",
                    "Pay the water bill",
                    "Water the balcony",
                    "Change the bed linen",
                    "Descale the kettle",
                    "Fix the hallway lamp",
                    "Sort the recycling",
                    "Oil the garden gate",
                ],
            ),
            (
                "Work",
                &[
                    "Send Samira the floor plan",
                    "Expenses for November",
                    "Read the drafts",
                    "Order new badges",
                    "Tidy the shared folder",
                ],
            ),
            (
                "Holiday",
                &[
                    "Check the passports",
                    "Find the snorkels",
                    "Ask Mum to feed the cat",
                ],
            ),
        ] {
            r.add_list(list);
            for t in titles {
                r.add(list, t);
            }
        }
        let days = [None, Some(0), None, Some(2), None, None, Some(5)];
        for (i, x) in r.items.iter_mut().enumerate() {
            x.day = days[i % days.len()].map(|d| today + Days::new(d));
            x.time = x.day.filter(|_| i % 2 == 1).map(|_| 9 * 60);
        }
        for title in ["Read the drafts", "Oil the garden gate"] {
            if let Some(x) = r.items.iter_mut().find(|x| x.title == title) {
                x.done = true;
            }
        }
        r
    }

    fn add_list(&mut self, name: &str) -> u32 {
        let id = self.lists.last().map_or(1, |l| l.id + 1);
        self.lists.push(List {
            id,
            name: name.into(),
        });
        id
    }

    /// Add a reminder to a list, or to the first one if there is no list of that name.
    pub fn add(&mut self, list: &str, title: &str) -> &mut Reminder {
        let list = self.lists.iter().find(|l| l.name == list);
        let list = list.map_or(1, |l| l.id);
        self.add_to(list, title)
    }

    fn add_to(&mut self, list: u32, title: &str) -> &mut Reminder {
        self.next += 1;
        self.items.push(Reminder {
            id: self.next,
            title: title.into(),
            notes: String::new(),
            list,
            day: None,
            time: None,
            flagged: false,
            done: false,
            priority: 0,
        });
        let last = self.items.len() - 1;
        &mut self.items[last]
    }

    /// Open a list, as a person would have left it.
    pub fn show(&mut self, list: &str) {
        if let Some(l) = self.lists.iter().find(|l| l.name == list) {
            self.turn_to(Shown::List(l.id));
        }
    }

    pub fn titled(&self, title: &str) -> Vec<&Reminder> {
        let t = plain(title);
        self.items.iter().filter(|r| plain(&r.title) == t).collect()
    }

    pub fn list_of(&self, r: &Reminder) -> &str {
        self.name_of(r.list)
    }

    /// Everything in the lists of this name that has a title, or `None` unless there is exactly one such list.
    pub fn in_list(&self, name: &str) -> Option<Vec<&Reminder>> {
        let wanted = plain(name);
        let mut lists = self.lists.iter().filter(|l| plain(&l.name) == wanted);
        let id = lists.next().filter(|_| lists.next().is_none())?.id;
        let has_title = |r: &&Reminder| r.list == id && !r.title.trim().is_empty();
        Some(self.items.iter().filter(has_title).collect())
    }

    fn name_of(&self, list: u32) -> &str {
        let found = self.lists.iter().find(|l| l.id == list);
        found.map_or("", |l| l.name.as_str())
    }

    fn title(&self) -> &str {
        match self.shown {
            Shown::List(id) => self.name_of(id),
            smart => SMART
                .iter()
                .find(|(s, _)| *s == smart)
                .map_or("", |(_, name)| name),
        }
    }

    fn belongs(&self, r: &Reminder, to: Shown) -> bool {
        let is_open = !r.done || self.shows_done || self.fresh.contains(&r.id);
        match to {
            Shown::Today => is_open && r.day.is_some_and(|d| d <= self.today),
            Shown::Scheduled => is_open && r.day.is_some(),
            Shown::All => is_open,
            Shown::Flagged => is_open && r.flagged,
            Shown::Completed => r.done,
            Shown::List(id) => is_open && r.list == id,
        }
    }

    fn listed(&self) -> Vec<&Reminder> {
        let wanted = plain(&self.search);
        let hit = |r: &&Reminder| {
            if wanted.is_empty() {
                self.belongs(r, self.shown)
            } else {
                plain(&format!("{} {}", r.title, r.notes)).contains(&wanted)
            }
        };
        self.items.iter().filter(hit).collect()
    }

    fn turn_to(&mut self, shown: Shown) {
        self.shown = shown;
        self.search.clear();
        self.fresh.clear();
        self.selected = None;
        self.opened = None;
        self.finish_title();
    }

    fn edit(&mut self, id: u32, sh: &mut Shared) {
        self.selected = Some(id);
        self.editing = Some(id);
        sh.focus(format!("title:{id}"));
    }

    /// A reminder without a title goes as soon as it is left.
    fn finish_title(&mut self) {
        self.editing = None;
        self.items.retain(|r| !r.title.trim().is_empty());
    }

    fn item(&mut self, id: Option<u32>) -> Option<&mut Reminder> {
        self.items.iter_mut().find(|r| Some(r.id) == id)
    }

    fn create(&mut self, sh: &mut Shared) {
        self.finish_title();
        self.search.clear();
        self.opened = None;
        let list = match self.shown {
            Shown::List(id) => id,
            _ => 1,
        };
        let (shown, today) = (self.shown, self.today);
        let new = self.add_to(list, "");
        match shown {
            Shown::Today | Shown::Scheduled => new.day = Some(today),
            Shown::Flagged => new.flagged = true,
            _ => {}
        }
        let id = new.id;
        if shown == Shown::Completed {
            self.shown = Shown::List(list);
        }
        self.edit(id, sh);
    }

    fn tick(&mut self, id: u32) {
        if let Some(r) = self.item(Some(id)) {
            r.done = !r.done;
            if !self.fresh.contains(&id) {
                self.fresh.push(id);
            }
        }
    }

    fn inspect(&mut self, id: u32, sh: &mut Shared) {
        self.selected = Some(id);
        self.opened = Some(id);
        sh.focus("edit-title");
    }

    fn delete(&mut self) {
        let gone = self.selected.take();
        self.opened = None;
        self.items.retain(|r| Some(r.id) != gone);
    }

    fn finish_list(&mut self) {
        let Some(name) = self.naming.take() else {
            return;
        };
        if !name.trim().is_empty() {
            let id = self.add_list(name.trim());
            self.turn_to(Shown::List(id));
        }
    }

    fn due(&self, r: &Reminder) -> String {
        let Some(day) = r.day else {
            return String::new();
        };
        let day = match (day - self.today).num_days() {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            _ => day.format("%d/%m/%Y").to_string(),
        };
        r.time
            .map_or(day.clone(), |t| format!("{day}, {}", clock(t)))
    }

    fn draw_item(&self, r: &Reminder, ui: &mut Ui<'_>) {
        let edits = self.editing == Some(r.id);
        let title = if edits { "" } else { &r.title };
        let words = [title, &r.notes, &self.due(r)].join(" ");
        let line = row(format!("item:{}", r.id), plain_line(&words));
        ui.add(line.selected(self.selected == Some(r.id)));
        let first = ui.nodes.len();
        ui.beside(button(format!("details:{}", r.id), "Edit Details").inside());
        if r.flagged {
            ui.beside(image("Flagged").inside());
        }
        if edits {
            ui.beside(field(format!("title:{}", r.id), "", r.title.clone()).inside());
        }
        ui.beside(checkbox(format!("tick:{}", r.id), "Completed", r.done).inside());
        // They were placed from the right edge, and are read from the left.
        ui.nodes[first..].reverse();
    }

    fn draw_details(&self, r: &Reminder, ui: &mut Ui<'_>) {
        ui.area(Some("group \"Details\""), [470.0, 90.0, 380.0, 470.0], 34.0);
        ui.add(field("edit-title", "Title", r.title.clone()));
        let notes = field("notes", "Notes", r.notes.clone());
        ui.add_tall(notes.multiline(), 70.0);
        ui.add(field("", "Add URL", "").locked(true));
        ui.add(checkbox("on-day", "On a Day", r.day.is_some()));
        if let Some(d) = r.day {
            ui.add(field("day", "Date", d.format("%d/%m/%Y").to_string()));
        }
        ui.add(checkbox("at-time", "At a Time", r.time.is_some()));
        if let Some(t) = r.time {
            ui.add(field("time", "Time", clock(t)));
        }
        ui.add(popup("", "Repeat", "Never"));
        ui.add(checkbox("", "When Messaging a Person", false));
        ui.add(checkbox("flag", "Flag", r.flagged));
        ui.add(popup("priority", "Priority", PRIORITIES[r.priority]));
        ui.add(popup("list", "List", self.name_of(r.list)));
    }
}

/// Single spaces, and none at the ends.
fn plain_line(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl App for Reminders {
    fn windows(&self) -> Vec<Win> {
        let title = if self.search.is_empty() {
            self.title().to_string()
        } else {
            format!("Results for “{}”", self.search)
        };
        let main =
            Win::new("main", title, [150.0, 80.0, 900.0, 680.0]).modal(self.naming.is_some());
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 260.0, 8.0, 620.0);
        ui.add(button("new", "New Reminder"));
        ui.add(button("", "Share List"));
        ui.add(popup("", "View Options", ""));

        ui.area(Some("outline \"Sidebar\""), [0.0, 50.0, 230.0, 590.0], 30.0);
        ui.add(field("search", "Search", self.search.clone()));
        let count = |s: Shown| self.items.iter().filter(|r| self.belongs(r, s)).count();
        for (s, name) in SMART {
            let b = button(format!("smart:{name}"), format!("{name}, {}", count(s)));
            ui.add(b.selected(self.shown == s));
        }
        ui.add(heading("My Lists"));
        for l in &self.lists {
            let s = Shown::List(l.id);
            let name = format!("{} {}", l.name, count(s));
            ui.add(row(format!("list:{}", l.id), name).selected(self.shown == s));
        }
        ui.bar(None, 8.0, 646.0, 200.0);
        ui.add(button("new-list", "Add List"));

        ui.area(
            Some("table \"Reminders\""),
            [240.0, 50.0, 640.0, 610.0],
            36.0,
        );
        let listed = self.listed();
        ui.add(heading(self.title()));
        if listed.is_empty() {
            ui.add(text("No Reminders"));
        }
        for r in listed {
            self.draw_item(r, ui);
        }

        let opened = self.items.iter().find(|r| Some(r.id) == self.opened);
        if let Some(r) = opened {
            self.draw_details(r, ui);
        }
        if let Some(name) = &self.naming {
            ui.area(
                Some("sheet \"New List\""),
                [240.0, 90.0, 420.0, 200.0],
                34.0,
            );
            ui.add(field("list-name", "Name", name.clone()));
            ui.add(popup("", "Colour", "Blue"));
            ui.add(button("cancel", "Cancel"));
            ui.beside(button("ok", "OK").off(name.trim().is_empty()));
        }
    }

    fn press(&mut self, _: &str, key: &str, how: Press, sh: &mut Shared) {
        if self.naming.is_some() {
            match key {
                "ok" => self.finish_list(),
                "cancel" => self.naming = None,
                // The sheet is in the way.
                _ => {}
            }
            return;
        }
        let number = |prefix: &str| key.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok());
        if number("title:").is_some() {
            return;
        }
        self.finish_title();
        if let Some(id) = number("list:") {
            self.turn_to(Shown::List(id));
        } else if let Some(name) = key.strip_prefix("smart:") {
            if let Some((s, _)) = SMART.iter().find(|(_, n)| *n == name) {
                self.turn_to(*s);
            }
        } else if let Some(id) = number("tick:") {
            self.tick(id);
        } else if let Some(id) = number("details:") {
            self.inspect(id, sh);
        } else if let Some(id) = number("item:") {
            self.selected = Some(id);
            self.opened = None;
            sh.focus("table");
            match how {
                Press::Once => {}
                Press::Twice => self.inspect(id, sh),
                Press::Right => {
                    let r = self.items.iter().find(|r| r.id == id);
                    let on = |yes: bool, a, b| if yes { a } else { b };
                    let done = on(
                        r.is_some_and(|r| r.done),
                        "Mark as Incomplete",
                        "Mark as Completed",
                    );
                    let flag = on(r.is_some_and(|r| r.flagged), "Unflag", "Flag");
                    sh.menu = Some(vec![
                        item("tick", done),
                        item("info", "Edit Details"),
                        item("mark", flag),
                        item("delete", "Delete"),
                    ]);
                }
            }
        } else if let Some(list) = number("into:") {
            let opened = self.opened;
            if let Some(r) = self.item(opened) {
                r.list = list;
            }
        } else if let Some(p) = number("priority:") {
            let opened = self.opened;
            if let Some(r) = self.item(opened) {
                r.priority = (p as usize).min(PRIORITIES.len() - 1);
            }
        } else {
            self.press_named(key, sh);
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if let Some(name) = &mut self.naming {
            if key == "list-name" {
                *name = text.into();
            }
            return;
        }
        if key == "search" {
            self.search = text.into();
            return;
        }
        if let Some(id) = key.strip_prefix("title:").and_then(|i| i.parse().ok()) {
            if let Some(r) = self.item(Some(id)) {
                r.title = text.into();
            }
            return;
        }
        let (opened, today) = (self.opened, self.today);
        let Some(r) = self.item(opened) else { return };
        match key {
            "edit-title" => r.title = text.into(),
            "notes" => r.notes = text.into(),
            "day" => r.day = parse_day(text, today).or(r.day),
            "time" => r.time = parse_time(text).or(r.time),
            _ => {}
        }
    }

    fn shortcut(&mut self, _: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        if self.naming.is_some() {
            match keys {
                "return" => self.finish_list(),
                "escape" => self.naming = None,
                _ => return false,
            }
            return true;
        }
        let edits = self.editing.is_some();
        match keys {
            "return" | "escape" if self.opened.is_some() => {
                self.opened = None;
                sh.focus("table");
            }
            "return" if edits => {
                let is_blank = |r: &mut Reminder| r.title.trim().is_empty();
                if self.item(self.editing).is_none_or(is_blank) {
                    self.finish_title();
                    sh.focus("table");
                } else {
                    // Ready for the next one, as in the real app.
                    self.create(sh);
                }
            }
            "escape" if edits => {
                self.finish_title();
                sh.focus("table");
            }
            "return" if focus == "search" => {}
            "return" => {
                if let Some(id) = self.selected {
                    self.edit(id, sh);
                }
            }
            "delete" | "cmd+delete" if !edits && self.opened.is_none() => self.delete(),
            "cmd+n" => self.create(sh),
            "shift+cmd+n" => self.press_named("new-list", sh),
            "cmd+i" => self.press_named("info", sh),
            "shift+cmd+f" => self.press_named("mark", sh),
            "shift+cmd+c" => self.press_named("tick", sh),
            "shift+cmd+h" => self.shows_done = !self.shows_done,
            "cmd+f" => sh.focus("search"),
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        let mut all = vec![
            shortcut("File>New Reminder", "cmd+n"),
            shortcut("File>New List", "shift+cmd+n"),
            shortcut("File>Close", "cmd+w"),
            shortcut("View>Show Completed", "shift+cmd+h"),
        ];
        for (path, key) in [
            ("Edit>Delete", "delete"),
            ("Edit>Edit Details", "info"),
            ("Edit>Flag", "mark"),
            ("Edit>Mark as Completed", "tick"),
        ] {
            let mut c = press(path, key);
            c.enabled = self.selected.is_some();
            all.push(c);
        }
        all
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for l in &self.lists {
            out.insert(format!("list:{}", l.id), l.name.clone());
        }
        for r in self.items.iter().filter(|r| !r.title.trim().is_empty()) {
            let state = [(r.done, " done"), (r.flagged, " flagged")];
            let state: String = state
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, w)| *w)
                .collect();
            let day = r.day.map_or("-".into(), |d| d.to_string());
            out.insert(
                format!("reminder:{}", r.id),
                format!(
                    "{} in={} due={day} {} notes={} priority={}{state}",
                    r.title,
                    self.name_of(r.list),
                    r.time.map_or("-".into(), clock),
                    r.notes,
                    PRIORITIES[r.priority]
                ),
            );
        }
    }
}

impl Reminders {
    /// Buttons and menu items that stand for one thing, or act on what is selected.
    fn press_named(&mut self, key: &str, sh: &mut Shared) {
        let (selected, opened, today) = (self.selected, self.opened, self.today);
        match key {
            "new" => self.create(sh),
            "new-list" => {
                self.opened = None;
                self.naming = Some(String::new());
                sh.focus("list-name");
            }
            "tick" => {
                if let Some(id) = selected {
                    self.tick(id);
                }
            }
            "info" => {
                if let Some(id) = selected {
                    self.inspect(id, sh);
                }
            }
            "delete" => self.delete(),
            "mark" | "flag" => {
                if let Some(r) = self.item(selected) {
                    r.flagged = !r.flagged;
                }
            }
            "on-day" => {
                if let Some(r) = self.item(opened) {
                    r.day = if r.day.is_some() { None } else { Some(today) };
                    r.time = r.time.filter(|_| r.day.is_some());
                }
            }
            "at-time" => {
                if let Some(r) = self.item(opened) {
                    r.time = if r.time.is_some() { None } else { Some(NOON) };
                    if r.time.is_some() {
                        r.day = r.day.or(Some(today));
                    }
                }
            }
            "priority" => {
                let all = PRIORITIES.iter().enumerate();
                sh.menu = Some(
                    all.map(|(i, p)| item(format!("priority:{i}"), *p))
                        .collect(),
                );
            }
            "list" => {
                let all = self.lists.iter();
                sh.menu = Some(
                    all.map(|l| item(format!("into:{}", l.id), l.name.clone()))
                        .collect(),
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> (Reminders, Shared) {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        (Reminders::new(today), Shared::new(today))
    }

    #[test]
    fn return_starts_the_next_one_and_a_blank_one_does_not_stay() {
        let (mut r, mut sh) = start();
        r.show("Holiday");
        r.shortcut("main", "", "cmd+n", &mut sh);
        let first = sh.focus.take().unwrap();
        r.write("main", &first, "Sun cream", &mut sh);
        r.shortcut("main", &first, "return", &mut sh);
        let second = sh.focus.take().unwrap();
        assert_ne!(first, second);
        r.shortcut("main", &second, "return", &mut sh);
        assert_eq!(r.in_list("holiday").unwrap().len(), 4);
        assert!(r.items.iter().all(|x| !x.title.is_empty()));
        assert_eq!(r.list_of(r.titled("sun cream")[0]), "Holiday");
    }

    #[test]
    fn a_time_needs_a_day_and_goes_with_it() {
        let (mut r, mut sh) = start();
        let id = r.titled("Buy stamps")[0].id;
        r.press("main", &format!("details:{id}"), Press::Once, &mut sh);
        r.press("main", "at-time", Press::Once, &mut sh);
        r.write("main", "time", "5 pm", &mut sh);
        let due = |r: &Reminders| {
            (
                r.titled("Buy stamps")[0].day,
                r.titled("Buy stamps")[0].time,
            )
        };
        assert_eq!(due(&r), (Some(sh.today), Some(17 * 60)));
        r.write("main", "day", "nonsense", &mut sh);
        assert_eq!(due(&r).0, Some(sh.today));
        r.press("main", "on-day", Press::Once, &mut sh);
        assert_eq!(due(&r), (None, None));
    }

    #[test]
    fn what_was_ticked_stays_in_sight_until_the_list_is_left() {
        let (mut r, mut sh) = start();
        r.show("Errands");
        let id = r.titled("Buy stamps")[0].id;
        let listed = |r: &Reminders| r.listed().iter().any(|x| x.id == id);
        r.press("main", &format!("tick:{id}"), Press::Once, &mut sh);
        assert!(r.titled("Buy stamps")[0].done && listed(&r));
        r.show("Home");
        r.show("Errands");
        assert!(!listed(&r));
        r.press("main", "smart:Completed", Press::Once, &mut sh);
        assert!(listed(&r));
    }

    #[test]
    fn a_new_list_opens_and_an_open_sheet_blocks_the_rest() {
        let (mut r, mut sh) = start();
        r.press("main", "new-list", Press::Once, &mut sh);
        r.press("main", "new", Press::Once, &mut sh);
        assert!(r.windows()[0].modal);
        r.write("main", "list-name", "Party", &mut sh);
        r.press("main", "ok", Press::Once, &mut sh);
        assert_eq!(r.windows()[0].title, "Party");
        assert_eq!(r.in_list("Party").map(|l| l.len()), Some(0));
        assert!(r.in_list("Nothing").is_none());
    }
}
