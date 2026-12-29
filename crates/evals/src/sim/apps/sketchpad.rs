//! A drawing app that draws everything itself. Accessibility sees an empty window, and only the
//! picture shows what is there. Text recognition finds the few words it draws.

use crate::sim::{
    app::{App, Command, Press, Win, shortcut},
    shared::{Facts, Shared},
    ui::{Node, Paint, Ui, button},
};

pub const COLOURS: &[(&str, [u8; 3])] = &[
    ("red", [220, 50, 47]),
    ("orange", [240, 140, 20]),
    ("yellow", [245, 205, 40]),
    ("green", [40, 160, 70]),
    ("blue", [40, 100, 220]),
    ("purple", [130, 70, 190]),
];

fn rgb(name: &str) -> [u8; 3] {
    COLOURS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or([90, 90, 90], |(_, c)| *c)
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub form: &'static str,
    pub colour: &'static str,
    at: [f64; 4],
}

#[derive(Clone, Debug)]
pub struct Sketchpad {
    pub shapes: Vec<Shape>,
    selected: Option<usize>,
    undo: Vec<Vec<Shape>>,
    open: bool,
}

impl Default for Sketchpad {
    fn default() -> Self {
        Self::new()
    }
}

impl Sketchpad {
    pub fn new() -> Self {
        let shape = |form, colour, at| Shape { form, colour, at };
        Self {
            shapes: vec![
                shape("circle", "red", [240.0, 140.0, 120.0, 120.0]),
                shape("square", "blue", [470.0, 170.0, 110.0, 110.0]),
                shape("triangle", "green", [690.0, 130.0, 130.0, 120.0]),
                shape("circle", "yellow", [330.0, 380.0, 90.0, 90.0]),
                shape("square", "orange", [600.0, 400.0, 150.0, 80.0]),
            ],
            selected: None,
            undo: Vec::new(),
            open: true,
        }
    }

    fn remember(&mut self) {
        self.undo.push(self.shapes.clone());
    }
    fn delete(&mut self) {
        if let Some(i) = self.selected.take() {
            self.remember();
            self.shapes.remove(i);
        }
    }
}

impl App for Sketchpad {
    fn windows(&self) -> Vec<Win> {
        let main = Win::new("main", "Untitled sketch", [130.0, 70.0, 940.0, 640.0]);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        let drawn = |mut n: Node| {
            n.drawn_only = true;
            n
        };
        for (i, (name, c)) in COLOURS.iter().enumerate() {
            let mut n = Node::new("image", format!("colour:{name}"), format!("{name} swatch"));
            n.paint = Some(Paint::Square(*c));
            ui.put(drawn(n), 30.0, 90.0 + 54.0 * i as f64, 40.0, 40.0);
        }
        for (i, s) in self.shapes.iter().enumerate() {
            let c = rgb(s.colour);
            let mut n = Node::new(
                "image",
                format!("shape:{i}"),
                format!("{} {}", s.colour, s.form),
            );
            n.states.selected = self.selected == Some(i);
            n.paint = Some(match s.form {
                "circle" => Paint::Circle(c),
                "triangle" => Paint::Triangle(c),
                _ => Paint::Square(c),
            });
            let [x, y, w, h] = s.at;
            ui.put(drawn(n), x, y, w, h);
        }
        for (i, (key, word)) in [
            ("delete", "Delete"),
            ("undo", "Undo"),
            ("copy", "Duplicate"),
        ]
        .iter()
        .enumerate()
        {
            let mut n = button(*key, *word);
            n.role = "text";
            n.ocr = true;
            ui.put(n, 180.0 + 130.0 * i as f64, 580.0, 110.0, 30.0);
        }
    }

    fn press(&mut self, _: &str, key: &str, _: Press, _: &mut Shared) {
        if let Some(i) = key.strip_prefix("shape:").and_then(|i| i.parse().ok()) {
            self.selected = Some(i);
        } else if let Some(name) = key.strip_prefix("colour:") {
            let colour = COLOURS.iter().find(|(n, _)| *n == name);
            if let (Some(i), Some((colour, _))) = (self.selected, colour)
                && self.shapes[i].colour != *colour
            {
                self.remember();
                self.shapes[i].colour = colour;
            }
        } else {
            match key {
                "delete" => self.delete(),
                "undo" => {
                    self.shapes = self.undo.pop().unwrap_or(std::mem::take(&mut self.shapes));
                    self.selected = None;
                }
                "copy" => {
                    if let Some(mut s) = self.selected.and_then(|i| self.shapes.get(i).cloned()) {
                        self.remember();
                        s.at[0] += 30.0;
                        s.at[1] += 30.0;
                        self.shapes.push(s);
                        self.selected = Some(self.shapes.len() - 1);
                    }
                }
                _ => self.selected = None,
            }
        }
    }
    fn write(&mut self, _: &str, _: &str, _: &str, _: &mut Shared) {}
    fn shortcut(&mut self, w: &str, _: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "delete" => self.delete(),
            "cmd+z" => self.press(w, "undo", Press::Once, sh),
            "cmd+d" => self.press(w, "copy", Press::Once, sh),
            "escape" => self.selected = None,
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }
    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("Edit>Undo", "cmd+z"),
            shortcut("Edit>Delete", "delete"),
            shortcut("Edit>Duplicate", "cmd+d"),
            shortcut("File>Close", "cmd+w"),
        ]
    }
    fn reopen(&mut self) {
        self.open = true;
    }
    fn facts(&self, out: &mut Facts) {
        for (i, s) in self.shapes.iter().enumerate() {
            out.insert(format!("shape:{i}"), format!("{} {}", s.colour, s.form));
        }
    }
}
