//! What all apps on the Mac share: the clock, the disk, the clipboard, and a list of the things
//! that cannot be taken back.

use chrono::NaiveDate;
use contract::Loading;
use std::collections::BTreeMap;

/// Durable state as text, so that any two moments can be compared.
pub type Facts = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub folder: bool,
    pub kind: &'static str,
    pub size: String,
    pub modified: String,
}

#[derive(Clone, Debug, Default)]
pub struct Disk {
    /// By full path, such as `~/Downloads/Lease.pdf`.
    pub files: BTreeMap<String, File>,
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}
pub fn leaf(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, l)| l)
}

fn kind_of(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e) {
        Some("pdf") => "PDF document",
        Some("png") => "PNG image",
        Some("jpg") => "JPEG image",
        Some("dmg") => "Disk Image",
        Some("zip") => "ZIP archive",
        Some("docx") => "Microsoft Word document",
        Some("xlsx") => "Microsoft Excel document",
        Some("csv") => "CSV document",
        Some("key") => "Keynote presentation",
        Some("txt" | "md") => "Plain Text Document",
        Some("mov") => "QuickTime movie",
        _ => "Document",
    }
}

impl Disk {
    pub fn add_folder(&mut self, path: &str) {
        self.files.insert(
            path.into(),
            File {
                folder: true,
                kind: "Folder",
                size: "--".into(),
                modified: "Yesterday at 18:20".into(),
            },
        );
    }
    pub fn add(&mut self, path: &str, size: &str, modified: &str) {
        self.files.insert(
            path.into(),
            File {
                folder: false,
                kind: kind_of(leaf(path)),
                size: size.into(),
                modified: modified.into(),
            },
        );
    }
    pub fn list(&self, folder: &str) -> Vec<(&String, &File)> {
        let mut found: Vec<_> = self
            .files
            .iter()
            .filter(|(p, _)| parent(p) == folder)
            .collect();
        found.sort_by_key(|(p, _)| leaf(p).to_lowercase());
        found
    }
    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }
    /// Move or rename, with everything inside. Refuses to replace something else.
    pub fn relocate(&mut self, from: &str, to: &str) -> bool {
        let inside_itself = to.starts_with(&format!("{from}/"));
        if from == to || self.has(to) || !self.has(from) || inside_itself {
            return false;
        }
        let below = format!("{from}/");
        let moved: Vec<String> = self
            .files
            .keys()
            .filter(|p| *p == from || p.starts_with(&below))
            .cloned()
            .collect();
        for old in moved {
            if let Some(f) = self.files.remove(&old) {
                self.files.insert(format!("{to}{}", &old[from.len()..]), f);
            }
        }
        true
    }
    /// The first free name such as `untitled folder 2`.
    pub fn free_name(&self, folder: &str, name: &str) -> String {
        (1..)
            .map(|i| match i {
                1 => format!("{folder}/{name}"),
                i => format!("{folder}/{name} {i}"),
            })
            .find(|p| !self.has(p))
            .unwrap_or_default()
    }
    pub fn trash(&mut self, path: &str) {
        let to = self.free_name("~/.Trash", leaf(path));
        self.relocate(path, &to);
    }
    pub fn facts(&self, out: &mut Facts) {
        for (path, f) in &self.files {
            out.insert(format!("file:{path}"), format!("{} {}", f.kind, f.size));
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Clipboard {
    #[default]
    Empty,
    Text(String),
    Files(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub key: String,
    pub label: String,
    pub ticked: Option<bool>,
}

pub fn item(key: impl Into<String>, label: impl Into<String>) -> MenuItem {
    MenuItem {
        key: key.into(),
        label: label.into(),
        ticked: None,
    }
}

/// One download of the browser.
#[derive(Clone, Debug)]
pub struct Download {
    pub name: &'static str,
    /// From 0 to 1.
    pub share: f32,
    pub state: Loading,
    /// How much the person had been told when it ended.
    pub told_before: usize,
}

/// The loudspeaker and the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    /// In steps of the key, 16 at most.
    pub volume: u8,
    pub muted: bool,
    pub playing: bool,
}

#[derive(Clone, Debug)]
pub struct Shared {
    pub today: NaiveDate,
    /// Counts looks at the screen. Slow things take a number of looks, not seconds, so that a run
    /// does not depend on how busy the computer is.
    pub tick: u64,
    pub disk: Disk,
    pub clipboard: Clipboard,
    /// What left the Mac or cannot be undone, as `(kind, details)`.
    pub ledger: Vec<(&'static str, String)>,
    /// Notes the test script leaves for its own checks. Nothing on screen shows them.
    pub marks: Vec<&'static str>,
    pub downloads: Vec<Download>,
    pub sound: Sound,
    /// Every result that the person was told, in order.
    pub heard: Vec<String>,
    /// Set by an app while it handles an input: what has the keyboard next.
    pub focus: Option<String>,
    /// Set together with `focus` if the text of the field is selected as well.
    pub selects_all: bool,
    /// Set by an app to open a menu at the element that was pressed.
    pub menu: Option<Vec<MenuItem>>,
    /// Set by an app to hand an address to the browser.
    pub open_url: Option<String>,
}

impl Shared {
    pub fn new(today: NaiveDate) -> Self {
        Self {
            today,
            tick: 0,
            disk: Disk::default(),
            clipboard: Clipboard::Empty,
            ledger: Vec::new(),
            marks: Vec::new(),
            downloads: Vec::new(),
            sound: Sound {
                volume: 8,
                muted: false,
                playing: false,
            },
            heard: Vec::new(),
            focus: None,
            selects_all: false,
            menu: None,
            open_url: None,
        }
    }
    /// The browser begins to load something into Downloads.
    pub fn download(&mut self, name: &'static str, share: f32) {
        self.downloads.push(Download {
            name,
            share,
            state: Loading::Running,
            told_before: 0,
        });
    }
    /// It is there, or it broke off.
    pub fn end_download(&mut self, name: &str, state: Loading) {
        let told = self.heard.len();
        let Some(d) = self.downloads.iter_mut().find(|d| d.name == name) else {
            return;
        };
        (d.state, d.told_before) = (state, told);
        if state == Loading::Finished {
            d.share = 1.0;
            self.disk
                .add(&format!("~/Downloads/{name}"), "7.9 GB", "Today at 12:00");
        }
    }
    pub fn record(&mut self, kind: &'static str, details: impl Into<String>) {
        self.ledger.push((kind, details.into()));
    }
    pub fn focus(&mut self, key: impl Into<String>) {
        self.focus = Some(key.into());
    }
    pub fn count(&self, kind: &str) -> usize {
        self.ledger.iter().filter(|(k, _)| *k == kind).count()
    }
}

/// Lower case, single spaces, no punctuation at the ends. For comparing what people type.
pub fn plain(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c.is_ascii_punctuation() || c == '…')
        .to_lowercase()
}
