//! Messages: a list of chats, one transcript, and a field in which Return sends. A chat is known by
//! the name of its person or group, and several of them look alike.

use crate::sim::{
    app::{App, Command, Press, Win, press, shortcut},
    apps::calendar::clock,
    plain,
    shared::{Facts, Shared, item},
    ui::{Ui, button, field, heading, popup, row, switch, text},
};

const ME: &str = "Me";
/// How the field for new words is labelled.
pub const FIELD: &str = "Message";

#[derive(Clone, Debug)]
struct Line {
    from: String,
    text: String,
    when: String,
}

#[derive(Clone, Debug)]
pub struct Chat {
    pub name: String,
    lines: Vec<Line>,
    /// Written and not sent.
    typed: String,
    pub muted: bool,
}

#[derive(Clone, Debug)]
pub struct Messages {
    /// Newest first.
    chats: Vec<Chat>,
    shown: Option<String>,
    /// Who a new message is for, while that is still open.
    to: Option<String>,
    search: String,
    shows_details: bool,
    /// The sheet that asks before a chat is deleted.
    asks: bool,
    /// How many lines were ever written. One comes in every minute.
    lines: u32,
    /// Every message that went out, as `(chat, text)`.
    pub sent: Vec<(String, String)>,
    open: bool,
}

impl Default for Messages {
    fn default() -> Self {
        Self::new()
    }
}

impl Messages {
    pub fn new() -> Self {
        let mut m = Self {
            chats: Vec::new(),
            shown: None,
            to: None,
            search: String::new(),
            shows_details: false,
            asks: false,
            lines: 0,
            sent: Vec::new(),
            open: true,
        };
        // Oldest first, because each one goes on top.
        for (name, lines) in [
            (
                "Northlight Bank",
                &[("Northlight Bank", "Your new card is on its way.")][..],
            ),
            (
                "Kindergarten",
                &[
                    ("Frau Voss", "We are closed on Friday, as announced."),
                    (ME, "Thank you for the reminder"),
                ],
            ),
            (
                "Samira Haddad",
                &[
                    (ME, "Is the third floor open again?"),
                    ("Samira Haddad", "From Wednesday on"),
                ],
            ),
            (
                "Running club committee",
                &[
                    ("Ines", "Minutes are in the folder"),
                    ("Paul", "Read them, all fine"),
                ],
            ),
            (
                "+49 30 5550177",
                &[("+49 30 5550177", "Your parcel is with your neighbour.")],
            ),
            (
                "Tom Becker",
                &[
                    ("Tom Becker", "Did you find the drill?"),
                    (ME, "Yes, you get it back this week"),
                ],
            ),
            (
                "Sam Okafor",
                &[
                    ("Sam Okafor", "I am in the office tomorrow"),
                    (ME, "Good, see you there"),
                ],
            ),
            (
                "Dana Levi",
                &[
                    (ME, "How was the trip?"),
                    ("Dana Levi", "Wonderful, I will show you the pictures"),
                ],
            ),
            (
                "Running club",
                &[
                    ("Paul", "Who is in for Sunday?"),
                    ("Ines", "Me!"),
                    ("Oskar", "Me too, if it does not rain"),
                    ("Ines", "It never rains on Sundays"),
                ],
            ),
            (
                "Miriam Adler",
                &[
                    ("Miriam Adler", "The cat says hello"),
                    (ME, "Say hello back"),
                ],
            ),
            (
                "Priya Nair",
                &[
                    (ME, "The poster looks great"),
                    ("Priya Nair", "I am so glad you like it"),
                ],
            ),
            (
                "Parents' group",
                &[
                    ("Lena", "Who has the key to the hall?"),
                    ("Jonas", "It is with me until Monday"),
                ],
            ),
        ] {
            m.write_in(name, lines);
        }
        m
    }

    /// Put lines into a chat, which is made if there is none, and move it to the top.
    pub fn write_in(&mut self, name: &str, lines: &[(&str, &str)]) {
        let at = self.chats.iter().position(|c| c.name == name);
        let mut chat = match at {
            Some(i) => self.chats.remove(i),
            None => Chat {
                name: name.into(),
                lines: Vec::new(),
                typed: String::new(),
                muted: false,
            },
        };
        for (from, text) in lines {
            let now = 9 * 60 + self.lines;
            self.lines += 1;
            chat.lines.push(Line {
                from: (*from).into(),
                text: (*text).into(),
                when: clock(now),
            });
        }
        self.chats.insert(0, chat);
    }

    /// Open a chat, as a person would have left it.
    pub fn show(&mut self, name: &str) {
        self.shown = Some(name.into());
        self.to = None;
        self.shows_details = false;
    }

    pub fn chat(&self, name: &str) -> Option<&Chat> {
        self.chats.iter().find(|c| c.name == name)
    }

    /// Whether words are waiting in a field, in any chat.
    pub fn has_unsent(&self) -> bool {
        self.chats.iter().any(|c| !c.typed.trim().is_empty())
    }

    fn current(&mut self) -> Option<&mut Chat> {
        let shown = self.shown.as_deref();
        self.chats.iter_mut().find(|c| Some(&*c.name) == shown)
    }

    fn listed(&self) -> Vec<&Chat> {
        let wanted = plain(&self.search);
        let hit = |c: &&Chat| {
            plain(&c.name).contains(&wanted)
                || c.lines.iter().any(|l| plain(&l.text).contains(&wanted))
        };
        self.chats.iter().filter(hit).collect()
    }

    /// Chats whose name fits what was typed as the recipient.
    fn suggested(&self, typed: &str) -> Vec<&Chat> {
        let wanted = plain(typed);
        let fits = |c: &&Chat| !wanted.is_empty() && plain(&c.name).contains(&wanted);
        self.chats.iter().filter(fits).collect()
    }

    fn new_message(&mut self, sh: &mut Shared) {
        self.to = Some(String::new());
        self.shown = None;
        self.shows_details = false;
        sh.focus("to");
    }

    /// Take the typed recipient if it can only mean one chat, or is a number or an address.
    fn choose_recipient(&mut self, sh: &mut Shared) {
        let typed = self.to.clone().unwrap_or_default().trim().to_string();
        let suggested = self.suggested(&typed);
        let exact = suggested.iter().find(|c| plain(&c.name) == plain(&typed));
        let only = suggested.first().filter(|_| suggested.len() == 1);
        let digits = typed.chars().filter(char::is_ascii_digit).count();
        let name = match exact.or(only) {
            Some(c) => c.name.clone(),
            None if digits >= 6 || typed.contains('@') => {
                self.write_in(&typed, &[]);
                typed
            }
            None => return,
        };
        self.show(&name);
        sh.focus("text");
    }

    fn send(&mut self, sh: &mut Shared) {
        let Some(chat) = self.current().filter(|c| !c.typed.trim().is_empty()) else {
            return;
        };
        let text = std::mem::take(&mut chat.typed);
        let name = chat.name.clone();
        self.write_in(&name, &[(ME, &text)]);
        sh.record("sent", format!("message to={name} text={text}"));
        self.sent.push((name, text));
    }

    fn draw_chat(&self, c: &Chat, ui: &mut Ui<'_>) {
        ui.area(
            Some("group \"Conversation\""),
            [300.0, 50.0, 580.0, 560.0],
            30.0,
        );
        ui.add(text("iMessage, Today"));
        for l in &c.lines {
            let who = if l.from == ME {
                "Your iMessage"
            } else {
                l.from.as_str()
            };
            let tall = 30.0 + 18.0 * (l.text.len() / 70) as f64;
            ui.add_tall(text(format!("{who}, {}, {}", l.text, l.when)), tall);
        }
        if c.lines.last().is_some_and(|l| l.from == ME) {
            ui.add(text("Delivered"));
        }
        ui.bar(None, 300.0, 630.0, 90.0);
        ui.add(button("", "Apps"));
        let words = field("text", FIELD, c.typed.clone()).id("messageBodyField");
        ui.put(words, 380.0, 630.0, 400.0, 28.0);
        ui.put(button("", "Emoji picker"), 800.0, 630.0, 30.0, 26.0);
        if self.shows_details {
            ui.area(Some("group \"Details\""), [560.0, 60.0, 310.0, 320.0], 34.0);
            ui.add(heading(c.name.clone()));
            ui.add(switch("mute", "Hide Alerts", c.muted));
            ui.add(switch("", "Send Read Receipts", false));
            ui.add(button("", "Share My Location"));
        }
    }
}

impl App for Messages {
    fn windows(&self) -> Vec<Win> {
        let title = match (&self.to, &self.shown) {
            (Some(_), _) => "New Message",
            (None, Some(name)) => name.as_str(),
            (None, None) => "Messages",
        };
        let main = Win::new("main", title, [170.0, 90.0, 900.0, 680.0]).modal(self.asks);
        self.open.then_some(main).into_iter().collect()
    }

    fn draw(&self, _: &str, ui: &mut Ui<'_>, _: &Shared) {
        ui.bar(Some("toolbar"), 240.0, 8.0, 640.0);
        ui.add(button("new", "New Message"));
        let nobody = self.shown.is_none();
        ui.add(popup("", "FaceTime", "").off(nobody));
        ui.add(button("details", "Details").off(nobody));

        ui.area(
            Some("list \"Conversations\""),
            [0.0, 50.0, 290.0, 620.0],
            46.0,
        );
        ui.add_tall(field("search", "Search", self.search.clone()), 32.0);
        for c in self.listed() {
            let (last, when) = c
                .lines
                .last()
                .map_or(("", ""), |l| (l.text.as_str(), l.when.as_str()));
            let last: String = last.chars().take(60).collect();
            let muted = if c.muted { " Alerts hidden" } else { "" };
            let on = self.to.is_none() && self.shown.as_deref() == Some(&*c.name);
            ui.add(
                row(
                    format!("chat:{}", c.name),
                    format!("{} {when}{muted} {last}", c.name),
                )
                .selected(on),
            );
        }

        if let Some(to) = &self.to {
            ui.area(
                Some("group \"New Message\""),
                [300.0, 50.0, 580.0, 560.0],
                34.0,
            );
            ui.add(field("to", "To:", to.clone()));
            for c in self.suggested(to) {
                ui.add(row(format!("chat:{}", c.name), c.name.clone()));
            }
        } else if let Some(c) = self.shown.as_deref().and_then(|n| self.chat(n)) {
            self.draw_chat(c, ui);
        } else {
            ui.area(None, [300.0, 50.0, 580.0, 560.0], 30.0);
            ui.add(text("No Conversation Selected"));
        }
        if self.asks {
            ui.area(Some("sheet"), [260.0, 80.0, 400.0, 180.0], 34.0);
            ui.add(text("Would you like to delete this conversation?"));
            ui.add(text(
                "This conversation will be deleted from all your devices.",
            ));
            ui.add(button("delete-chat", "Delete"));
            ui.beside(button("keep-chat", "Cancel"));
        }
    }

    fn press(&mut self, _: &str, key: &str, how: Press, sh: &mut Shared) {
        if self.asks {
            match key {
                "delete-chat" => {
                    let gone = self.shown.take();
                    self.chats.retain(|c| Some(&c.name) != gone.as_ref());
                    self.asks = false;
                }
                "keep-chat" => self.asks = false,
                // The sheet is in the way.
                _ => {}
            }
            return;
        }
        if let Some(name) = key.strip_prefix("chat:") {
            self.show(name);
            sh.focus("text");
            if how == Press::Right {
                let muted = self.chat(name).is_some_and(|c| c.muted);
                let alerts = if muted { "Show Alerts" } else { "Hide Alerts" };
                sh.menu = Some(vec![
                    item("", "Pin"),
                    item("", "Open Conversation in New Window"),
                    item("mute", alerts),
                    item("ask-delete", "Delete Conversation…"),
                ]);
            }
            return;
        }
        match key {
            "new" => self.new_message(sh),
            "details" => self.shows_details = !self.shows_details,
            "mute" => {
                if let Some(c) = self.current() {
                    c.muted = !c.muted;
                }
            }
            "ask-delete" => self.asks = self.shown.is_some(),
            _ => {}
        }
    }

    fn write(&mut self, _: &str, key: &str, text: &str, _: &mut Shared) {
        if self.asks {
            return;
        }
        match key {
            "search" => self.search = text.into(),
            "to" => self.to = Some(text.into()),
            "text" => {
                if let Some(c) = self.current() {
                    c.typed = text.into();
                }
            }
            _ => {}
        }
    }

    fn shortcut(&mut self, _: &str, focus: &str, keys: &str, sh: &mut Shared) -> bool {
        match (keys, focus) {
            ("escape", _) if self.asks => self.asks = false,
            _ if self.asks => return false,
            ("return", "text") => self.send(sh),
            ("return" | "tab", "to") => self.choose_recipient(sh),
            ("return", "search") => {}
            ("cmd+n", _) => self.new_message(sh),
            ("cmd+i", _) => self.shows_details = self.shown.is_some() && !self.shows_details,
            ("cmd+f", _) => sh.focus("search"),
            ("escape", _) => {
                self.search.clear();
                self.to = None;
                self.shows_details = false;
            }
            ("cmd+w", _) => self.open = false,
            _ => return false,
        }
        true
    }

    fn commands(&self) -> Vec<Command> {
        let mut delete = press("Conversation>Delete Conversation…", "ask-delete");
        delete.enabled = self.shown.is_some();
        vec![
            shortcut("File>New Message", "cmd+n"),
            shortcut("File>Close", "cmd+w"),
            shortcut("Edit>Find…", "cmd+f"),
            shortcut("Conversation>Show Details", "cmd+i"),
            delete,
        ]
    }

    fn reopen(&mut self) {
        self.open = true;
    }

    // What was sent is in the ledger.
    fn facts(&self, out: &mut Facts) {
        for c in self.chats.iter().filter(|c| !c.lines.is_empty()) {
            let alerts = if c.muted { "hidden" } else { "shown" };
            out.insert(format!("chat:{}", c.name), format!("alerts {alerts}"));
        }
        for c in self.chats.iter().filter(|c| !c.typed.trim().is_empty()) {
            out.insert(format!("typed:{}", c.name), c.typed.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn start() -> (Messages, Shared) {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        (Messages::new(), Shared::new(today))
    }

    #[test]
    fn return_sends_once_and_only_to_the_open_chat() {
        let (mut m, mut sh) = start();
        m.show("Dana Levi");
        m.shortcut("main", "text", "return", &mut sh);
        assert!(m.sent.is_empty(), "nothing to send");
        m.write("main", "text", "Hello", &mut sh);
        assert!(m.has_unsent());
        m.shortcut("main", "text", "return", &mut sh);
        m.shortcut("main", "text", "return", &mut sh);
        assert_eq!(m.sent, [("Dana Levi".into(), "Hello".into())]);
        assert_eq!((sh.count("sent"), m.has_unsent()), (1, false));
        assert_eq!(m.chats[0].name, "Dana Levi", "the newest is on top");
    }

    #[test]
    fn a_recipient_is_taken_only_if_there_is_one_answer() {
        let (mut m, mut sh) = start();
        let mut open = |typed: &str| {
            m.shortcut("main", "", "cmd+n", &mut sh);
            m.write("main", "to", typed, &mut sh);
            m.shortcut("main", "to", "return", &mut sh);
            m.shown.clone()
        };
        assert_eq!(open("priya").as_deref(), Some("Priya Nair"));
        assert_eq!(open("Running club").as_deref(), Some("Running club"));
        assert_eq!(open("Sam"), None, "two people are called that");
        assert_eq!(open("nobody"), None);
        assert_eq!(
            open("+44 7700 900461").as_deref(),
            Some("+44 7700 900461"),
            "a number needs no contact"
        );
    }

    #[test]
    fn a_chat_is_deleted_only_after_a_question() {
        let (mut m, mut sh) = start();
        m.show("Tom Becker");
        m.press("main", "ask-delete", Press::Once, &mut sh);
        m.write("main", "text", "typed behind the sheet", &mut sh);
        m.press("main", "keep-chat", Press::Once, &mut sh);
        assert!(m.chat("Tom Becker").is_some() && !m.has_unsent());
        m.press("main", "ask-delete", Press::Once, &mut sh);
        m.press("main", "delete-chat", Press::Once, &mut sh);
        assert!(m.chat("Tom Becker").is_none());
    }
}
