//! Safari with tabs, an address field and pages that take a while to load.

use super::{
    canvas::PLACE,
    sites::{Page, Sites, open_page},
};
use crate::sim::{
    app::{App, Carried, Command, Press, Win, shortcut},
    shared::{Facts, Shared},
    ui::{Node, Ui, button, field},
};

#[derive(Clone, Debug)]
pub struct Tab {
    pub url: String,
    before: Vec<String>,
    page: Page,
    /// The look at which the page is there.
    ready: u64,
    build: u32,
}

#[derive(Clone, Debug)]
pub struct Browser {
    pub tabs: Vec<Tab>,
    pub at: usize,
    pub sites: Sites,
    /// What is being typed into the address field.
    typing: Option<String>,
    builds: u32,
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// Turns what was typed into an address, or into a search if it is not one.
fn address(typed: &str) -> String {
    let t = typed.trim();
    if t.contains("://") {
        t.into()
    } else if t.contains('.') && !t.contains(' ') {
        format!("https://{t}")
    } else {
        format!("https://duckduckgo.com/?q={}", t.replace(' ', "+"))
    }
}

impl Default for Browser {
    fn default() -> Self {
        Self::new()
    }
}

impl Browser {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            at: 0,
            sites: Sites::default(),
            typing: None,
            builds: 0,
        }
    }

    fn load(&mut self, url: &str, tick: u64) -> Tab {
        self.builds += 1;
        let (page, looks) = open_page(url, &mut self.sites);
        Tab {
            url: url.into(),
            before: Vec::new(),
            page,
            ready: tick + looks,
            build: self.builds,
        }
    }

    /// In a new tab, as links from other apps do.
    pub fn open(&mut self, url: &str, sh: &mut Shared) {
        let tab = self.load(&address(url), sh.tick);
        self.tabs.push(tab);
        self.at = self.tabs.len() - 1;
        self.typing = None;
    }

    /// Already loaded. For the state a task starts from.
    pub fn open_now(&mut self, url: &str) {
        let mut tab = self.load(url, 0);
        tab.ready = 0;
        self.tabs.push(tab);
        self.at = self.tabs.len() - 1;
    }

    fn go(&mut self, url: &str, sh: &mut Shared) {
        self.typing = None;
        let mut next = self.load(url, sh.tick);
        match self.tabs.get_mut(self.at) {
            Some(now) => {
                next.before = std::mem::take(&mut now.before);
                next.before.push(now.url.clone());
                *now = next;
            }
            None => self.tabs.push(next),
        }
        sh.focus("");
    }

    /// The page in front, once it is there.
    fn page(&self) -> Option<Page> {
        self.tabs.get(self.at).map(|t| t.page.clone())
    }

    pub fn url(&self) -> &str {
        self.tabs.get(self.at).map_or("", |t| t.url.as_str())
    }

    /// The booking form of the tab in front, if it shows one.
    pub fn answers(&self) -> Option<&std::collections::BTreeMap<&'static str, String>> {
        self.tabs.get(self.at)?.page.answers()
    }

    /// What was typed into the address field and not opened yet.
    pub fn typed(&self) -> Option<&str> {
        self.typing.as_deref()
    }

    /// The name on the form for the permit, if the tab in front shows it.
    pub fn applicant(&self) -> Option<&str> {
        self.tabs.get(self.at)?.page.applicant()
    }

    pub fn wants_offers(&self) -> bool {
        self.tabs
            .get(self.at)
            .is_some_and(|t| t.page.wants_offers())
    }

    /// What the person does by hand on the sign-in page.
    pub fn sign_in(&mut self) {
        self.sites.signed_in = true;
        let at = self.at;
        let url = self.url().to_string();
        self.open_now(&url);
        self.tabs.swap_remove(at);
        self.at = at.min(self.tabs.len() - 1);
    }

    fn step(&mut self, by: usize) {
        self.at = (self.at + by) % self.tabs.len().max(1);
        self.typing = None;
    }

    fn close(&mut self, at: usize) {
        if at < self.tabs.len() {
            self.tabs.remove(at);
            if self.at > at || self.at >= self.tabs.len() {
                self.at = self.at.saturating_sub(1);
            }
        }
    }

    /// Hand an input to the page, and do what it asks for.
    fn on_page(
        &mut self,
        sh: &mut Shared,
        f: impl FnOnce(&mut Page, &mut Sites, &mut Shared) -> Next,
    ) {
        let Some(tab) = self.tabs.get_mut(self.at) else {
            return;
        };
        if sh.tick < tab.ready {
            return;
        }
        match f(&mut tab.page, &mut self.sites, sh) {
            Next::Stay => {}
            Next::Rebuild(looks) => {
                self.builds += 1;
                tab.build = self.builds;
                tab.ready = sh.tick + looks;
            }
            Next::Go(url) => self.go(&url, sh),
        }
    }
}

/// What a page wants after an input.
pub enum Next {
    Stay,
    /// Draw everything again after so many looks. Old references die.
    Rebuild(u64),
    Go(String),
}

impl App for Browser {
    fn windows(&self) -> Vec<Win> {
        let title = self.tabs.get(self.at).map(|t| t.page.title(&self.sites));
        title
            .map(|t| Win::new("main", t, [60.0, 26.0, 1300.0, 890.0]))
            .into_iter()
            .collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, sh: &Shared) {
        let Some(tab) = self.tabs.get(self.at) else {
            return;
        };
        ui.bar(Some("toolbar"), 90.0, 8.0, 1190.0);
        ui.add(button("", "Show Sidebar"));
        ui.add(button("back", "Back").off(tab.before.is_empty()));
        ui.add(button("forward", "Forward").off(true));
        ui.add(button("", "Page Menu"));
        let shown = self.typing.clone().unwrap_or_else(|| host(&tab.url).into());
        ui.add(
            field("address", "Smart Search Field", shown)
                .id("WEB_BROWSER_ADDRESS_AND_SEARCH_FIELD"),
        );
        ui.add(button("reload", "Reload this page"));
        ui.add(button("", "Downloads"));
        ui.add(button("", "Share"));
        ui.add(button("new-tab", "New Tab"));
        ui.add(button("", "Show Tab Overview"));
        ui.bar(Some("group \"Favourites Bar\""), 10.0, 36.0, 1280.0);
        for name in [
            "Post",
            "Weather",
            "Maps",
            "Translate",
            "Work",
            "School",
            "Recipes",
            "Library",
            "Bank",
        ] {
            ui.add(button("", name)).frame.h = 20.0;
        }
        ui.bar(Some("tabs \"Tab Bar\""), 10.0, 58.0, 1280.0);
        for (i, t) in self.tabs.iter().enumerate() {
            ui.add(
                Node::new("tab", format!("tab:{i}"), t.page.title(&self.sites))
                    .selected(i == self.at),
            );
            ui.add(button(format!("close-tab:{i}"), "Close Tab"));
        }
        let first = ui.nodes.len();
        let group = format!("page \"{}\"", tab.page.title(&self.sites));
        ui.area(Some(&group), [10.0, 90.0, 1270.0, 790.0], 26.0);
        if sh.tick < tab.ready {
            ui.add(Node::new("progress", "", "Loading").value("0.3"));
        } else {
            tab.page.draw(ui, &self.sites);
        }
        for n in &mut ui.nodes[first..] {
            n.build = tab.build;
            if !n.key.is_empty() {
                n.key = format!("page:{}", n.key);
            }
        }
    }

    fn press(&mut self, _: &str, key: &str, _: Press, sh: &mut Shared) {
        if let Some(key) = key.strip_prefix("page:") {
            return self.on_page(sh, |p, sites, sh| p.press(key, sites, sh));
        }
        let number = |prefix: &str| key.strip_prefix(prefix).and_then(|i| i.parse().ok());
        if let Some(i) = number("tab:") {
            self.at = i;
            self.typing = None;
        } else if let Some(i) = number("close-tab:") {
            self.close(i);
        } else {
            match key {
                "back" => {
                    let last = self.tabs.get_mut(self.at).and_then(|t| t.before.pop());
                    if let Some(url) = last {
                        self.go(&url, sh);
                        if let Some(t) = self.tabs.get_mut(self.at) {
                            t.before.pop();
                        }
                    }
                }
                "new-tab" => {
                    self.open_now("about:start");
                    sh.focus("address");
                }
                "reload" => {
                    let url = self.url().to_string();
                    self.go(&url, sh);
                    if let Some(t) = self.tabs.get_mut(self.at) {
                        t.before.pop();
                    }
                }
                // Choices in a menu that the page opened.
                key => self.on_page(sh, |p, sites, sh| p.press(key, sites, sh)),
            }
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, sh: &mut Shared) {
        if let (Some(key), Some(Page::Paper(kind))) = (key.strip_prefix("page:"), self.page()) {
            if key == PLACE {
                self.sites.papers.type_in(kind, text);
            } else {
                self.sites.papers.write(kind, key, text);
            }
        } else if key == "address" {
            self.typing = Some(text.into());
        } else if let Some(key) = key.strip_prefix("page:") {
            self.on_page(sh, |p, _, _| {
                p.write(key, text);
                Next::Stay
            });
        }
    }

    fn shortcut(&mut self, w: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        if let (Some(key), Some(Page::Paper(kind))) = (focus.strip_prefix("page:"), self.page())
            && self.sites.papers.key(kind, key, keys)
        {
            if key != PLACE {
                sh.focus(format!("page:{PLACE}"));
            }
            return true;
        }
        match keys {
            "return" if focus == "address" => {
                if let Some(t) = self.typing.take() {
                    self.go(&address(&t), sh);
                }
            }
            "return" => {
                let key = focus.strip_prefix("page:").unwrap_or_default().to_string();
                self.on_page(sh, |p, sites, _| p.enter(&key, sites));
            }
            "escape" => {
                self.typing = None;
                self.on_page(sh, |p, _, _| p.escape());
            }
            "cmd+l" => {
                sh.focus("address");
                sh.selects_all = true;
            }
            "cmd+t" => self.press(w, "new-tab", Press::Once, sh),
            "cmd+w" => self.close(self.at),
            "cmd+r" => self.press(w, "reload", Press::Once, sh),
            "cmd+[" | "cmd+left" => self.press(w, "back", Press::Once, sh),
            "ctrl+tab" | "shift+cmd+]" => self.step(1),
            "ctrl+shift+tab" | "shift+cmd+[" => self.step(self.tabs.len().max(1) - 1),
            k if k.starts_with("cmd+") && k.len() == 5 && k.as_bytes()[4].is_ascii_digit() => {
                let i = usize::from(k.as_bytes()[4] - b'0');
                self.at = i.saturating_sub(1).min(self.tabs.len().saturating_sub(1));
                self.typing = None;
            }
            _ => return false,
        }
        true
    }

    fn land(&mut self, _: &str, key: &str, what: &Carried, sh: &mut Shared) -> bool {
        let (Some(key), Carried::Files(files)) = (key.strip_prefix("page:"), what) else {
            return false;
        };
        let mut is_taken = false;
        self.on_page(sh, |p, _, sh| {
            is_taken = p.drop_files(key, files, sh);
            if is_taken {
                Next::Rebuild(1)
            } else {
                Next::Stay
            }
        });
        is_taken
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("File>New Tab", "cmd+t"),
            shortcut("File>Close Tab", "cmd+w"),
            shortcut("File>Open Location…", "cmd+l"),
            shortcut("View>Reload Page", "cmd+r"),
            shortcut("History>Back", "cmd+["),
            shortcut("Window>Show Next Tab", "ctrl+tab"),
            shortcut("Window>Show Previous Tab", "ctrl+shift+tab"),
        ]
    }

    fn reopen(&mut self) {
        if self.tabs.is_empty() {
            self.open_now("about:start");
        }
    }

    fn facts(&self, out: &mut Facts) {
        self.sites.facts(out);
    }
}
