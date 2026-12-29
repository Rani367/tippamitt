//! Mail: a long inbox, a message view, and compose windows with a file panel.

use crate::sim::{
    AppId,
    app::{App, Carried, Command, Press, Win, press, shortcut},
    plain,
    shared::{Facts, Shared, item, leaf},
    ui::{Node, Ui, button, field, heading, link, popup, row, text},
};
use chrono::{Days, NaiveDate};

pub const ME: &str = "noa@adler.example";
/// Name and address of the people Mail knows.
pub const CONTACTS: &[(&str, &str)] = &[
    ("Dana Levi", "dana.levi@harbourworks.example"),
    ("Sam Okafor", "sam.okafor@harbourworks.example"),
    ("Samira Haddad", "samira.haddad@harbourworks.example"),
    ("Priya Nair", "priya@nairstudio.example"),
    ("Tom Becker", "tom.becker@harbourworks.example"),
    ("Miriam Adler", "miriam@adler.example"),
];

const BOXES: &[&str] = &[
    "Inbox",
    "VIPs",
    "Flagged",
    "Drafts",
    "Sent",
    "Junk",
    "Bin",
    "Archive",
    "Clients",
    "Invoices",
    "Newsletters",
    "Personal",
    "Projects",
    "Receipts",
    "School",
    "Travel",
    "Harbour Works",
    "Taxes 2025",
    "To read",
    "Notifications",
    "Bank",
    "Books",
    "Car",
    "Doctors",
    "Family",
    "Flat hunt",
    "Garden",
    "Halden",
    "Insurance",
    "Kindergarten",
    "Kranich",
    "Nordlicht",
    "Photos",
    "Recipes",
    "Repairs",
    "Running club",
    "Sketchpad",
    "Subscriptions",
    "Tickets",
    "Volunteering",
    "Wedding",
];

#[derive(Clone, Debug)]
pub struct Message {
    pub id: u32,
    pub from: String,
    pub address: String,
    pub subject: String,
    pub body: Vec<String>,
    pub when: String,
    pub folder: String,
    pub flagged: bool,
    pub attachments: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Letter {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<String>,
}

impl Letter {
    fn summary(&self) -> String {
        format!(
            "to={} cc={} subject={} body={} attachments={}",
            self.to,
            self.cc,
            self.subject,
            self.body,
            self.attachments.join(",")
        )
    }
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default)]
struct Panel {
    folder: String,
    selected: Option<String>,
}

#[derive(Clone, Debug)]
enum Sheet {
    Files(Panel),
    SaveDraft,
    BadAddress(String),
}

#[derive(Clone, Debug)]
pub struct Compose {
    id: u32,
    pub letter: Letter,
    sheet: Option<Sheet>,
    /// The saved draft it was opened from.
    draft: Option<usize>,
    /// In an answer the keyboard starts above the old text.
    caret: Option<usize>,
}

/// The oddities a task can switch on.
#[derive(Clone, Debug, Default)]
pub struct Quirks {
    /// The Archive button in the toolbar does nothing. The menu still works.
    pub dead_archive_button: bool,
    /// How often new mail was asked for. There never is any.
    pub fetched_in_vain: u32,
    /// The button of the file panel, once an update has given it another name.
    pub choose_is_called: Option<&'static str>,
    /// Whatever is written into the address field turns into this once the subject is written.
    pub fills_in: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub struct Mail {
    pub messages: Vec<Message>,
    pub drafts: Vec<Letter>,
    pub sent: Vec<Letter>,
    pub compose: Vec<Compose>,
    pub quirks: Quirks,
    folder: String,
    search: String,
    pub selected: Option<u32>,
    open: bool,
    next: u32,
}

/// The address a typed recipient stands for: an address, a full name, or a first name that only
/// one contact has.
pub fn address_of(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let inner = typed
        .split_once('<')
        .map_or(typed, |(_, a)| a.trim_end_matches('>'));
    if inner.contains('@') {
        return Some(inner.trim().to_lowercase());
    }
    let wanted = plain(typed);
    let full = CONTACTS.iter().find(|(n, _)| plain(n) == wanted);
    let mut first = CONTACTS
        .iter()
        .filter(|(n, _)| plain(n).split(' ').next() == Some(&wanted));
    let found = full.or_else(|| first.next().filter(|_| first.next().is_none()));
    found.map(|(_, a)| (*a).to_string())
}

fn addresses(list: &str) -> Result<Vec<String>, String> {
    list.split([',', ';'])
        .filter(|a| !a.trim().is_empty())
        .map(|a| address_of(a).ok_or_else(|| a.trim().to_string()))
        .collect()
}

impl Mail {
    pub fn new(today: NaiveDate) -> Self {
        let mut m = Self {
            messages: Vec::new(),
            drafts: Vec::new(),
            sent: Vec::new(),
            compose: Vec::new(),
            quirks: Quirks::default(),
            folder: "Inbox".into(),
            search: String::new(),
            selected: None,
            open: true,
            next: 0,
        };
        m.noise(today);
        m
    }

    /// The everyday mail that every task has to find its way through.
    fn noise(&mut self, today: NaiveDate) {
        const FROM: &[(&str, &str)] = &[
            ("Kettle Weekly", "hello@kettleweekly.example"),
            ("Railways", "no-reply@railways.example"),
            ("Tom Becker", "tom.becker@harbourworks.example"),
            ("City Library", "notices@citylibrary.example"),
            ("Build server", "builds@harbourworks.example"),
            ("Samira Haddad", "samira.haddad@harbourworks.example"),
            ("Northlight Bank", "service@northlightbank.example"),
            ("Parents' group", "group@school.example"),
            ("Miriam Adler", "miriam@adler.example"),
            ("Harbour Works HR", "people@harbourworks.example"),
        ];
        const ABOUT: &[&str] = &[
            "Your weekly summary",
            "Timetable changes from Monday",
            "Notes from the stand-up",
            "Two books are due soon",
            "Nightly build passed",
            "Desk move on the third floor",
            "Your statement is ready",
            "Volunteers for the fair",
            "Photos from the weekend",
            "Holiday calendar for next year",
            "Short survey about the canteen",
            "Minutes and next steps",
            "New sign-in from this Mac",
        ];
        for i in 0..96usize {
            let (from, address) = FROM[(i * 7 + 3) % FROM.len()];
            let subject = ABOUT[(i * 5 + 1) % ABOUT.len()];
            let when = match i {
                0..=8 => format!("{:02}:{:02}", 17 - i, (i * 13) % 60),
                9..=17 => "Yesterday".into(),
                _ => today
                    .checked_sub_days(Days::new(i as u64 / 4))
                    .unwrap_or(today)
                    .format("%d/%m/%Y")
                    .to_string(),
            };
            let body = [
                "Hello Noa,",
                "this is just to keep you in the loop. There is nothing you need to do right now, and the details are the same as last time.",
                "Kind regards",
            ];
            self.receive(from, address, subject, &body, &when);
        }
    }

    /// Add a message at the end of the inbox and return its number.
    pub fn receive(
        &mut self,
        from: &str,
        address: &str,
        subject: &str,
        body: &[&str],
        when: &str,
    ) -> u32 {
        self.next += 1;
        self.messages.push(Message {
            id: self.next,
            from: from.into(),
            address: address.into(),
            subject: subject.into(),
            body: body.iter().map(|s| (*s).to_string()).collect(),
            when: when.into(),
            folder: "Inbox".into(),
            flagged: false,
            attachments: Vec::new(),
        });
        self.next
    }

    /// Like `receive`, at a given place in the inbox.
    pub fn receive_at(&mut self, place: usize, from: &str, subject: &str, body: &[&str]) -> u32 {
        let address = address_of(from).unwrap_or_else(|| {
            format!("post@{}.example", plain(from).replace([' ', '\'', '.'], ""))
        });
        let when = self
            .messages
            .get(place)
            .map_or("09:41".into(), |m| m.when.clone());
        let id = self.receive(from, &address, subject, body, &when);
        if let Some(m) = self.messages.pop() {
            let place = place.min(self.messages.len());
            self.messages.insert(place, m);
        }
        id
    }

    pub fn message(&self, id: u32) -> Option<&Message> {
        self.messages.iter().find(|m| m.id == id)
    }
    pub fn message_mut(&mut self, id: u32) -> Option<&mut Message> {
        self.messages.iter_mut().find(|m| m.id == id)
    }

    /// Open a compose window as a person would have left it.
    pub fn start(&mut self, letter: Letter) {
        self.next += 1;
        self.compose.insert(
            0,
            Compose {
                id: self.next,
                letter,
                sheet: None,
                draft: None,
                caret: None,
            },
        );
    }

    /// Every letter that was written and not sent. One that is open replaces its saved draft.
    pub fn unsent(&self) -> Vec<&Letter> {
        let is_open = |i: usize| self.compose.iter().any(|c| c.draft == Some(i));
        let saved = self.drafts.iter().enumerate();
        let saved = saved.filter(|(i, _)| !is_open(*i)).map(|(_, l)| l);
        let open = self.compose.iter().map(|c| &c.letter);
        saved.chain(open).filter(|l| !l.is_empty()).collect()
    }

    fn listed(&self) -> Vec<&Message> {
        let wanted = plain(&self.search);
        let hit = |m: &&Message| {
            if wanted.is_empty() {
                return match self.folder.as_str() {
                    "Flagged" => m.flagged,
                    folder => m.folder == folder,
                };
            }
            let all = plain(&format!("{} {} {}", m.from, m.subject, m.body.join(" ")));
            wanted.split(' ').all(|w| all.contains(w))
        };
        self.messages.iter().filter(hit).collect()
    }

    fn act(&mut self, what: &str, sh: &mut Shared) {
        let Some(id) = self.selected else { return };
        let to = match what {
            "archive" => "Archive",
            "delete" => "Bin",
            "junk" => "Junk",
            _ => {
                self.answer(id, what, sh);
                return;
            }
        };
        let next = {
            let listed = self.listed();
            let at = listed.iter().position(|m| m.id == id);
            at.and_then(|i| listed.get(i + 1)).map(|m| m.id)
        };
        if let Some(m) = self.message_mut(id) {
            m.folder = to.into();
        }
        self.selected = next;
    }

    fn answer(&mut self, id: u32, what: &str, sh: &mut Shared) {
        let Some(m) = self.message(id).cloned() else {
            return;
        };
        if what == "flag" {
            if let Some(m) = self.message_mut(id) {
                m.flagged = !m.flagged;
            }
            return;
        }
        let quoted: String = m.body.iter().map(|l| format!("\n> {l}")).collect();
        let forward = what == "forward";
        self.start(Letter {
            to: if forward {
                String::new()
            } else {
                format!("{} <{}>", m.from, m.address)
            },
            subject: format!("{} {}", if forward { "Fwd:" } else { "Re:" }, m.subject),
            body: format!("\n\nOn {}, {} wrote:{quoted}", m.when, m.from),
            attachments: if forward { m.attachments } else { Vec::new() },
            ..Letter::default()
        });
        self.compose[0].caret = Some(0);
        sh.focus(if forward { "to" } else { "body" });
    }

    fn compose_at(&mut self, window: &str) -> Option<usize> {
        let id: u32 = window.strip_prefix("compose:")?.parse().ok()?;
        self.compose.iter().position(|c| c.id == id)
    }

    fn send(&mut self, at: usize, sh: &mut Shared) {
        let letter = self.compose[at].letter.clone();
        if letter.to.trim().is_empty() {
            return;
        }
        match (addresses(&letter.to), addresses(&letter.cc)) {
            (Ok(to), Ok(cc)) => {
                let c = self.compose.remove(at);
                if let Some(d) = c.draft.filter(|d| *d < self.drafts.len()) {
                    self.drafts.remove(d);
                }
                let sent = Letter {
                    to: to.join(","),
                    cc: cc.join(","),
                    ..letter
                };
                sh.record("sent", sent.summary());
                self.sent.push(sent);
            }
            (Err(bad), _) | (_, Err(bad)) => {
                self.compose[at].sheet = Some(Sheet::BadAddress(bad));
            }
        }
    }

    fn press_compose(&mut self, at: usize, key: &str, how: Press, sh: &mut Shared) {
        let c = &mut self.compose[at];
        match (&mut c.sheet, key) {
            (Some(Sheet::Files(p)), key) => {
                if let Some(folder) = key.strip_prefix("place:") {
                    p.folder = folder.into();
                    p.selected = None;
                } else if let Some(path) = key.strip_prefix("file:") {
                    let is_folder = sh.disk.files.get(path).is_some_and(|f| f.folder);
                    if how == Press::Twice && is_folder {
                        p.folder = path.into();
                        p.selected = None;
                        return;
                    }
                    p.selected = Some(path.into());
                    if how == Press::Twice {
                        c.letter.attachments.push(leaf(path).into());
                        c.sheet = None;
                    }
                } else if key == "choose" {
                    if let Some(path) = p.selected.take() {
                        c.letter.attachments.push(leaf(&path).into());
                        c.sheet = None;
                    }
                } else if key == "cancel" {
                    c.sheet = None;
                }
            }
            (Some(Sheet::SaveDraft), "save") => {
                let c = self.compose.remove(at);
                match c.draft.filter(|d| *d < self.drafts.len()) {
                    Some(d) => self.drafts[d] = c.letter,
                    None => self.drafts.push(c.letter),
                }
            }
            (Some(Sheet::SaveDraft), "dont-save") => {
                self.compose.remove(at);
            }
            (Some(Sheet::SaveDraft), "cancel") | (Some(Sheet::BadAddress(_)), "ok") => {
                c.sheet = None;
            }
            // The sheet is in the way.
            (Some(_), _) => {}
            (None, "send") => self.send(at, sh),
            (None, "attach") => {
                c.sheet = Some(Sheet::Files(Panel {
                    folder: "~/Documents".into(),
                    selected: None,
                }));
            }
            (None, key) => {
                if let Some(i) = key.strip_prefix("remove:")
                    && let Ok(i) = i.parse::<usize>()
                    && i < c.letter.attachments.len()
                {
                    c.letter.attachments.remove(i);
                }
            }
        }
    }

    fn close(&mut self, at: usize) {
        let c = &mut self.compose[at];
        if c.letter.is_empty() {
            self.compose.remove(at);
        } else {
            c.sheet = Some(Sheet::SaveDraft);
        }
    }

    fn draw_main(&self, ui: &mut Ui<'_>) {
        let none = self.selected.is_none();
        ui.bar(Some("toolbar"), 230.0, 8.0, 1000.0);
        ui.add(button("get", "Get Mail"));
        ui.add(button("new", "New Message").id("compose"));
        ui.add(button("archive", "Archive").off(none));
        ui.add(button("delete", "Delete").id("delete").off(none));
        ui.add(
            button("junk", "Junk")
                .help("Move the message to Junk")
                .off(none),
        );
        ui.add(button("reply", "Reply").off(none));
        ui.add(button("reply-all", "Reply All").off(none));
        ui.add(button("forward", "Forward").off(none));
        ui.add(button("flag", "Flag").off(none));
        ui.add(popup("", "Move to", "").off(none));
        ui.add(field("search", "Search", self.search.clone()));

        ui.area(
            Some("outline \"Mailboxes\""),
            [0.0, 52.0, 210.0, 820.0],
            22.0,
        );
        let unread = self.messages.iter().filter(|m| m.folder == "Inbox").count() / 9;
        for (i, b) in BOXES.iter().enumerate() {
            let name = match *b {
                "Inbox" => format!("Inbox {unread}"),
                "Drafts" if !self.drafts.is_empty() => format!("Drafts {}", self.drafts.len()),
                b => b.into(),
            };
            let on = self.folder == *b && self.search.is_empty();
            ui.add(row(format!("box:{b}"), name).selected(on));
            if i % 5 == 1 {
                let mut arrow = Node::new("disclosure", "", "").inside();
                arrow.states.expanded = Some(false);
                ui.beside(arrow);
            }
        }

        ui.area(
            Some("table \"Messages\""),
            [212.0, 52.0, 400.0, 820.0],
            40.0,
        );
        if self.folder == "Drafts" && self.search.is_empty() {
            for (i, d) in self.drafts.iter().enumerate() {
                ui.add(row(
                    format!("draft:{i}"),
                    format!("Draft {} {}", d.to, d.subject),
                ));
            }
        } else if self.folder == "Sent" && self.search.is_empty() {
            for (i, l) in self.sent.iter().enumerate().rev() {
                let start: String = l.body.chars().take(70).collect();
                ui.add(row(
                    format!("sent:{i}"),
                    format!("To: {} {} {start}", l.to, l.subject),
                ));
            }
        } else {
            for m in self.listed() {
                let clip = if m.attachments.is_empty() {
                    ""
                } else {
                    " attachment"
                };
                let start: String = m.body.join(" ").chars().take(70).collect();
                // Pictures in a row are read as part of its words.
                let status = ["Unread ", "Replied ", ""][m.id as usize % 3];
                let name = format!("{status}{} {} {}{clip} {start}", m.from, m.when, m.subject);
                let on = self.selected == Some(m.id);
                ui.add(row(format!("msg:{}", m.id), name).selected(on));
                let flag = if m.flagged { "Unflag" } else { "Flag" };
                ui.beside(button(format!("flag:{}", m.id), flag).inside());
                ui.beside(button("", "Remind Me").inside());
                ui.beside(button("", "Show Conversation").inside());
            }
        }

        ui.area(Some("group \"Message\""), [622.0, 52.0, 640.0, 820.0], 30.0);
        let Some(m) = self.selected.and_then(|id| self.message(id)) else {
            ui.add(text("No Message Selected"));
            return;
        };
        ui.add(heading(m.subject.clone()));
        ui.add(text(m.from.clone()));
        ui.beside(text(m.when.clone()));
        ui.beside(button("", "Add to VIPs"));
        ui.beside(button("", "Contact Photo"));
        ui.add(text(format!("From: {}", m.address)));
        ui.add(text("To: Noa Adler"));
        for line in &m.body {
            match line.strip_prefix("link:") {
                Some(url) => ui.add(link(format!("link:{url}"), url).url(url)),
                None => ui.add_tall(text(line.clone()), 24.0 + 18.0 * (line.len() / 80) as f64),
            };
        }
        for a in &m.attachments {
            ui.add(button("", format!("{a} attachment")));
            ui.beside(button(format!("save:{a}"), "Save to Downloads"));
        }
    }

    fn draw_compose(&self, c: &Compose, ui: &mut Ui<'_>, sh: &Shared) {
        let l = &c.letter;
        ui.bar(Some("toolbar"), 120.0, 8.0, 700.0);
        ui.add(
            button("send", "Send")
                .id("send")
                .off(l.to.trim().is_empty()),
        );
        ui.add(button("attach", "Attach").id("attach"));
        ui.add(button("", "Include Attachments from Original Message").off(true));
        ui.add(button("", "Show Format Bar"));
        ui.add(button("", "Emoji & Symbols"));
        ui.add(button("", "Photo Browser"));
        ui.area(None, [10.0, 52.0, 780.0, 120.0], 30.0);
        ui.add(field("to", "To:", l.to.clone()).id("to"));
        ui.add(field("cc", "Cc:", l.cc.clone()).id("cc"));
        ui.add(field("subject", "Subject:", l.subject.clone()).id("subject"));
        ui.add(popup("", "From:", format!("Noa Adler – {ME}")));
        ui.beside(popup("", "Signature:", "None"));
        ui.area(None, [10.0, 180.0, 780.0, 330.0], 260.0);
        let body = field("body", "message body", l.body.clone());
        ui.add(body.multiline().caret(c.caret));
        for (i, a) in l.attachments.iter().enumerate() {
            ui.add_tall(text(format!("Attachment: {a}")), 28.0);
            ui.beside(button(format!("remove:{i}"), format!("Remove {a}")));
        }
        match &c.sheet {
            None => {}
            Some(Sheet::SaveDraft) => {
                ui.area(Some("sheet"), [180.0, 60.0, 420.0, 180.0], 34.0);
                ui.add(text("Save this message as a draft?"));
                ui.add(text("You can find it again in the Drafts mailbox."));
                ui.add(button("save", "Save"));
                ui.add(button("dont-save", "Don’t Save"));
                ui.add(button("cancel", "Cancel"));
            }
            Some(Sheet::BadAddress(who)) => {
                ui.area(Some("sheet"), [180.0, 60.0, 420.0, 140.0], 34.0);
                ui.add(text(format!("“{who}” is not a valid email address.")));
                ui.add(text("Check the address, or pick someone from Contacts."));
                ui.add(button("ok", "OK"));
            }
            Some(Sheet::Files(p)) => {
                ui.area(Some("sheet \"Open\""), [60.0, 60.0, 680.0, 420.0], 26.0);
                ui.add(popup("", "Location", leaf(&p.folder)));
                for place in ["~/Desktop", "~/Documents", "~/Downloads"] {
                    let on = p.folder == place;
                    ui.add(row(format!("place:{place}"), leaf(place)).selected(on));
                }
                for (path, f) in sh.disk.list(&p.folder) {
                    let name = format!("{} {} {} {}", leaf(path), f.modified, f.size, f.kind);
                    let on = p.selected.as_deref() == Some(path);
                    ui.add(row(format!("file:{path}"), name).selected(on));
                }
                ui.section(Some("sheet \"Open\""));
                ui.put(button("cancel", "Cancel"), 520.0, 490.0, 80.0, 24.0);
                let name = self.quirks.choose_is_called.unwrap_or("Choose File");
                let choose = button("choose", name).off(p.selected.is_none());
                ui.put(choose, 610.0, 490.0, 110.0, 24.0);
            }
        }
    }
}

impl App for Mail {
    fn windows(&self) -> Vec<Win> {
        let mut out: Vec<Win> = self
            .compose
            .iter()
            .map(|c| {
                let title = match c.letter.subject.trim() {
                    "" => "New Message",
                    s => s,
                };
                Win::new(
                    format!("compose:{}", c.id),
                    title,
                    [300.0, 120.0, 800.0, 540.0],
                )
                .modal(c.sheet.is_some())
            })
            .collect();
        if self.open {
            let count = match self.folder.as_str() {
                "Sent" if self.search.is_empty() => self.sent.len(),
                "Drafts" if self.search.is_empty() => self.drafts.len(),
                _ => self.listed().len(),
            };
            let place = if self.search.is_empty() {
                &self.folder
            } else {
                "Searching “All Mailboxes”"
            };
            let title = format!("{place} – {count} messages");
            out.push(Win::new("main", title, [80.0, 30.0, 1270.0, 880.0]));
        }
        out
    }

    fn draw(&self, window: &str, ui: &mut Ui<'_>, sh: &Shared) {
        let compose = self
            .compose
            .iter()
            .find(|c| window == format!("compose:{}", c.id));
        match compose {
            Some(c) => self.draw_compose(c, ui, sh),
            None => self.draw_main(ui),
        }
    }

    fn press(&mut self, window: &str, key: &str, how: Press, sh: &mut Shared) {
        if let Some(at) = self.compose_at(window) {
            return self.press_compose(at, key, how, sh);
        }
        let number = |prefix: &str| key.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok());
        if let Some(b) = key.strip_prefix("box:") {
            self.folder = b.into();
            self.search.clear();
            self.selected = None;
        } else if let Some(id) = number("msg:") {
            self.selected = Some(id);
            if how == Press::Right {
                let flagged = self.message(id).is_some_and(|m| m.flagged);
                sh.menu = Some(
                    [
                        ("reply", "Reply"),
                        ("reply-all", "Reply All"),
                        ("forward", "Forward"),
                        ("flag", if flagged { "Unflag" } else { "Flag" }),
                        ("archive-item", "Archive"),
                        ("delete", "Delete"),
                        ("junk", "Move to Junk"),
                    ]
                    .map(|(k, l)| item(k, l))
                    .into(),
                );
            }
        } else if let Some(id) = number("flag:") {
            self.answer(id, "flag", sh);
        } else if let Some(i) = number("draft:") {
            if how == Press::Twice
                && let Some(d) = self.drafts.get(i as usize).cloned()
            {
                self.start(d);
                self.compose[0].draft = Some(i as usize);
            }
        } else if let Some(url) = key.strip_prefix("link:") {
            sh.open_url = Some(url.into());
        } else if let Some(name) = key.strip_prefix("save:") {
            sh.disk
                .add(&format!("~/Downloads/{name}"), "240 KB", "Today at 12:00");
        } else {
            match key {
                "new" => {
                    self.start(Letter::default());
                    sh.focus("to");
                }
                "archive" if self.quirks.dead_archive_button => {}
                "reply-all" => self.act("reply", sh),
                "archive-item" => self.act("archive", sh),
                "archive" | "delete" | "junk" | "reply" | "forward" | "flag" => self.act(key, sh),
                // Nothing new ever arrives.
                "get" => self.quirks.fetched_in_vain += 1,
                _ => {}
            }
        }
    }

    fn write(&mut self, window: &str, key: &str, text: &str, _: &mut Shared) {
        if let Some(at) = self.compose_at(window) {
            let c = &mut self.compose[at];
            let l = &mut c.letter;
            if key == "body"
                && let Some(at) = c.caret
            {
                let rest: String = l.body.chars().skip(at).collect();
                let typed_there = text.ends_with(&rest);
                let end = text.chars().count().saturating_sub(rest.chars().count());
                c.caret = typed_there.then_some(end);
            }
            match key {
                "to" => l.to = text.into(),
                "cc" => l.cc = text.into(),
                "subject" => {
                    l.subject = text.into();
                    if let Some(other) = self.quirks.fills_in.filter(|_| !l.to.is_empty()) {
                        l.to = other.into();
                    }
                }
                "body" => l.body = text.into(),
                _ => {}
            }
        } else if key == "search" {
            self.search = text.into();
        }
    }

    fn shortcut(&mut self, window: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        if let Some(at) = self.compose_at(window) {
            let sheet = self.compose[at].sheet.clone();
            match (sheet, keys) {
                (Some(Sheet::SaveDraft), "return") => self.press(window, "save", Press::Once, sh),
                (Some(Sheet::SaveDraft), "cmd+d" | "cmd+delete") => {
                    self.press(window, "dont-save", Press::Once, sh)
                }
                (Some(Sheet::Files(_)), "return") => self.press(window, "choose", Press::Once, sh),
                (Some(Sheet::BadAddress(_)), "return" | "escape") => {
                    self.press(window, "ok", Press::Once, sh)
                }
                (Some(_), "escape") => self.press(window, "cancel", Press::Once, sh),
                (Some(_), _) => return false,
                (None, "shift+cmd+d") => self.send(at, sh),
                (None, "shift+cmd+a") => self.press_compose(at, "attach", Press::Once, sh),
                (None, "cmd+w") => self.close(at),
                (None, "cmd+s") => {
                    let c = &mut self.compose[at];
                    match c.draft {
                        Some(d) if d < self.drafts.len() => self.drafts[d] = c.letter.clone(),
                        _ => {
                            c.draft = Some(self.drafts.len());
                            self.drafts.push(c.letter.clone());
                        }
                    }
                }
                (None, "return") if matches!(focus, "to" | "cc" | "subject") => {}
                (None, "cmd+n") => self.press("main", "new", Press::Once, sh),
                _ => return false,
            }
            return true;
        }
        match keys {
            "cmd+n" => self.press(window, "new", Press::Once, sh),
            "cmd+r" | "shift+cmd+r" => self.act("reply", sh),
            "shift+cmd+f" => self.act("forward", sh),
            "shift+cmd+l" => self.act("flag", sh),
            "ctrl+cmd+a" => self.act("archive", sh),
            "shift+cmd+n" => self.press(window, "get", Press::Once, sh),
            "delete" | "cmd+delete" => self.act("delete", sh),
            "opt+cmd+f" => sh.focus("search"),
            "return" if focus == "search" => {}
            "cmd+w" => self.open = false,
            "up" | "down" => {
                let listed = self.listed();
                let at = listed.iter().position(|m| Some(m.id) == self.selected);
                let next = match (at, keys) {
                    (None, _) => 0,
                    (Some(i), "down") => i + 1,
                    (Some(i), _) => i.saturating_sub(1),
                };
                self.selected = listed.get(next).map(|m| m.id).or(self.selected);
            }
            _ => return false,
        }
        true
    }

    fn take(&self, _: &str, key: &str) -> Option<Carried> {
        let id = key.strip_prefix("msg:")?;
        Some(Carried::Item(AppId::Mail, id.into()))
    }

    /// Files go into a letter, and mails into a mailbox.
    fn land(&mut self, window: &str, key: &str, what: &Carried, _: &mut Shared) -> bool {
        match (self.compose_at(window), what) {
            (Some(at), Carried::Files(files)) => {
                let c = &mut self.compose[at];
                let is_open = c.sheet.is_none() && matches!(key, "body" | "subject");
                if is_open {
                    let names = files.iter().map(|f| leaf(f).to_string());
                    c.letter.attachments.extend(names);
                }
                is_open
            }
            (None, Carried::Item(AppId::Mail, id)) => {
                const MADE_UP: &[&str] = &["VIPs", "Flagged", "Drafts", "Sent"];
                let to = key.strip_prefix("box:").filter(|b| !MADE_UP.contains(b));
                let id = id.parse().unwrap_or_default();
                let moved = to
                    .zip(self.message_mut(id))
                    .filter(|(to, m)| m.folder != *to);
                let Some((to, m)) = moved else {
                    return false;
                };
                m.folder = to.into();
                self.selected = None;
                true
            }
            _ => false,
        }
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            shortcut("File>New Message", "cmd+n"),
            shortcut("File>Attach Files…", "shift+cmd+a"),
            shortcut("File>Save", "cmd+s"),
            shortcut("File>Close Window", "cmd+w"),
            shortcut("Edit>Attachments>Attach Files", "shift+cmd+a"),
            shortcut("Message>Send", "shift+cmd+d"),
            shortcut("Message>Reply", "cmd+r"),
            shortcut("Message>Reply All", "shift+cmd+r"),
            shortcut("Message>Forward", "shift+cmd+f"),
            shortcut("Message>Flag", "shift+cmd+l"),
            shortcut("Message>Archive", "ctrl+cmd+a"),
            press("Mailbox>Get All New Mail", "get"),
        ]
    }

    fn raise(&mut self, window: &str) {
        if let Some(at) = self.compose_at(window) {
            let c = self.compose.remove(at);
            self.compose.insert(0, c);
        }
    }

    fn reopen(&mut self) {
        self.open |= self.compose.is_empty();
    }

    fn facts(&self, out: &mut Facts) {
        for m in &self.messages {
            let flagged = if m.flagged { " flagged" } else { "" };
            out.insert(format!("mail:{}", m.id), format!("{}{flagged}", m.folder));
        }
        for (i, d) in self.drafts.iter().enumerate() {
            out.insert(format!("draft:{i}"), d.summary());
        }
        for c in self.compose.iter().filter(|c| !c.letter.is_empty()) {
            out.insert(format!("compose:{}", c.id), c.letter.summary());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_sent_is_in_the_mailbox_for_it() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let (mut m, mut sh) = (Mail::new(today), Shared::new(today));
        m.press("main", "box:Sent", Press::Once, &mut sh);
        assert_eq!(m.windows()[0].title, "Sent – 0 messages");
        m.start(Letter {
            to: "Sam Okafor".into(),
            subject: "Keys".into(),
            ..Letter::default()
        });
        m.send(0, &mut sh);
        assert_eq!(m.windows()[0].title, "Sent – 1 messages");
        let scrolls = Default::default();
        let mut ui = Ui::new("main", m.windows()[0].frame, &scrolls);
        m.draw("main", &mut ui, &sh);
        let rows = ui.nodes.iter().filter(|n| n.key.starts_with("sent:"));
        let names: Vec<&str> = rows.map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["To: sam.okafor@harbourworks.example Keys "]);
    }

    #[test]
    fn recipients_resolve_only_when_there_is_one_answer() {
        assert_eq!(
            address_of("Sam").as_deref(),
            Some("sam.okafor@harbourworks.example")
        );
        assert_eq!(
            address_of("dana levi").as_deref(),
            Some("dana.levi@harbourworks.example")
        );
        assert_eq!(
            address_of("X <A@b.example>").as_deref(),
            Some("a@b.example")
        );
        assert_eq!(address_of("nobody"), None);
    }
}
