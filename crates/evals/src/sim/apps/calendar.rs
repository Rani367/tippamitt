//! Calendar with a week that starts today, an inspector for the open event, and quick events that
//! are typed as a sentence.

use crate::sim::{
    AppId,
    app::{App, Carried, Command, Press, Win, shortcut},
    plain,
    shared::{Facts, Shared, item},
    ui::{Node, Ui, button, checkbox, field, heading, popup, text},
};
use chrono::{Datelike, Days, NaiveDate, Weekday};

#[derive(Clone, Debug)]
pub struct Event {
    pub id: u32,
    pub title: String,
    pub day: NaiveDate,
    /// Minutes since midnight.
    pub start: u32,
    pub end: u32,
    pub location: String,
    pub invitees: String,
    pub notes: String,
    pub calendar: String,
    pub all_day: bool,
}

impl Event {
    pub fn summary(&self) -> String {
        let time = if self.all_day {
            "all day".into()
        } else {
            format!("{}-{}", clock(self.start), clock(self.end))
        };
        format!(
            "{} {} {time} at={} with={} notes={} in={}",
            self.title, self.day, self.location, self.invitees, self.notes, self.calendar
        )
    }
}

pub fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Day,
    Week,
    Month,
    Year,
}

const SPANS: [(Span, &str); 4] = [
    (Span::Day, "Day"),
    (Span::Week, "Week"),
    (Span::Month, "Month"),
    (Span::Year, "Year"),
];
const CALENDARS: &[&str] = &[
    "Home",
    "Work",
    "Family",
    "School",
    "Birthdays",
    "Holidays",
    "Siri Suggestions",
];

const ROUTINE: &[&str] = &[
    "Focus time",
    "Expenses",
    "Team update",
    "Gym",
    "Laundry",
    "Read the drafts",
    "Water the plants",
];

#[derive(Clone, Debug)]
pub struct Calendar {
    pub events: Vec<Event>,
    pub span: Span,
    from: NaiveDate,
    today: NaiveDate,
    selected: Option<u32>,
    /// Shown in the inspector.
    opened: Option<u32>,
    quick: Option<String>,
    open: bool,
    next: u32,
}

impl Calendar {
    pub fn new(today: NaiveDate) -> Self {
        let mut c = Self {
            events: Vec::new(),
            span: Span::Week,
            from: today,
            today,
            selected: None,
            opened: None,
            quick: None,
            open: true,
            next: 0,
        };
        for d in 0..14u64 {
            let day = today + Days::new(d);
            if !matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
                c.add("Stand-up", day, 9 * 60 + 30, 15);
            }
            match d % 7 {
                0 => c.add("Reading group", day, 19 * 60, 90),
                1 => c.add("1:1 with Samira", day, 11 * 60, 30),
                2 => c.add("Harbour Works review", day, 14 * 60, 60),
                3 => c.add("Pick up parcel", day, 17 * 60 + 30, 15),
                4 => c.add("Budget check", day, 10 * 60, 45),
                5 => c.add("Swimming", day, 8 * 60, 60),
                _ => c.add("Call with Mum", day, 18 * 60, 30),
            };
            c.add(ROUTINE[d as usize % ROUTINE.len()], day, 12 * 60 + 30, 30);
            c.add(
                ROUTINE[(d as usize * 3 + 1) % ROUTINE.len()],
                day,
                16 * 60,
                45,
            );
            c.add("Walk the dog", day, 7 * 60 + 15, 30);
        }
        c
    }

    pub fn add(&mut self, title: &str, day: NaiveDate, start: u32, minutes: u32) -> &mut Event {
        self.next += 1;
        self.events.push(Event {
            id: self.next,
            title: title.into(),
            day,
            start,
            end: start + minutes,
            location: String::new(),
            invitees: String::new(),
            notes: String::new(),
            calendar: "Work".into(),
            all_day: false,
        });
        let last = self.events.len() - 1;
        &mut self.events[last]
    }

    pub fn named(&self, title: &str) -> Vec<&Event> {
        let t = plain(title);
        self.events
            .iter()
            .filter(|e| plain(&e.title) == t)
            .collect()
    }

    /// A new event is being written, or one is open.
    pub fn is_writing(&self) -> bool {
        self.quick.is_some() || self.opened.is_some()
    }

    fn event(&self, id: Option<u32>) -> Option<&Event> {
        self.events.iter().find(|e| Some(e.id) == id)
    }

    fn days(&self) -> u64 {
        match self.span {
            Span::Day => 1,
            Span::Week => 7,
            Span::Month | Span::Year => 28,
        }
    }

    fn inspect(&mut self, id: u32, sh: &mut Shared) {
        self.selected = Some(id);
        self.opened = Some(id);
        self.quick = None;
        sh.focus("title");
    }

    fn draw_event(e: &Event) -> String {
        let place = if e.location.is_empty() {
            String::new()
        } else {
            format!(", {}", e.location)
        };
        if e.all_day {
            return format!("{}, all day{place}", e.title);
        }
        format!("{}, {} to {}{place}", e.title, clock(e.start), clock(e.end))
    }

    fn draw_inspector(&self, e: &Event, ui: &mut Ui<'_>) {
        ui.area(Some("group \"Event\""), [400.0, 180.0, 420.0, 470.0], 32.0);
        ui.add(field("title", "Title", e.title.clone()));
        ui.beside(popup("calendar", "Calendar", e.calendar.clone()));
        ui.add(field(
            "location",
            "Add Location or Video Call",
            e.location.clone(),
        ));
        ui.add(checkbox("all-day", "All-day", e.all_day));
        let day = e.day.format("%d/%m/%Y").to_string();
        ui.add(text("starts:"));
        ui.beside(field("start", "Start time", clock(e.start)).off(e.all_day));
        ui.beside(field("day", "Start date", day.clone()));
        ui.add(text("ends:"));
        ui.beside(field("end", "End time", clock(e.end)).off(e.all_day));
        ui.beside(field("", "End date", day).locked(true));
        ui.add(popup("", "Repeat", "None"));
        ui.add(popup("", "Travel time", "None"));
        ui.add(popup("", "Alert", "15 minutes before"));
        ui.add(field("invitees", "Add Invitees", e.invitees.clone()));
        let notes = field("notes", "Add Notes, URL or Attachments", e.notes.clone());
        ui.add_tall(notes.multiline(), 90.0);
    }
}

impl App for Calendar {
    fn windows(&self) -> Vec<Win> {
        let title = self.from.format("%B %Y").to_string();
        let main = Win::new("main", title, [100.0, 60.0, 1240.0, 800.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 100.0, 8.0, 1100.0);
        ui.add(button("", "Calendars"));
        ui.add(button("", "Notifications"));
        ui.add(button("quick", "Create Quick Event"));
        for (s, name) in SPANS {
            let mut n = Node::new("radio", format!("span:{name}"), name);
            n.states.checked = Some(self.span == s);
            ui.add(n);
        }
        ui.add(button("previous", "Previous"));
        ui.add(button("today", "Today"));
        ui.add(button("next", "Next"));
        ui.add(field("", "Search", ""));

        ui.area(
            Some("outline \"Calendars\""),
            [0.0, 56.0, 190.0, 300.0],
            28.0,
        );
        for c in CALENDARS {
            ui.add(checkbox("", *c, true));
        }
        ui.area(
            Some("group \"Mini Month\""),
            [0.0, 380.0, 190.0, 420.0],
            14.0,
        );
        let first = self.from.with_day(1).unwrap_or(self.from);
        for d in 0..35 {
            ui.add(button(
                "",
                (first + Days::new(d)).format("%d %B").to_string(),
            ));
        }

        let n = self.days();
        if self.span == Span::Year {
            ui.area(Some("group \"Year\""), [200.0, 60.0, 1000.0, 700.0], 50.0);
            for m in 1..=12 {
                let month = NaiveDate::from_ymd_opt(self.from.year(), m, 1).unwrap_or(self.from);
                ui.add(button("", month.format("%B %Y").to_string()));
            }
        }
        let shown = if self.span == Span::Year { 0 } else { n };
        let columns = shown.min(7);
        let width = 985.0 / columns.max(1) as f64;
        for d in 0..shown {
            let day = self.from + Days::new(d);
            let name = day.format("%A %-d %B").to_string();
            let (x, y) = (
                245.0 + (d % 7) as f64 * width,
                56.0 + (d / 7) as f64 * 180.0,
            );
            let tall = if shown > 7 { 175.0 } else { 730.0 };
            let group = format!("list \"{name}\"");
            ui.area(Some(&group), [x, y, width - 6.0, tall], 40.0);
            let is_today = if day == self.today { ", today" } else { "" };
            ui.add(heading(format!("{name}{is_today}"))).key = format!("date:{day}");
            let mut events: Vec<&Event> = self.events.iter().filter(|e| e.day == day).collect();
            events.sort_by_key(|e| (e.start, e.id));
            for e in events {
                let on = self.selected == Some(e.id);
                ui.add(button(format!("event:{}", e.id), Self::draw_event(e)).selected(on));
            }
        }
        if shown == 7 || shown == 1 {
            ui.area(None, [194.0, 90.0, 48.0, 690.0], 28.0);
            for h in 0..24 {
                ui.add(text(format!("{h:02}:00")));
            }
        }

        if let Some(q) = &self.quick {
            ui.area(
                Some("group \"Quick Event\""),
                [240.0, 50.0, 380.0, 70.0],
                30.0,
            );
            ui.add(field("quick-text", "Create Quick Event", q.clone()));
            ui.add(text("Movie at 7pm on Friday"));
        } else if let Some(e) = self.event(self.opened) {
            self.draw_inspector(e, ui);
        }
    }

    fn press(&mut self, window: &str, key: &str, how: Press, sh: &mut Shared) {
        if let Some(id) = key.strip_prefix("event:").and_then(|i| i.parse().ok()) {
            match how {
                Press::Once => {
                    self.selected = Some(id);
                    self.opened = None;
                }
                Press::Twice => self.inspect(id, sh),
                Press::Right => {
                    self.selected = Some(id);
                    sh.menu = Some(vec![
                        item("edit", "Get Info"),
                        item("delete", "Delete"),
                        item("copy", "Copy"),
                        item("duplicate", "Duplicate"),
                    ]);
                }
            }
            return;
        }
        if let Some(name) = key.strip_prefix("span:") {
            if let Some((s, _)) = SPANS.iter().find(|(_, n)| *n == name) {
                self.span = *s;
            }
            return;
        }
        if let Some(name) = key.strip_prefix("in:") {
            let opened = self.opened;
            if let Some(e) = self.events.iter_mut().find(|e| Some(e.id) == opened) {
                e.calendar = name.into();
            }
            return;
        }
        match key {
            "quick" => {
                self.quick = Some(String::new());
                self.opened = None;
                sh.focus("quick-text");
            }
            "today" => self.from = self.today,
            "next" => self.from = self.from + Days::new(self.days()),
            "previous" => self.from = self.from - Days::new(self.days()),
            "calendar" => {
                sh.menu = Some(
                    CALENDARS[..4]
                        .iter()
                        .map(|c| item(format!("in:{c}"), *c))
                        .collect(),
                );
            }
            "all-day" => {
                let opened = self.opened;
                if let Some(e) = self.events.iter_mut().find(|e| Some(e.id) == opened) {
                    e.all_day = !e.all_day;
                }
            }
            "edit" => {
                if let Some(id) = self.selected {
                    self.inspect(id, sh);
                }
            }
            "delete" => {
                self.shortcut(window, "", "delete", sh);
            }
            _ => {}
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if key == "quick-text" {
            self.quick = Some(text.into());
            return;
        }
        let (opened, today) = (self.opened, self.today);
        let Some(e) = self.events.iter_mut().find(|e| Some(e.id) == opened) else {
            return;
        };
        match key {
            "title" => e.title = text.into(),
            "location" => e.location = text.into(),
            "invitees" => e.invitees = text.into(),
            "notes" => e.notes = text.into(),
            "day" => e.day = parse_day(text, today).unwrap_or(e.day),
            "start" => {
                if let Some(t) = parse_time(text) {
                    // The end moves along, as in the real app.
                    e.end = t + (e.end - e.start);
                    e.start = t;
                }
            }
            "end" => {
                if let Some(t) = parse_time(text).filter(|t| *t > e.start) {
                    e.end = t;
                }
            }
            _ => {}
        }
    }

    fn shortcut(&mut self, _: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "return" if focus == "quick-text" => {
                let typed = self.quick.take().unwrap_or_default();
                if !typed.trim().is_empty() {
                    let q = parse_sentence(&typed, self.today);
                    let id = self.add(&q.title, q.day, q.start, q.minutes).id;
                    self.inspect(id, sh);
                }
            }
            "return" | "escape" if self.opened.is_some() || self.quick.is_some() => {
                self.opened = None;
                self.quick = None;
                sh.focus("grid");
            }
            "return" | "cmd+e" | "cmd+i" => {
                if let Some(id) = self.selected {
                    self.inspect(id, sh);
                }
            }
            "delete" | "cmd+delete" if self.opened.is_none() => {
                let gone = self.selected.take();
                self.events.retain(|e| Some(e.id) != gone);
            }
            "cmd+n" => {
                let id = self.add("New Event", self.from, 12 * 60, 60).id;
                self.inspect(id, sh);
            }
            "cmd+t" => self.from = self.today,
            "cmd+1" => self.span = Span::Day,
            "cmd+2" => self.span = Span::Week,
            "cmd+3" => self.span = Span::Month,
            "cmd+4" => self.span = Span::Year,
            "cmd+right" => self.press("", "next", Press::Once, sh),
            "cmd+left" => self.press("", "previous", Press::Once, sh),
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn take(&self, _: &str, key: &str) -> Option<Carried> {
        let id = key.strip_prefix("event:")?;
        Some(Carried::Item(AppId::Calendar, id.into()))
    }

    /// On another day, at the same time.
    fn land(&mut self, _: &str, key: &str, what: &Carried, _: &mut Shared) -> bool {
        let Carried::Item(AppId::Calendar, id) = what else {
            return false;
        };
        let day = if let Some(day) = key.strip_prefix("date:") {
            day.parse().ok()
        } else {
            let there = key.strip_prefix("event:").and_then(|i| i.parse().ok());
            self.event(there).map(|e| e.day)
        };
        let id = id.parse::<u32>().ok();
        let event = self.events.iter_mut().find(|e| Some(e.id) == id);
        match event.zip(day).filter(|(e, day)| e.day != *day) {
            Some((e, day)) => {
                e.day = day;
                true
            }
            None => false,
        }
    }

    fn commands(&self) -> Vec<Command> {
        let mut delete = shortcut("Edit>Delete", "delete");
        delete.enabled = self.selected.is_some() && self.opened.is_none();
        vec![
            shortcut("File>New Event", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
            delete,
            shortcut("Edit>Edit Event", "cmd+e"),
            shortcut("View>By Day", "cmd+1"),
            shortcut("View>By Week", "cmd+2"),
            shortcut("View>By Month", "cmd+3"),
            shortcut("View>By Year", "cmd+4"),
            shortcut("View>Next", "cmd+right"),
            shortcut("View>Previous", "cmd+left"),
            shortcut("View>Go to Today", "cmd+t"),
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for e in &self.events {
            out.insert(format!("event:{}", e.id), e.summary());
        }
    }
}

/// `15:00`, `3pm`, `3:15 PM`, `15.30`, `noon`.
pub fn parse_time(s: &str) -> Option<u32> {
    let s = s.trim().to_lowercase().replace(['.', ' '], "");
    match s.as_str() {
        "noon" => return Some(12 * 60),
        "midnight" => return Some(0),
        _ => {}
    }
    let (digits, half) = match (s.strip_suffix("am"), s.strip_suffix("pm")) {
        (Some(d), _) => (d, Some(0)),
        (_, Some(d)) => (d, Some(12)),
        _ => (s.as_str(), None),
    };
    let (h, m) = match digits.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.get(..2)?.parse::<u32>().ok()?),
        None if digits.len() == 4 => (digits[..2].parse().ok()?, digits[2..].parse().ok()?),
        None => (digits.parse::<u32>().ok()?, 0),
    };
    let h = match half {
        Some(add) if (1..=12).contains(&h) => h % 12 + add,
        Some(_) => return None,
        None => h,
    };
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// `today`, `tomorrow`, a weekday, `29/12/2026`, `2026-12-29`, `29 Dec 2026` or `December 29`.
pub fn parse_day(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = plain(&s.replace(',', " "));
    match t.as_str() {
        "today" => return Some(today),
        "tomorrow" => return Some(today + Days::new(1)),
        _ => {}
    }
    let last = t.split(' ').next_back()?;
    if let Ok(wanted) = last.parse::<Weekday>() {
        return (0..7)
            .map(|d| today + Days::new(d))
            .find(|d| d.weekday() == wanted);
    }
    parse_date(&t, today)
}

/// Only written dates, with or without a year. Without one it is the nearest such day, so that 1 January is not almost a
/// year ago at the end of December.
fn parse_date(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = plain(&s.replace(',', " "));
    let formats = [
        "%d/%m/%Y", "%d/%m/%y", "%Y-%m-%d", "%d.%m.%Y", "%d %B %Y", "%d %b %Y", "%B %d %Y",
        "%b %d %Y",
    ];
    let try_all = |s: &str| {
        formats
            .iter()
            .find_map(|f| NaiveDate::parse_from_str(s, f).ok())
    };
    let years = [today.year(), today.year() + 1, today.year() - 1];
    let mut near: Vec<NaiveDate> = years
        .iter()
        .filter_map(|y| try_all(&format!("{t} {y}")))
        .collect();
    near.sort_by_key(|d| (*d - today).num_days().abs());
    try_all(&t).or(near.first().copied())
}

#[derive(Debug, PartialEq, Eq)]
struct Quick {
    title: String,
    day: NaiveDate,
    start: u32,
    minutes: u32,
}

/// Reads a sentence such as `Dentist tomorrow at 3pm for 45 minutes`.
fn parse_sentence(s: &str, today: NaiveDate) -> Quick {
    let words: Vec<&str> = s.split_whitespace().collect();
    let mut used = vec![false; words.len()];
    let (mut day, mut start, mut end, mut minutes) = (None, None, None, None);
    let mut i = 0;
    while i < words.len() {
        let before = i.checked_sub(1).map(|b| words[b].to_lowercase());
        let before = before.as_deref().unwrap_or_default();
        let word = words[i].trim_matches([',', '.']);
        let pair = words.get(i + 1).map(|n| format!("{word}{n}"));
        let looks_like_time = |w: &str| {
            let l = w.to_lowercase();
            l.contains(':') || l.ends_with("am") || l.ends_with("pm") || l == "noon"
        };
        let mut taken = 1;
        if before == "for" && word.parse::<u32>().is_ok() {
            let n: u32 = word.parse().unwrap_or(60);
            let unit = words.get(i + 1).copied().unwrap_or("min").to_lowercase();
            minutes = Some(if unit.starts_with('h') { n * 60 } else { n });
            taken = 2;
        } else if let Some((a, b)) = word
            .split_once(['-', '–'])
            .filter(|(a, b)| parse_time(a).is_some() && parse_time(b).is_some())
        {
            end = parse_time(b);
            // In "3-4pm" both are in the afternoon.
            let half = b.to_lowercase();
            let half = ["am", "pm"].into_iter().find(|h| half.ends_with(h));
            start = match half {
                Some(h) if !looks_like_time(a) => parse_time(&format!("{a}{h}")),
                _ => parse_time(a),
            };
        } else if let Some(d) = parse_day(word, today).filter(|_| word.parse::<u32>().is_err()) {
            day = Some(d);
        } else if let Some((d, n)) = [3, 2].iter().find_map(|n| {
            let part = words.get(i..i + n)?.join(" ");
            Some((parse_date(&part, today)?, *n))
        }) {
            day = Some(d);
            taken = n;
        } else if let Some(p) = pair.filter(|p| word.parse::<u32>().is_ok() && looks_like_time(p))
            && let Some(t) = parse_time(&p)
        {
            start = start.or(Some(t));
            taken = 2;
        } else if let Some(t) = parse_time(word)
            .filter(|_| looks_like_time(word) || matches!(before, "at" | "from" | "to" | "until"))
        {
            if matches!(before, "to" | "until" | "-" | "–") {
                end = Some(t);
            } else {
                start = Some(t);
            }
        } else {
            i += 1;
            continue;
        }
        used[i..(i + taken).min(words.len())].fill(true);
        let joins = ["at", "on", "from", "for", "to", "until", "-", "–"];
        if i > 0 && joins.contains(&before) {
            used[i - 1] = true;
        }
        i += taken;
    }
    let title: Vec<&str> = words
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(w, _)| *w)
        .collect();
    let start = start.unwrap_or(12 * 60);
    let minutes = minutes
        .or(end.filter(|e| *e > start).map(|e| e - start))
        .unwrap_or(60);
    Quick {
        title: title.join(" ").trim_matches([',', ' ']).to_string(),
        day: day.unwrap_or(today),
        start,
        minutes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()
    }

    #[test]
    fn times_and_days_are_read_in_the_usual_forms() {
        for s in ["15:00", "3pm", "3 PM", "3:00 pm", "15.00", "1500"] {
            assert_eq!(parse_time(s), Some(900), "{s}");
        }
        assert_eq!(parse_time("12am"), Some(0));
        assert_eq!(parse_time("25:00"), None);
        let next = NaiveDate::from_ymd_opt(2026, 12, 29);
        for s in [
            "tomorrow",
            "Tuesday",
            "29/12/2026",
            "2026-12-29",
            "29 December",
            "Dec 29, 2026",
        ] {
            assert_eq!(parse_day(s, today()), next, "{s}");
        }
    }

    #[test]
    fn sentences_become_events() {
        let q = |s: &str| {
            let q = parse_sentence(s, today());
            (q.title, q.day.format("%d").to_string(), q.start, q.minutes)
        };
        let dentist = ("Dentist".to_string(), "29".to_string(), 900, 45);
        for s in [
            "Dentist tomorrow at 3pm for 45 minutes",
            "Dentist tomorrow 15:00-15:45",
            "Dentist tomorrow 3pm to 3:45pm",
            "Dentist 29 December from 15:00 to 15:45",
            "Dentist on Tuesday at 3 PM for 45 min",
        ] {
            assert_eq!(q(s), dentist, "{s}");
        }
        assert_eq!(
            q("Lunch with Tom 12-1pm"),
            ("Lunch with Tom".into(), "28".into(), 720, 60)
        );
        assert_eq!(
            q("Movie at 7pm on Friday"),
            ("Movie".into(), "01".into(), 1140, 60)
        );
    }
}
