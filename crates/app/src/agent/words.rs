//! Names the person is likely to say now: what is in front of them, then their windows, then what they told Tip about,
//! then their apps, and last what people ask an assistant for all the time.

use contract::Perceive;
use policy::{Gate, clean};
use std::{collections::HashSet, time::Duration};

/// More would only slow recognition down.
const MOST: usize = 400;
/// Whole sentences are text, and not something to press.
const LONGEST: usize = 48;
const LOOK: Duration = Duration::from_millis(150);
/// What a person refers to by its name.
const NAMED: [&str; 9] = [
    "button", "link", "tab", "menuitem", "checkbox", "radio", "popup", "row", "field",
];
/// Names in longer texts, such as who a mail is from, take this many places at most.
const FROM_TEXTS: usize = 80;
/// What tasks are about whatever is on screen, and what recognisers like to write in another way.
const COMMON: [&str; 26] = [
    "Google Doc",
    "Google Docs",
    "Google Sheet",
    "Google Sheets",
    "Google Slides",
    "Google Drive",
    "Google Calendar",
    "Google Maps",
    "Gmail",
    "YouTube",
    "Wikipedia",
    "GitHub",
    "WhatsApp",
    "ChatGPT",
    "LinkedIn",
    "Instagram",
    "Netflix",
    "Wi-Fi",
    "Bluetooth",
    "AirDrop",
    "AirPods",
    "iPhone",
    "iCloud",
    "PDF",
    "screenshot",
    "Tippamitt",
];

/// Reads the window in front, unless its app may not be read. Blocks, so keep it off the async threads.
pub fn gather(perceive: &dyn Perceive, gate: &Gate, known: &[String]) -> Vec<String> {
    let mut words = Words::default();
    let mut texts = Vec::new();
    let readable = perceive.frontmost().is_ok_and(|app| gate.may_read(&app));
    if readable
        && let Ok(screen) = perceive.snapshot(LOOK)
        && gate.may_read(&screen.app)
    {
        let mut elements = screen.elements;
        policy::shield(&mut elements);
        words.add_title(&screen.window.title);
        for e in elements.iter().filter(|e| !e.secure) {
            if NAMED.contains(&e.role.as_str()) && e.name.chars().count() <= LONGEST {
                words.add_title(&e.name);
            } else {
                texts.push(clean(&e.name));
            }
        }
    }
    for (app, window) in perceive.windows().unwrap_or_default() {
        if gate.may_read(&app) {
            words.add_title(&window.title);
        }
    }
    let room = words.list.len() + FROM_TEXTS;
    for name in texts.iter().flat_map(|text| names_in(text)) {
        if words.list.len() < room {
            words.add(&name);
        }
    }
    // The common ones must not fall off the end on a Mac with many apps.
    for name in known {
        if words.list.len() < MOST - COMMON.len() {
            words.add(name);
        }
    }
    COMMON.iter().for_each(|name| words.add(name));
    words.list
}

#[derive(Default)]
struct Words {
    list: Vec<String>,
    seen: HashSet<String>,
}

impl Words {
    fn add(&mut self, name: &str) {
        let name = clean(name);
        let letters = name.chars().filter(|c| c.is_alphabetic()).count();
        if letters >= 2
            && name.chars().count() <= LONGEST
            && self.list.len() < MOST
            && self.seen.insert(name.to_lowercase())
        {
            self.list.push(name);
        }
    }

    /// People say "the winter plan" and not "winter plan.pdf – Edited", so a title counts in parts, too.
    fn add_title(&mut self, title: &str) {
        let title = clean(title);
        self.add(&title);
        let parts = title
            .split(['\u{2013}', '\u{2014}', '|', '\u{b7}', ':'])
            .flat_map(|part| part.split(" - "))
            .map(str::trim);
        for part in parts {
            self.add(match part.rsplit_once('.') {
                Some((stem, end)) if is_file_type(end) => stem,
                _ => part,
            });
        }
    }
}

fn is_file_type(end: &str) -> bool {
    (2..=5).contains(&end.len())
        && end.chars().all(|c| c.is_ascii_alphanumeric())
        && end.starts_with(|c: char| c.is_ascii_alphabetic())
}

/// Words that begin with a capital, up to three in a row, unless it is only one at the beginning of a sentence. In
/// "Lunch with Siobhan Kelly on Friday" these are "Siobhan Kelly" and "Friday".
fn names_in(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut row: Vec<&str> = Vec::new();
    // The row starts with the first word of a sentence.
    let mut first = true;
    let mut begins = true;
    let mut end = |row: &mut Vec<&str>, first: bool| {
        if row.len() > usize::from(first) {
            names.push(row.join(" "));
        }
        row.clear();
    };
    for word in text.split_whitespace() {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric());
        let capital = bare.chars().count() > 2
            && bare.starts_with(char::is_uppercase)
            && bare.chars().any(char::is_lowercase);
        if !capital || row.len() == 3 {
            end(&mut row, first);
        }
        if capital {
            if row.is_empty() {
                first = begins;
            }
            row.push(bare);
        }
        if word.ends_with(['.', ',', '?', '!', ':', ';', ')']) {
            end(&mut row, first);
        }
        begins = word.ends_with(['.', '?', '!']);
    }
    end(&mut row, first);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_short_names_and_each_of_them_once() {
        let mut words = Words::default();
        for name in [
            "Reply All",
            "reply all",
            "12:30",
            "",
            "X",
            "Zoë\u{200b}",
            &"long ".repeat(20),
        ] {
            words.add(name);
        }
        assert_eq!(words.list, ["Reply All", "Zoë"]);
        (0..1_000).for_each(|i| words.add(&format!("Name {i}")));
        assert_eq!(words.list.len(), MOST);
    }

    #[test]
    fn a_title_also_counts_in_parts_as_people_say_them() {
        let list = |title: &str| {
            let mut words = Words::default();
            words.add_title(title);
            words.list
        };
        let sheet = "Quarterly Forecast - Google Sheets";
        assert_eq!(list(sheet), [sheet, "Quarterly Forecast", "Google Sheets"]);
        let plan = "winter plan.pdf \u{2013} Edited";
        assert_eq!(list(plan), [plan, "winter plan", "Edited"]);
        assert_eq!(list("Export"), ["Export"]);
        assert_eq!(list("Version 2.0"), ["Version 2.0"]);
        assert_eq!(list("report.docx"), ["report.docx", "report"]);
    }

    #[test]
    fn people_in_longer_texts_are_found() {
        assert_eq!(
            names_in("Siobhan Kelly, Re: lunch next week with Matteo Ricci. Are you free?"),
            ["Siobhan Kelly", "Matteo Ricci"]
        );
        assert!(names_in("The invoice is paid. Thanks a lot").is_empty());
        assert_eq!(
            names_in("ask Dana, Marcus and Priya"),
            ["Dana", "Marcus", "Priya"]
        );
    }
}
