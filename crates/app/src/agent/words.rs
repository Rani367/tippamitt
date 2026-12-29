//! Names the person is likely to say now: what is in front of them, then their windows, then what they told Tip about,
//! then their apps.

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

/// Reads the window in front, unless its app may not be read. Blocks, so keep it off the async threads.
pub fn gather(perceive: &dyn Perceive, gate: &Gate, known: &[String]) -> Vec<String> {
    let mut words = Words::default();
    let readable = perceive.frontmost().is_ok_and(|app| gate.may_read(&app));
    if readable
        && let Ok(screen) = perceive.snapshot(LOOK)
        && gate.may_read(&screen.app)
    {
        let mut elements = screen.elements;
        policy::shield(&mut elements);
        words.add(&screen.window.title);
        for e in elements.iter().filter(|e| !e.secure) {
            if NAMED.contains(&e.role.as_str()) {
                words.add(&e.name);
            }
        }
    }
    for (app, window) in perceive.windows().unwrap_or_default() {
        if gate.may_read(&app) {
            words.add(&window.title);
        }
    }
    known.iter().for_each(|name| words.add(name));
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
}
