//! System Settings as data: a list of panes, each with ordinary controls and sometimes a sheet.

use crate::sim::{
    app::{App, Command, Press, Win, press, shortcut},
    plain,
    shared::{Facts, MenuItem, Shared, item},
    ui::{Node, Ui, button, field, heading, popup, row, switch, text},
};

#[derive(Clone, Debug)]
pub enum Control {
    Switch(&'static str, bool),
    Choice(&'static str, &'static [&'static str], usize),
    Radio(&'static str, &'static [&'static str], usize),
    /// In percent of its way. A click on it does nothing.
    Slider(&'static str, u8),
    Words(&'static str),
    /// Opens a sheet with more controls. They count only once Done is pressed.
    Sheet(&'static str, Vec<Control>),
}

use Control::{Choice, Radio, Sheet, Slider, Switch, Words};

const CORNER: &[&str] = &[
    "–",
    "Mission Control",
    "Desktop",
    "Lock Screen",
    "Quick Note",
];
const SOUNDS: &[&str] = &[
    "Boop",
    "Breeze",
    "Bubble",
    "Crystal",
    "Funky",
    "Heroine",
    "Submarine",
];

#[derive(Clone, Debug)]
struct Pane {
    name: &'static str,
    controls: Vec<Control>,
}

fn panes() -> Vec<Pane> {
    let pane = |name, controls| Pane { name, controls };
    let plain = |name| {
        let on = Switch("Show in menu bar", true);
        pane(name, vec![Words("These options apply to this Mac."), on])
    };
    vec![
        pane(
            "Wi-Fi",
            vec![
                Switch("Wi-Fi", true),
                Words("Adler Home, Connected"),
                Words("Known Networks"),
                Choice("Ask to join networks", &["Off", "Notify", "Ask"], 1),
            ],
        ),
        pane(
            "Bluetooth",
            vec![
                Switch("Bluetooth", true),
                Words(
                    "This Mac is visible as “Noa’s MacBook Pro” while Bluetooth settings are open.",
                ),
                Words("Harbour Buds, Connected"),
                Words("Magic Keyboard, Not Connected"),
            ],
        ),
        plain("Network"),
        plain("VPN"),
        plain("Battery"),
        plain("General"),
        pane(
            "Accessibility",
            vec![
                Switch("Reduce motion", false),
                Switch("Increase contrast", false),
                Switch("Reduce transparency", false),
            ],
        ),
        pane(
            "Appearance",
            vec![
                Radio("Appearance", &["Auto", "Light", "Dark"], 1),
                Choice(
                    "Accent color",
                    &[
                        "Multicolour",
                        "Blue",
                        "Purple",
                        "Pink",
                        "Red",
                        "Orange",
                        "Green",
                    ],
                    0,
                ),
                Choice("Sidebar icon size", &["Small", "Medium", "Large"], 1),
                Switch("Tint window background with wallpaper color", true),
                Radio(
                    "Show scroll bars",
                    &["Automatically", "When scrolling", "Always"],
                    0,
                ),
            ],
        ),
        plain("Menu Bar"),
        plain("Siri"),
        pane(
            "Desktop & Dock",
            vec![
                Slider("Size", 40),
                Slider("Magnification", 10),
                Choice("Position on screen", &["Left", "Bottom", "Right"], 1),
                Choice(
                    "Minimise windows using",
                    &["Genie Effect", "Scale Effect"],
                    0,
                ),
                Switch("Minimise windows into application icon", false),
                Switch("Automatically hide and show the Dock", false),
                Switch("Animate opening applications", true),
                Switch("Show indicators for open applications", true),
                Switch("Show suggested and recent apps in Dock", true),
                Choice("Default web browser", &["Safari", "Google Chrome"], 0),
                Switch(
                    "Automatically rearrange Spaces based on most recent use",
                    true,
                ),
                Sheet(
                    "Hot Corners…",
                    vec![
                        Choice("Top left corner", CORNER, 0),
                        Choice("Top right corner", CORNER, 0),
                        Choice("Bottom left corner", CORNER, 0),
                        Choice("Bottom right corner", CORNER, 4),
                    ],
                ),
            ],
        ),
        pane(
            "Displays",
            vec![
                Slider("Brightness", 70),
                Switch("Automatically adjust brightness", true),
                Switch("True Tone", true),
            ],
        ),
        plain("Screen Saver"),
        plain("Wallpaper"),
        pane(
            "Notifications",
            vec![
                Choice("Show previews", &["Always", "When Unlocked", "Never"], 1),
                Switch("Allow notifications when the display is sleeping", false),
                Switch("Allow notifications when the screen is locked", true),
                Switch(
                    "Allow notifications when mirroring or sharing the display",
                    false,
                ),
            ],
        ),
        pane(
            "Sound",
            vec![
                Choice("Alert sound", SOUNDS, 0),
                Choice(
                    "Play sound effects through",
                    &["Selected Sound Output Device", "MacBook Pro Speakers"],
                    0,
                ),
                Slider("Alert volume", 60),
                Switch("Play sound on startup", true),
                Switch("Play user interface sound effects", true),
                Switch("Play feedback when volume is changed", false),
                Slider("Output volume", 45),
            ],
        ),
        plain("Focus"),
        plain("Screen Time"),
        plain("Lock Screen"),
        plain("Privacy & Security"),
        plain("Touch ID & Password"),
        plain("Users & Groups"),
        plain("Internet Accounts"),
        plain("Game Center"),
        plain("iCloud"),
        plain("Wallet & Apple Pay"),
        pane(
            "Keyboard",
            vec![
                Slider("Key repeat rate", 80),
                Slider("Delay until repeat", 50),
                Switch("Adjust keyboard brightness in low light", true),
                Choice(
                    "Press the globe key to",
                    &["Do Nothing", "Change Input Source", "Show Emoji & Symbols"],
                    2,
                ),
                Switch("Keyboard navigation", false),
            ],
        ),
        pane(
            "Trackpad",
            vec![
                Slider("Tracking speed", 50),
                Choice("Click", &["Light", "Medium", "Firm"], 1),
                Switch("Tap to click", false),
                Switch("Natural scrolling", true),
            ],
        ),
        plain("Printers & Scanners"),
    ]
}

#[derive(Clone, Debug)]
pub struct Settings {
    panes: Vec<Pane>,
    shown: usize,
    search: String,
    /// The open sheet and its unsaved controls.
    sheet: Option<(usize, Vec<Control>)>,
    open: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

impl Settings {
    pub fn new() -> Self {
        Self {
            panes: panes(),
            shown: 5,
            search: String::new(),
            sheet: None,
            open: true,
        }
    }

    pub fn show(&mut self, pane: &str) {
        let at = self.panes.iter().position(|p| p.name == pane);
        self.shown = at.unwrap_or(self.shown);
        self.sheet = None;
    }

    /// The setting as words, such as `on` or `Submarine`.
    pub fn get(&self, pane: &str, control: &str) -> Option<String> {
        let mut out = Facts::new();
        self.facts(&mut out);
        out.remove(&format!("setting:{pane}/{control}"))
    }

    /// Another state than the usual one, from the start.
    pub fn set_switch(&mut self, pane: &str, name: &str, to: bool) {
        let panes = self.panes.iter_mut().filter(|p| p.name == pane);
        for c in panes.flat_map(|p| &mut p.controls) {
            if let Switch(n, on) = c
                && *n == name
            {
                *on = to;
            }
        }
    }

    fn controls(&mut self) -> &mut Vec<Control> {
        match &mut self.sheet {
            Some((_, c)) => c,
            None => &mut self.panes[self.shown].controls,
        }
    }

    fn found(&self) -> Vec<usize> {
        let wanted = plain(&self.search);
        (0..self.panes.len())
            .filter(|i| {
                let p = &self.panes[*i];
                let inside = p.controls.iter().any(|c| match c {
                    Switch(n, _) | Choice(n, ..) | Radio(n, ..) | Slider(n, _) | Sheet(n, _) => {
                        plain(n).contains(&wanted)
                    }
                    Words(_) => false,
                });
                plain(p.name).contains(&wanted) || inside
            })
            .collect()
    }

    fn write_out(prefix: &str, controls: &[Control], out: &mut Facts) {
        for c in controls {
            let (name, value) = match c {
                Switch(n, on) => (n, if *on { "on" } else { "off" }.to_string()),
                Choice(n, all, i) | Radio(n, all, i) => (n, all[*i].to_string()),
                Sheet(n, inner) => {
                    Self::write_out(&format!("{prefix}/{n}"), inner, out);
                    continue;
                }
                Slider(n, v) => (n, shown(*v)),
                Words(_) => continue,
            };
            out.insert(format!("{prefix}/{name}"), value);
        }
    }
}

/// The value of a slider as Accessibility reports it, from 0 to 1.
fn shown(percent: u8) -> String {
    format!("{:.2}", f32::from(percent) / 100.0)
}

/// `place` keeps the controls of a sheet apart from those of the pane behind it, which stay on screen.
fn draw(place: &str, controls: &[Control], ui: &mut Ui<'_>) {
    for (i, c) in controls.iter().enumerate() {
        let key = format!("{place}:{i}");
        match c {
            Switch(n, on) => {
                ui.add(text(*n));
                ui.beside(switch(key, *n, *on));
            }
            // These have no name of their own. The words beside them say what they are.
            Choice(n, all, at) => {
                ui.add(text(*n));
                ui.beside(popup(key, "", all[*at]));
            }
            Radio(n, all, at) => {
                ui.add(text(*n));
                for (j, option) in all.iter().enumerate() {
                    let mut r = Node::new("radio", format!("{key}:{j}"), *option);
                    r.states.checked = Some(j == *at);
                    ui.beside(r);
                }
            }
            Slider(n, v) => {
                ui.add(text(*n));
                let slider = Node::new("slider", key, "");
                ui.beside(slider.value(shown(*v)));
            }
            Words(w) => {
                ui.add(text(*w));
            }
            Sheet(n, _) => {
                ui.add(button(key, *n));
            }
        }
    }
}

impl App for Settings {
    fn windows(&self) -> Vec<Win> {
        let title = self.panes[self.shown].name;
        let main = Win::new("main", title, [260.0, 70.0, 760.0, 740.0]).modal(self.sheet.is_some());
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.area(Some("outline \"Sidebar\""), [0.0, 40.0, 220.0, 690.0], 24.0);
        ui.add(field("search", "Search", self.search.clone()));
        ui.add(button("", "Noa Adler, Apple Account"));
        for i in self.found() {
            let p = &self.panes[i];
            ui.add(row(format!("pane:{i}"), p.name).selected(i == self.shown));
        }
        ui.bar(Some("toolbar"), 230.0, 6.0, 500.0);
        ui.add(button("", "Back").off(true));
        ui.add(button("", "Forward").off(true));
        ui.area(None, [240.0, 44.0, 500.0, 680.0], 40.0);
        let pane = &self.panes[self.shown];
        ui.add(heading(pane.name));
        draw("set", &pane.controls, ui);
        ui.add(button("", "Help"));
        if let Some((_, controls)) = &self.sheet {
            ui.area(Some("sheet"), [200.0, 120.0, 460.0, 420.0], 40.0);
            draw("sheet", controls, ui);
            ui.add(button("done", "Done"));
        }
    }

    fn press(&mut self, _: &str, key: &str, _: Press, sh: &mut Shared) {
        if let Some(i) = key.strip_prefix("pane:").and_then(|i| i.parse().ok()) {
            if self.sheet.is_none() && i < self.panes.len() {
                self.shown = i;
            }
            return;
        }
        if key == "done" {
            if let Some((at, new)) = self.sheet.take()
                && let Some(Sheet(_, old)) = self.panes[self.shown].controls.get_mut(at)
            {
                *old = new;
            }
            return;
        }
        let in_sheet = self.sheet.is_some();
        let place = if in_sheet { "sheet" } else { "set" };
        // The sheet lies over the pane, so nothing behind it can be pressed.
        let Some(rest) = key.strip_prefix(place).and_then(|k| k.strip_prefix(':')) else {
            return;
        };
        let mut parts = rest.split(':').map(str::parse::<usize>);
        let (Some(Ok(at)), option) = (parts.next(), parts.next()) else {
            return;
        };
        let mut open = None;
        match (self.controls().get_mut(at), option) {
            (Some(Switch(_, on)), _) => *on = !*on,
            (Some(Choice(_, all, i) | Radio(_, all, i)), Some(Ok(o))) if o < all.len() => *i = o,
            (Some(Choice(_, all, i)), None) => {
                let items = all.iter().enumerate().map(|(j, name)| MenuItem {
                    ticked: Some(j == *i),
                    ..item(format!("{place}:{at}:{j}"), *name)
                });
                sh.menu = Some(items.collect());
            }
            (Some(Sheet(_, inner)), _) if !in_sheet => open = Some((at, inner.clone())),
            _ => {}
        }
        if open.is_some() {
            self.sheet = open;
        }
    }

    fn slide(&mut self, _: &str, key: &str, to: u8) -> bool {
        let place = if self.sheet.is_some() {
            "sheet:"
        } else {
            "set:"
        };
        let at = key
            .strip_prefix(place)
            .and_then(|i| i.parse::<usize>().ok());
        match at.and_then(|i| self.controls().get_mut(i)) {
            Some(Slider(_, v)) => {
                *v = to;
                true
            }
            _ => false,
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if key == "search" {
            self.search = text.into();
        }
    }

    fn shortcut(&mut self, w: &str, _: &str, keys: &str, sh: &mut Shared) -> bool {
        match keys {
            "escape" if self.sheet.is_some() => self.sheet = None,
            "return" if self.sheet.is_some() => self.press(w, "done", Press::Once, sh),
            "cmd+f" => sh.focus("search"),
            "cmd+w" => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        let mut all = vec![
            shortcut("File>Close", "cmd+w"),
            shortcut("View>Search", "cmd+f"),
        ];
        for (path, key) in [
            ("View>Wi-Fi", "pane:0"),
            ("View>Bluetooth", "pane:1"),
            ("View>Appearance", "pane:7"),
            ("View>Desktop & Dock", "pane:10"),
            ("View>Sound", "pane:15"),
        ] {
            all.push(press(path, key));
        }
        all
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    fn facts(&self, out: &mut Facts) {
        for p in &self.panes {
            Self::write_out(&format!("setting:{}", p.name), &p.controls, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_open_the_pane_they_name() {
        let s = Settings::new();
        for c in s.commands() {
            if let crate::sim::app::Does::Press(key) = c.does {
                let i: usize = key[5..].parse().unwrap();
                assert_eq!(c.path.strip_prefix("View>"), Some(s.panes[i].name));
            }
        }
    }
}
