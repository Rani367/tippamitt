//! Commands that need no model. A command counts only if a whole clause matches; anything else
//! goes to the model, and nothing here ever guesses. Policy still judges every input.

use crate::words::same;
use contract::{AppInfo, MediaAction};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Stop,
    Pause,
    Resume,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Open(AppInfo),
    /// One shortcut.
    Key {
        keys: &'static str,
        label: &'static str,
        early: bool,
    },
    /// Quits the app in front, or this one, which is brought to the front first.
    Quit(Option<AppInfo>),
    Menu {
        path: &'static [&'static str],
        label: &'static str,
    },
    Media {
        action: MediaAction,
        label: &'static str,
    },
    Type(String),
    Url(String),
}

impl Command {
    /// Safe to start while the person is still speaking.
    pub fn is_early(&self) -> bool {
        match self {
            Command::Open(_) | Command::Menu { .. } => true,
            Command::Key { early, .. } => *early,
            // Skipping a song or toggling the sound cannot be taken back by the rest of the sentence.
            Command::Quit(_) | Command::Media { .. } | Command::Type(_) | Command::Url(_) => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub command: Command,
    /// What the person said after the command. The model handles it.
    pub rest: Option<String>,
}

const STOP: &[&str] = &[
    "stop",
    "stop it",
    "stop that",
    "stop now",
    "cancel",
    "cancel that",
    "cancel it",
    "abort",
    "never mind",
    "nevermind",
    "para",
    "parar",
    "detente",
    "cancela",
    "cancelar",
    "arrete",
    "arretez",
    "annule",
    "annuler",
    "stopp",
    "halt",
    "abbrechen",
    "aufhoren",
    "pare",
    "ferma",
    "fermati",
    "annulla",
    "止まって",
    "止めて",
    "ストップ",
    "やめて",
    "キャンセル",
    "停",
    "停止",
    "停下",
    "取消",
    "توقف",
    "قف",
    "إلغاء",
    "עצור",
    "תעצור",
    "עצרי",
    "תפסיק",
    "בטל",
];
const PAUSE: &[&str] = &[
    "wait",
    "wait a second",
    "wait a moment",
    "hold on",
    "hang on",
    "pause",
    "espera",
    "un momento",
    "attends",
    "attendez",
    "warte",
    "moment",
    "aspetta",
    "espere",
    "待って",
    "ちょっと待って",
    "等等",
    "等一下",
    "انتظر",
    "חכה",
    "רגע",
    "תחכה",
];
const RESUME: &[&str] = &[
    "continue",
    "go on",
    "carry on",
    "keep going",
    "resume",
    "continua",
    "sigue",
    "continuar",
    "continuer",
    "reprends",
    "weiter",
    "mach weiter",
    "続けて",
    "再開",
    "继续",
    "繼續",
    "أكمل",
    "تابع",
    "המשך",
    "תמשיך",
];

/// Lower-case, without punctuation, accents on Latin letters or doubled spaces.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
        } else if c != '\'' && c != '’' && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// "Stop", "wait" and "continue" on their own, in any state.
pub fn control(words: &str) -> Option<Control> {
    let w = plain(words);
    let w = ["please ", "ok ", "okay ", "no "]
        .iter()
        .find_map(|p| w.strip_prefix(p))
        .unwrap_or(&w);
    let w = w.strip_suffix(" please").unwrap_or(w);
    // "Stop stop stop" is still a stop.
    let first = w.split(' ').next().unwrap_or_default();
    let w = if w.split(' ').all(|t| t == first) {
        first
    } else {
        w
    };
    if STOP.contains(&w) {
        Some(Control::Stop)
    } else if PAUSE.contains(&w) {
        Some(Control::Pause)
    } else if RESUME.contains(&w) {
        Some(Control::Resume)
    } else {
        None
    }
}

const KEYS: &[(&[&str], &str, &str, bool)] = &[
    (
        &["next tab", "go to the next tab", "switch to the next tab"],
        "ctrl+tab",
        "Next tab",
        true,
    ),
    (
        &[
            "previous tab",
            "last tab",
            "go to the previous tab",
            "tab back",
        ],
        "ctrl+shift+tab",
        "Previous tab",
        true,
    ),
    (
        &[
            "scroll down",
            "page down",
            "scroll down a bit",
            "scroll down more",
        ],
        "page_down",
        "Scroll down",
        true,
    ),
    (
        &["scroll up", "page up", "scroll up a bit", "scroll up more"],
        "page_up",
        "Scroll up",
        true,
    ),
    (
        &[
            "scroll to the top",
            "go to the top",
            "scroll all the way up",
        ],
        "home",
        "Scroll to the top",
        true,
    ),
    (
        &[
            "scroll to the bottom",
            "go to the bottom",
            "scroll all the way down",
        ],
        "end",
        "Scroll to the bottom",
        true,
    ),
    (
        &[
            "minimize",
            "minimise",
            "minimize this window",
            "minimise this window",
            "minimize the window",
            "minimise the window",
        ],
        "cmd+m",
        "Minimise window",
        true,
    ),
    (
        &[
            "full screen",
            "make it full screen",
            "enter full screen",
            "exit full screen",
        ],
        "cmd+ctrl+f",
        "Full screen",
        true,
    ),
    (
        &["new tab", "open a new tab", "open new tab"],
        "cmd+t",
        "New tab",
        false,
    ),
    (
        &["new window", "open a new window", "open new window"],
        "cmd+n",
        "New window",
        false,
    ),
    (
        &["close tab", "close this tab", "close the tab"],
        "cmd+w",
        "Close tab",
        false,
    ),
    (
        &["close window", "close this window", "close the window"],
        "cmd+w",
        "Close window",
        false,
    ),
    (&["copy", "copy that", "copy this"], "cmd+c", "Copy", false),
    (
        &["paste", "paste it", "paste that", "paste here"],
        "cmd+v",
        "Paste",
        false,
    ),
    (&["undo", "undo that", "undo it"], "cmd+z", "Undo", false),
    (
        &["redo", "redo that", "redo it"],
        "cmd+shift+z",
        "Redo",
        false,
    ),
];

const MENUS: &[(&[&str], &[&str], &str)] = &[
    (
        &[
            "window left",
            "move this window left",
            "move this window to the left",
            "move the window to the left",
            "put this window on the left",
            "put the window on the left",
        ],
        &["Window", "Move & Resize", "Left"],
        "Window to the left",
    ),
    (
        &[
            "window right",
            "move this window right",
            "move this window to the right",
            "move the window to the right",
            "put this window on the right",
            "put the window on the right",
        ],
        &["Window", "Move & Resize", "Right"],
        "Window to the right",
    ),
    (
        &[
            "make the window bigger",
            "make this window bigger",
            "maximize",
            "maximise",
            "maximize the window",
            "maximise the window",
            "window bigger",
        ],
        &["Window", "Fill"],
        "Fill the screen",
    ),
];

const MEDIA: &[(&[&str], MediaAction, &str)] = &[
    (
        &[
            "volume up",
            "turn it up",
            "turn it up a bit",
            "turn up the volume",
            "turn the volume up",
            "louder",
            "make it louder",
        ],
        MediaAction::VolumeUp,
        "Turned the volume up",
    ),
    (
        &[
            "volume down",
            "turn it down",
            "turn it down a bit",
            "turn down the volume",
            "turn the volume down",
            "quieter",
            "make it quieter",
        ],
        MediaAction::VolumeDown,
        "Turned the volume down",
    ),
    (
        &[
            "mute",
            "unmute",
            "mute the sound",
            "unmute the sound",
            "mute the volume",
        ],
        MediaAction::Mute,
        "Switched the sound off or on",
    ),
    (
        &[
            "play",
            "play the music",
            "play music",
            "pause the music",
            "pause music",
            "resume the music",
            "play or pause",
        ],
        MediaAction::PlayPause,
        "Pressed play or pause",
    ),
    (
        &["next song", "next track", "skip this song", "skip song"],
        MediaAction::Next,
        "Next track",
    ),
    (
        &["previous song", "previous track", "last song"],
        MediaAction::Previous,
        "Previous track",
    ),
];

/// Whether a shortcut only goes from one thing to the next.
pub(crate) fn moves(keys: &str) -> bool {
    const MOVES: &[&str] = &[
        "up",
        "down",
        "left",
        "right",
        "tab",
        "page_up",
        "page_down",
        "pageup",
        "pagedown",
        "home",
        "end",
    ];
    let last = keys.rsplit('+').next().unwrap_or_default();
    MOVES.contains(&last.to_lowercase().as_str())
}

/// The same request, apart from what a recogniser changes in its final pass: capitals, punctuation and accents.
pub(crate) fn same_words(a: &str, b: &str) -> bool {
    plain(a) == plain(b)
}

/// Match the words against the command table. `apps` are the installed apps.
pub fn parse(words: &str, apps: &[AppInfo], search_url: &str) -> Option<Match> {
    let words = polite(words.trim());
    if let Some(command) = whole(words, apps, search_url) {
        return Some(Match {
            command,
            rest: None,
        });
    }
    // "Open Safari and look for flights": do the first part now and pass on the rest.
    for joiner in [" and then ", ", then ", " then ", " and ", ", ", ". "] {
        let Some(at) = find_ignoring_case(words, joiner) else {
            continue;
        };
        let (first, rest) = (&words[..at], words[at + joiner.len()..].trim());
        if let Some(command @ Command::Open(_)) = whole(first, apps, search_url)
            && !rest.is_empty()
        {
            return Some(Match {
                command,
                rest: Some(rest.to_string()),
            });
        }
    }
    None
}

/// Words before the name of an app that say that something happens there.
const THERE: &[&str] = &[
    "in", "on", "from", "using", "use", "im", "auf", "aus", "mit", "nutze", "en", "desde", "usa",
    "dans", "sur", "depuis", "utilise", "su", "nel", "nella", "em", "no", "na",
];
/// Words between the two.
const ARTICLES: &[&str] = &[
    "the", "my", "der", "dem", "die", "das", "el", "la", "mi", "le", "ma", "mon", "il", "o", "a",
];
/// Apps that are called like things, which only a capital letter tells apart.
const LIKE_THINGS: &[&str] = &["books", "home", "news", "numbers", "pages", "tips"];
/// Words for what is in front. Leaving it would take away what the person is looking at.
const POINTING: &[&str] = &[
    "this", "these", "here", "current", "selected", "dies", "diese", "dieses", "diesen", "dieser",
    "hier", "este", "esta", "esto", "aqui", "ce", "cet", "cette", "ces", "ici", "questo", "questa",
    "qui", "isto", "isso",
];

/// Verbs for bringing something along, and words for what was spoken of just before.
const CARRYING: &[&str] = &[
    "put", "add", "stick", "write", "save", "copy", "enter", "note", "paste", "trag", "schreib",
    "pack", "pon", "anota", "mets", "note", "ajoute", "metti", "segna", "poe",
];
const REFERRING: &[&str] = &[
    "that", "it", "them", "das", "es", "eso", "lo", "ca", "cela", "questo", "isso",
];

/// The app in which a longer request happens, if it says so, as in "in Mail, reply to Dana". Of several, the first.
/// Opening it is what comes first in any case, and needs no model. If something else is mentioned before it that is kept
/// in another app, such as "the mail" or a "note" while Notes is in `front`, that is where the work begins.
pub fn workplace(words: &str, apps: &[AppInfo], front: Option<&AppInfo>) -> Option<AppInfo> {
    const LONGEST_NAME: usize = 3;
    let said: Vec<&str> = words.split_whitespace().collect();
    let own: Vec<String> = said.iter().map(|w| plain(w)).collect();
    if own.iter().any(|w| POINTING.contains(&w.as_str())) {
        return None;
    }
    let ends_clause = |w: &str| w.ends_with([',', '.', ';', ':', '!', '?']);
    let found = (0..said.len()).find_map(|at| {
        if !THERE.contains(&own[at].as_str()) || ends_clause(said[at]) {
            return None;
        }
        let has_article = own
            .get(at + 1)
            .is_some_and(|w| ARTICLES.contains(&w.as_str()));
        let start = at + 1 + usize::from(has_article);
        let clause = said[..at]
            .iter()
            .rposition(|w| ends_clause(w))
            .map_or(0, |i| i + 1);
        if policy::rules_something_out(&said[clause..at].join(" ")) {
            return None;
        }
        (start + 1..=said.len().min(start + LONGEST_NAME))
            .rev()
            .find_map(|end| {
                let name = &said[start..end];
                let is_split = name[..name.len() - 1].iter().any(|w| ends_clause(w));
                // "In the calendar" is a place, and "in the calendar entry" is not an app.
                let goes_on = has_article && end < said.len() && !ends_clause(said[end - 1]);
                let is_thing = LIKE_THINGS.contains(&own[start].as_str())
                    && !name[0].starts_with(char::is_uppercase);
                if is_split || goes_on || is_thing {
                    return None;
                }
                find_app(&name.join(" "), apps)
            })
            .map(|app| (at, app))
    });
    let (at, app) = found?;
    // "Tom wrote me something, put that on the list in Reminders" begins where Tom wrote.
    let clause = said[..at]
        .iter()
        .rposition(|w| ends_clause(w))
        .map_or(0, |i| i + 1);
    let holds = |all: &[&str]| own[clause..at].iter().any(|w| all.contains(&w.as_str()));
    if clause > 0 && holds(CARRYING) && holds(REFERRING) {
        return None;
    }
    let begins_elsewhere = own[..at].iter().any(|w| {
        let is_other = |a: &AppInfo| a.bundle_id != app.bundle_id;
        find_app(w, apps).as_ref().is_some_and(is_other)
            || front.is_some_and(|f| is_other(f) && same(w, &plain(&f.name)))
    });
    (!begins_elsewhere).then_some(app)
}

fn polite(words: &str) -> &str {
    let mut w = words;
    for p in [
        "hey ",
        "ok ",
        "okay ",
        "please ",
        "can you ",
        "could you ",
        "please ",
    ] {
        w = strip_start(w, p).unwrap_or(w);
    }
    let w = w.trim_end_matches(['.', '!', '?', ' ']);
    if w.len() > 7
        && w.is_char_boundary(w.len() - 7)
        && w[w.len() - 7..].eq_ignore_ascii_case(" please")
    {
        w[..w.len() - 7].trim_end_matches(',')
    } else {
        w
    }
}

fn strip_start<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

fn find_ignoring_case(s: &str, needle: &str) -> Option<usize> {
    s.char_indices()
        .map(|(i, _)| i)
        .find(|&i| strip_start(&s[i..], needle).is_some())
}

fn whole(words: &str, apps: &[AppInfo], search_url: &str) -> Option<Command> {
    let w = plain(words);
    if let Some((_, keys, label, early)) = KEYS
        .iter()
        .find(|(phrases, ..)| phrases.contains(&w.as_str()))
    {
        return Some(Command::Key {
            keys,
            label,
            early: *early,
        });
    }
    if let Some((_, path, label)) = MENUS
        .iter()
        .find(|(phrases, ..)| phrases.contains(&w.as_str()))
    {
        return Some(Command::Menu { path, label });
    }
    if let Some((_, action, label)) = MEDIA
        .iter()
        .find(|(phrases, ..)| phrases.contains(&w.as_str()))
    {
        return Some(Command::Media {
            action: *action,
            label,
        });
    }
    if matches!(w.as_str(), "quit" | "quit this app" | "quit this") {
        return Some(Command::Quit(None));
    }
    if let Some(app) = after(words, &["quit ", "close ", "exit "]) {
        let app = strip_start(app, "the ").unwrap_or(app);
        return find_app(app, apps).map(|a| Command::Quit(Some(a)));
    }
    if let Some(text) = after(words, &["type ", "dictate "]) {
        return (!text.is_empty()).then(|| Command::Type(text.to_string()));
    }
    if let Some(query) = after(
        words,
        &["search the web for ", "search online for ", "google "],
    ) {
        // "Google Docs" is a place and no search for "docs".
        let first = plain(query);
        let first = first.split(' ').next().unwrap_or_default();
        let is_place = strip_start(words, "google ").is_some() && MADE_BY_GOOGLE.contains(&first);
        return (!query.is_empty() && !is_place)
            .then(|| Command::Url(search_url.replace("{}", &encode(query))));
    }
    let place = after(
        words,
        &[
            "open up ",
            "open ",
            "launch ",
            "start ",
            "switch to ",
            "go to ",
            "bring up ",
            "show me ",
        ],
    )?;
    let place = strip_start(place, "the ").unwrap_or(place);
    if let Some(app) = find_app(place, apps) {
        return Some(Command::Open(app));
    }
    spoken_url(place).map(Command::Url)
}

fn after<'a>(words: &'a str, verbs: &[&str]) -> Option<&'a str> {
    verbs
        .iter()
        .find_map(|v| strip_start(words, v))
        .map(str::trim)
}

/// Exactly one app must match, by full name or without the maker's name. "Brave" is Brave Browser.
fn find_app(name: &str, apps: &[AppInfo]) -> Option<AppInfo> {
    let n = plain(name);
    let n = n.strip_suffix(" app").unwrap_or(&n);
    if n.is_empty() {
        return None;
    }
    let short = |a: &AppInfo| {
        let full = plain(&a.name);
        ["google ", "microsoft ", "apple ", "adobe ", "mozilla "]
            .iter()
            .find_map(|m| full.strip_prefix(m).map(str::to_string))
            .or_else(|| full.strip_suffix(" browser").map(str::to_string))
            .unwrap_or(full)
    };
    let one = |mut found: Vec<&AppInfo>| {
        found.dedup_by(|a, b| a.bundle_id == b.bundle_id);
        (found.len() == 1).then(|| found[0].clone())
    };
    one(apps.iter().filter(|a| plain(&a.name) == n).collect())
        .or_else(|| one(apps.iter().filter(|a| short(a) == n).collect()))
}

/// What Google makes, by its second name.
const MADE_BY_GOOGLE: &[&str] = &[
    "doc", "docs", "sheet", "sheets", "slide", "slides", "drive", "forms", "maps", "calendar",
    "chrome", "keep", "photos", "meet", "earth",
];

/// `example.com`, `example dot com` and `https://example.com/page`.
fn spoken_url(place: &str) -> Option<String> {
    let joined = place.replace(" dot ", ".").replace(" slash ", "/");
    let ok = !joined.contains(char::is_whitespace)
        && joined.is_ascii()
        && !joined.contains(['@', '\\', '"', '<', '>']);
    let rest = joined
        .strip_prefix("https://")
        .or_else(|| joined.strip_prefix("http://"))
        .unwrap_or(&joined);
    let host = rest.split(['/', '?', '#']).next()?;
    let (name, tld) = host.rsplit_once('.')?;
    let known = matches!(
        tld.to_ascii_lowercase().as_str(),
        "com" | "org" | "net" | "io" | "dev" | "app" | "ai" | "edu" | "gov" | "co" | "info" | "tv"
    ) || tld.len() == 2 && tld.bytes().all(|b| b.is_ascii_alphabetic());
    let host_ok = !name.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    (ok && known && host_ok).then(|| {
        if joined.starts_with("http") {
            joined.clone()
        } else {
            format!("https://{joined}")
        }
    })
}

fn encode(query: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(query.len() + 8);
    for b in query.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b))
            }
            b' ' => out.push('+'),
            _ => _ = write!(out, "%{b:02X}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<AppInfo> {
        [
            "Safari",
            "Google Chrome",
            "Notes",
            "Mail",
            "Visual Studio Code",
            "Pages",
            "Brave Browser",
        ]
        .iter()
        .map(|n| AppInfo {
            bundle_id: format!("test.{n}"),
            name: n.to_string(),
            pid: 0,
        })
        .collect()
    }
    fn go(words: &str) -> Option<Match> {
        parse(words, &apps(), "https://duckduckgo.com/?q={}")
    }
    fn label(words: &str) -> String {
        match go(words) {
            None => "model".into(),
            Some(m) => {
                let c = match m.command {
                    Command::Open(a) => format!("open {}", a.name),
                    Command::Key { keys, .. } => keys.into(),
                    Command::Quit(a) => format!("quit {}", a.map(|a| a.name).unwrap_or_default()),
                    Command::Menu { path, .. } => path.join(">"),
                    Command::Media { action, .. } => format!("{action:?}"),
                    Command::Type(t) => format!("type {t}"),
                    Command::Url(u) => u,
                };
                m.rest.map_or(c.clone(), |r| format!("{c} | {r}"))
            }
        }
    }

    #[test]
    fn the_table() {
        for (words, expected) in [
            ("Open Safari.", "open Safari"),
            ("please switch to chrome", "open Google Chrome"),
            ("could you open the Notes app please?", "open Notes"),
            ("open Brave", "open Brave Browser"),
            ("next tab", "ctrl+tab"),
            ("Scroll down!", "page_down"),
            ("close this tab", "cmd+w"),
            ("undo that", "cmd+z"),
            ("quit Mail", "quit Mail"),
            ("Close Safari", "quit Safari"),
            ("Close the Safari app, please", "quit Safari"),
            (
                "Google how tall it is",
                "https://duckduckgo.com/?q=how+tall+it+is",
            ),
            ("move this window to the left", "Window>Move & Resize>Left"),
            ("maximise the window", "Window>Fill"),
            ("Turn it up a bit, please.", "VolumeUp"),
            ("quieter", "VolumeDown"),
            ("mute", "Mute"),
            ("pause the music", "PlayPause"),
            ("next song", "Next"),
            ("previous track", "Previous"),
            ("type Hello, World", "type Hello, World"),
            (
                "search the web for cats & dogs",
                "https://duckduckgo.com/?q=cats+%26+dogs",
            ),
            ("go to example dot com", "https://example.com"),
            ("open https://example.com/a", "https://example.com/a"),
            (
                "open Safari and look for flights",
                "open Safari | look for flights",
            ),
            ("Open Notes, then write a list", "open Notes | write a list"),
        ] {
            assert_eq!(label(words), expected, "{words}");
        }
    }

    #[test]
    fn anything_uncertain_goes_to_the_model() {
        for words in [
            "open the file from Sam",
            "open",
            "close the deal",
            "scroll down to the comments",
            "find flights",
            "open Safari's settings",
            "quit smoking plan",
            "Google Docs",
            "google sheets with my budget",
            "open the pages I wrote",
            "delete this",
            "send it",
            "go to sam@corp.com",
            "copy the title and paste it below",
            "turn it up to eleven",
            "mute the call with Sam",
            "play some jazz",
            "",
        ] {
            assert_eq!(label(words), "model", "{words}");
        }
        let twins = [
            apps(),
            vec![AppInfo {
                bundle_id: "other".into(),
                name: "Notes".into(),
                pid: 0,
            }],
        ]
        .concat();
        assert_eq!(
            parse("open notes", &twins, ""),
            None,
            "two apps with one name"
        );
    }

    #[test]
    fn the_app_in_which_a_request_happens() {
        let from = |w: &str, front: Option<&AppInfo>| {
            workplace(w, &apps(), front).map_or("-".into(), |a| a.name)
        };
        let place = |w: &str| from(w, None);
        for (words, app) in [
            ("In Mail, reply to Dana and say yes", "Mail"),
            (
                "take the code from the parcel message in Mail and add it to Notes",
                "Mail",
            ),
            ("put milk on the list, it's in my notes", "Notes"),
            ("find the flight in chrome please", "Google Chrome"),
            (
                "use visual studio code to open the project",
                "Visual Studio Code",
            ),
            ("Schreib in Notes eine Liste", "Notes"),
            ("write the numbers in Pages", "Pages"),
            ("don't book anything, just look it up in Safari", "Safari"),
        ] {
            assert_eq!(place(words), app, "{words}");
        }
        for words in [
            "write a mail to Dana",
            "fix the spelling in the notes field of the form",
            "write it on two pages",
            "count what is on pages 3 and 4",
            "put this address in Notes",
            "summarise it, but not in Notes",
            "in the end, tell me the time",
            "the mail from Sam has a list, put it in Notes",
            "Tom told me to bring something, put that on my list in Notes",
            "",
        ] {
            assert_eq!(place(words), "-", "{words}");
        }
        let notes = find_app("Notes", &apps());
        let words = "order what is on my shopping note in Safari";
        assert_eq!(from(words, notes.as_ref()), "-", "it begins with the note");
        assert_eq!(place(words), "Safari");
    }

    #[test]
    fn only_reversible_commands_start_early() {
        let early = |w: &str| go(w).is_some_and(|m| m.command.is_early());
        assert!(early("open safari") && early("next tab") && early("scroll down"));
        assert!(
            !early("close this tab")
                && !early("quit mail")
                && !early("type hi")
                && !early("paste")
                && !early("new tab")
                && !early("next song")
                && !early("mute")
        );
    }

    #[test]
    fn a_final_transcript_may_differ_in_form_but_not_in_words() {
        assert!(same_words("open the report", "Open the report."));
        assert!(same_words("si, ahora", "Sí, ahora"));
        assert!(!same_words("open the report", "open the reports"));
        assert!(!same_words("send 15 euros", "send 1.5 euros"));
        assert!(!same_words("delete it", "don't delete it"));
    }

    #[test]
    fn stop_and_wait_work_in_several_languages_and_only_alone() {
        for w in [
            "Stop!",
            "stop stop stop",
            "please stop",
            "Cancel",
            "¡Para!",
            "arrête",
            "Halt",
            "止めて",
            "停",
            "توقف",
            "עצור",
        ] {
            assert_eq!(control(w), Some(Control::Stop), "{w}");
        }
        assert_eq!(control("Hold on."), Some(Control::Pause));
        assert_eq!(control("go on"), Some(Control::Resume));
        for w in [
            "stop the music",
            "cancel my meeting",
            "wait, the other one",
            "bus stop",
            "",
        ] {
            assert_eq!(control(w), None, "{w}");
        }
    }
}
