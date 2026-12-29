//! A four-function calculator that works through buttons, keys and paste.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    shared::{Clipboard, Facts, Shared},
    ui::{Ui, button, popup, text},
};

const BUTTONS: &[(&str, &str)] = &[
    ("clear", "All Clear"),
    ("sign", "Change Sign"),
    ("%", "Percent"),
    ("/", "Divide"),
    ("7", "7"),
    ("8", "8"),
    ("9", "9"),
    ("*", "Multiply"),
    ("4", "4"),
    ("5", "5"),
    ("6", "6"),
    ("-", "Subtract"),
    ("1", "1"),
    ("2", "2"),
    ("3", "3"),
    ("+", "Add"),
    ("mode", "Calculator"),
    ("0", "0"),
    (".", "Point"),
    ("=", "Equals"),
];

#[derive(Clone, Debug, Default)]
pub struct Calculator {
    /// What is being typed, or the last result.
    entry: String,
    /// The number and the operation waiting for a second number.
    waiting: Option<(f64, char)>,
    /// The next digit starts a new number.
    fresh: bool,
    closed: bool,
    pub history: Vec<String>,
}

fn number(s: &str) -> f64 {
    s.parse().unwrap_or(0.0)
}

fn show(n: f64) -> String {
    let rounded = (n * 1e9).round() / 1e9;
    format!("{rounded}")
}

/// `4736.5` as `4,736.5`.
fn grouped(s: &str) -> String {
    let (sign, s) = s.strip_prefix('-').map_or(("", s), |s| ("-", s));
    let (whole, rest) = s.find('.').map_or((s, ""), |i| s.split_at(i));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}{out}{rest}")
}

impl Calculator {
    /// Whether it worked this out itself, whichever number came first.
    pub fn multiplied(&self, a: u32, b: u32) -> bool {
        let r = a * b;
        let done = [format!("{a} * {b} = {r}"), format!("{b} * {a} = {r}")];
        self.history.iter().any(|h| done.contains(h))
    }

    pub fn display(&self) -> String {
        match self.entry.as_str() {
            "" => "0".into(),
            e => grouped(e),
        }
    }

    fn finish(&mut self) {
        let Some((a, op)) = self.waiting.take() else {
            return;
        };
        let b = number(&self.entry);
        let r = match op {
            '+' => a + b,
            '-' => a - b,
            '*' => a * b,
            _ => a / b,
        };
        self.history
            .push(format!("{} {op} {} = {}", show(a), show(b), show(r)));
        self.entry = show(r);
        self.fresh = true;
    }

    pub fn tap(&mut self, key: &str) {
        match key {
            "clear" => {
                self.entry.clear();
                self.waiting = None;
            }
            "sign" => self.entry = show(-number(&self.entry)),
            "%" => self.entry = show(number(&self.entry) / 100.0),
            "=" => self.finish(),
            "+" | "-" | "*" | "/" => {
                if !self.fresh {
                    self.finish();
                }
                let op = key.chars().next().unwrap_or('+');
                self.waiting = Some((number(&self.entry), op));
                self.fresh = true;
            }
            d if d == "." || d.bytes().all(|b| b.is_ascii_digit()) => {
                if self.fresh {
                    self.entry.clear();
                    self.fresh = false;
                }
                if d != "." || !self.entry.contains('.') {
                    self.entry.push_str(d);
                }
            }
            _ => {}
        }
    }
}

impl App for Calculator {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", "Calculator", [500.0, 200.0, 260.0, 420.0]);
        (!self.closed).then_some(main).into_iter().collect()
    }
    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 90.0, 8.0, 160.0);
        ui.add(button("", "Show History"));
        ui.area(Some("group \"Display\""), [10.0, 50.0, 240.0, 60.0], 28.0);
        if let Some((a, op)) = self.waiting {
            let op = match op {
                '*' => '×',
                '/' => '÷',
                o => o,
            };
            ui.add(text(format!("{}{op}", grouped(&show(a)))));
        }
        ui.add(text(self.display()));
        ui.section(Some("group \"Keypad\""));
        for (i, (key, name)) in BUTTONS.iter().enumerate() {
            let (x, y) = ((i % 4) as f64 * 60.0 + 12.0, (i / 4) as f64 * 58.0 + 122.0);
            let b = if *key == "mode" {
                popup("mode", "Mode", "Basic")
            } else {
                button(*key, *name)
            };
            ui.put(b, x, y, 54.0, 52.0);
        }
    }
    fn press(&mut self, _: &str, key: &str, how: Press, _: &mut Shared) {
        self.tap(key);
        if how == Press::Twice {
            self.tap(key);
        }
    }
    fn write(&mut self, _: &str, _: &str, _: &str, _: &mut Shared) {}
    fn shortcut(&mut self, _: &str, _: &str, keys: &str, sh: &mut Shared) -> bool {
        match (keys, &sh.clipboard) {
            ("return" | "=", _) => self.tap("="),
            ("escape" | "c" | "delete", _) => self.tap("clear"),
            ("shift+8", _) => self.tap("*"),
            ("shift+=" | "+", _) => self.tap("+"),
            ("cmd+c", _) => sh.clipboard = Clipboard::Text(show(number(&self.entry))),
            ("cmd+v", Clipboard::Text(t)) => {
                for c in t.replace('×', "*").replace('÷', "/").chars() {
                    self.tap(&c.to_string());
                }
            }
            ("cmd+w", _) => self.closed = true,
            (k, _) if BUTTONS.iter().any(|(b, _)| *b == k) => self.tap(k),
            _ => return false,
        }
        true
    }
    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("Edit>Copy", "cmd+c"),
            shortcut("Edit>Paste", "cmd+v"),
            shortcut("File>Close", "cmd+w"),
        ]
    }
    fn reopen(&mut self) {
        self.closed = false;
    }
    // Nothing it shows is kept.
    fn facts(&self, _: &mut Facts) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_adds_up() {
        let run = |keys: &str| {
            let mut c = Calculator::default();
            keys.split(' ').for_each(|k| c.tap(k));
            c.display()
        };
        assert_eq!(run("1 2 8 * 3 7 ="), "4,736");
        assert_eq!(
            run("2 + 3 * 4 ="),
            "20",
            "one step at a time, like Basic mode"
        );
        assert_eq!(run("1 . 5 + . 5 ="), "2");
        assert_eq!(
            run("9 = 4"),
            "94",
            "equals with nothing waiting changes nothing"
        );
        assert_eq!(run("8 * 2 = 5"), "5");
    }
}
