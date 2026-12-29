//! Simple pictures of a window for the look step: boxes, words in a small bitmap font, and shapes.

use super::{
    View,
    ui::{Node, Paint},
};
use contract::Rect;

/// Five columns for each character from space to `~`, lowest bit at the top.
const FONT: &[u8; 95 * 5] = b"\
    \x00\x00\x00\x00\x00\x00\x00\x5f\x00\x00\x00\x07\x00\x07\x00\x14\x7f\x14\x7f\x14\
    \x24\x2a\x7f\x2a\x12\x23\x13\x08\x64\x62\x36\x49\x56\x20\x50\x00\x08\x07\x03\x00\
    \x00\x1c\x22\x41\x00\x00\x41\x22\x1c\x00\x2a\x1c\x7f\x1c\x2a\x08\x08\x3e\x08\x08\
    \x00\x80\x70\x30\x00\x08\x08\x08\x08\x08\x00\x00\x60\x60\x00\x20\x10\x08\x04\x02\
    \x3e\x51\x49\x45\x3e\x00\x42\x7f\x40\x00\x72\x49\x49\x49\x46\x21\x41\x49\x4d\x33\
    \x18\x14\x12\x7f\x10\x27\x45\x45\x45\x39\x3c\x4a\x49\x49\x31\x41\x21\x11\x09\x07\
    \x36\x49\x49\x49\x36\x46\x49\x49\x29\x1e\x00\x00\x14\x00\x00\x00\x40\x34\x00\x00\
    \x00\x08\x14\x22\x41\x14\x14\x14\x14\x14\x00\x41\x22\x14\x08\x02\x01\x59\x09\x06\
    \x3e\x41\x5d\x59\x4e\x7c\x12\x11\x12\x7c\x7f\x49\x49\x49\x36\x3e\x41\x41\x41\x22\
    \x7f\x41\x41\x41\x3e\x7f\x49\x49\x49\x41\x7f\x09\x09\x09\x01\x3e\x41\x41\x51\x73\
    \x7f\x08\x08\x08\x7f\x00\x41\x7f\x41\x00\x20\x40\x41\x3f\x01\x7f\x08\x14\x22\x41\
    \x7f\x40\x40\x40\x40\x7f\x02\x1c\x02\x7f\x7f\x04\x08\x10\x7f\x3e\x41\x41\x41\x3e\
    \x7f\x09\x09\x09\x06\x3e\x41\x51\x21\x5e\x7f\x09\x19\x29\x46\x26\x49\x49\x49\x32\
    \x03\x01\x7f\x01\x03\x3f\x40\x40\x40\x3f\x1f\x20\x40\x20\x1f\x3f\x40\x38\x40\x3f\
    \x63\x14\x08\x14\x63\x03\x04\x78\x04\x03\x61\x59\x49\x4d\x43\x00\x7f\x41\x41\x41\
    \x02\x04\x08\x10\x20\x00\x41\x41\x41\x7f\x04\x02\x01\x02\x04\x40\x40\x40\x40\x40\
    \x00\x03\x07\x08\x00\x20\x54\x54\x78\x40\x7f\x28\x44\x44\x38\x38\x44\x44\x44\x28\
    \x38\x44\x44\x28\x7f\x38\x54\x54\x54\x18\x00\x08\x7e\x09\x02\x18\xa4\xa4\x9c\x78\
    \x7f\x08\x04\x04\x78\x00\x44\x7d\x40\x00\x20\x40\x40\x3d\x00\x7f\x10\x28\x44\x00\
    \x00\x41\x7f\x40\x00\x7c\x04\x78\x04\x78\x7c\x08\x04\x04\x78\x38\x44\x44\x44\x38\
    \xfc\x18\x24\x24\x18\x18\x24\x24\x18\xfc\x7c\x08\x04\x04\x08\x48\x54\x54\x54\x24\
    \x04\x04\x3f\x44\x24\x3c\x40\x40\x20\x7c\x1c\x20\x40\x20\x1c\x3c\x40\x30\x40\x3c\
    \x44\x28\x10\x28\x44\x4c\x90\x90\x90\x7c\x44\x64\x54\x4c\x44\x00\x08\x36\x41\x00\
    \x00\x00\x77\x00\x00\x00\x41\x36\x08\x00\x02\x01\x02\x04\x02";
/// Width of one character with the space after it, before scaling.
const PITCH: i64 = 6;

const WINDOW: [u8; 3] = [246, 246, 248];
const INK: [u8; 3] = [30, 30, 32];
const GREY: [u8; 3] = [150, 150, 155];
const BLUE: [u8; 3] = [10, 96, 220];
const WHITE: [u8; 3] = [255, 255, 255];
const SELECTED: [u8; 3] = [205, 225, 255];
const EDGE: [u8; 3] = [200, 200, 205];

struct Canvas {
    w: i64,
    h: i64,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(w: i64, h: i64) -> Self {
        let rgb = WINDOW.repeat((w * h) as usize);
        Self { w, h, rgb }
    }
    fn dot(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            let at = ((y * self.w + x) * 3) as usize;
            self.rgb[at..at + 3].copy_from_slice(&c);
        }
    }
    fn fill(&mut self, [x, y, w, h]: [i64; 4], c: [u8; 3], inside: impl Fn(f64, f64) -> bool) {
        for i in 0..h {
            for j in 0..w {
                // From -1 to 1 in both directions.
                let u = (j as f64 + 0.5) / w as f64 * 2.0 - 1.0;
                let v = (i as f64 + 0.5) / h as f64 * 2.0 - 1.0;
                if inside(u, v) {
                    self.dot(x + j, y + i, c);
                }
            }
        }
    }
    fn frame(&mut self, [x, y, w, h]: [i64; 4], c: [u8; 3]) {
        for j in 0..w {
            self.dot(x + j, y, c);
            self.dot(x + j, y + h - 1, c);
        }
        for i in 0..h {
            self.dot(x, y + i, c);
            self.dot(x + w - 1, y + i, c);
        }
    }
    /// One line in the middle of a box, in small letters if large ones do not fit.
    fn words(&mut self, text: &str, [x, y, width, height]: [i64; 4], c: [u8; 3]) {
        let long = text.chars().count() as i64;
        let scale = if height >= 16 && (long * PITCH * 2 <= width || width > 400) {
            2
        } else {
            1
        };
        let y = y + (height - 7 * scale).max(0) / 2;
        let fits = (width / (PITCH * scale)).max(0) as usize;
        for (n, letter) in text.chars().take(fits).enumerate() {
            let letter = match letter {
                ' '..='~' => letter,
                '’' | '‘' => '\'',
                '“' | '”' => '"',
                '–' | '—' => '-',
                _ => '.',
            };
            let at = (letter as usize - 32) * 5;
            for (col, bits) in FONT[at..at + 5].iter().enumerate() {
                for line in (0..8).filter(|l| bits >> l & 1 == 1) {
                    let left = x + (n as i64 * PITCH + col as i64) * scale;
                    let corner = [left, y + line * scale, scale, scale];
                    self.fill(corner, c, |_, _| true);
                }
            }
        }
    }
}

/// The window as a PNG, one pixel per point.
pub fn draw(v: &View) -> Vec<u8> {
    let frame = v.win.frame;
    let mut c = Canvas::new(frame.w as i64, frame.h as i64);
    let has_toolbar = v
        .nodes
        .iter()
        .any(|n| n.frame.y < frame.y + 36.0 && n.frame.x > frame.x + 85.0);
    if !has_toolbar {
        c.words(&v.win.title, [110, 6, 700, 26], GREY);
    }
    // A sheet hides what is behind it.
    let is_sheet = |n: &Node| {
        n.group
            .as_deref()
            .is_some_and(|g| g.starts_with("sheet") || g.starts_with("dialog"))
    };
    let (front, back): (Vec<&Node>, Vec<&Node>) = v
        .nodes
        .iter()
        .filter(|n| n.visible)
        .partition(|n| is_sheet(n));
    for n in back {
        paint(&mut c, n, frame);
    }
    if let Some(around) = bounds(&front) {
        let b = place(around, frame);
        let b = [b[0] - 20, b[1] - 20, b[2] + 40, b[3] + 40];
        c.fill(b, WHITE, |_, _| true);
        c.frame(b, GREY);
    }
    for n in front {
        paint(&mut c, n, frame);
    }
    encode(&c)
}

fn bounds(nodes: &[&Node]) -> Option<Rect> {
    nodes.iter().map(|n| n.frame).reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect {
            x,
            y,
            w: (a.x + a.w).max(b.x + b.w) - x,
            h: (a.y + a.h).max(b.y + b.h) - y,
        }
    })
}

fn place(f: Rect, window: Rect) -> [i64; 4] {
    [
        (f.x - window.x) as i64,
        (f.y - window.y) as i64,
        f.w as i64,
        f.h as i64,
    ]
}

fn paint(c: &mut Canvas, n: &Node, window: Rect) {
    let at = place(n.frame, window);
    let [x, y, w, h] = at;
    if let Some(shape) = n.paint {
        if n.states.selected {
            c.frame([x - 5, y - 5, w + 10, h + 10], BLUE);
            c.frame([x - 4, y - 4, w + 8, h + 8], BLUE);
        }
        match shape {
            Paint::Square(rgb) => c.fill(at, rgb, |_, _| true),
            Paint::Circle(rgb) => c.fill(at, rgb, |u, v| u * u + v * v <= 1.0),
            Paint::Triangle(rgb) => c.fill(at, rgb, |u, v| u.abs() <= (v + 1.0) / 2.0),
        }
        return;
    }
    if n.states.selected {
        c.fill(at, SELECTED, |_, _| true);
    }
    if n.role == "editor" {
        // An empty page. What stands on it is drawn on top.
        c.fill(at, WHITE, |_, _| true);
        c.frame(at, EDGE);
        return;
    }
    let boxed = matches!(n.role, "button" | "field" | "popup" | "checkbox" | "switch");
    if boxed {
        c.fill(at, WHITE, |_, _| true);
        c.frame(at, if n.states.focused { BLUE } else { EDGE });
    }
    let ink = match n.role {
        _ if n.states.disabled => GREY,
        "link" => BLUE,
        "image" => GREY,
        _ => INK,
    };
    let mark = match n.states.checked {
        Some(true) => "[x] ",
        Some(false) => "[ ] ",
        None => "",
    };
    let value = n.value.as_deref().filter(|_| !n.secure).unwrap_or_default();
    let words = match n.role {
        "text" => n.name.clone(),
        _ if value.is_empty() => format!("{mark}{}", n.name),
        _ if n.name.is_empty() => value.to_string(),
        _ => format!("{}: {value}", n.name),
    };
    c.words(&words, [x + 4, y, w - 8, h], ink);
}

fn encode(c: &Canvas) -> Vec<u8> {
    let mut out = Vec::new();
    let mut png = png::Encoder::new(&mut out, c.w as u32, c.h as u32);
    png.set_color(png::ColorType::Rgb);
    png.set_depth(png::BitDepth::Eight);
    png.set_compression(png::Compression::Fast);
    // Writing to memory fails only if the sizes above do not match the data.
    let written = png
        .write_header()
        .and_then(|mut w| w.write_image_data(&c.rgb));
    debug_assert!(written.is_ok(), "{written:?}");
    out
}
