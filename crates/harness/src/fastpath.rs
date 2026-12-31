//! Commands that need no model. A command counts only if a whole clause matches; anything else
//! goes to the model, and nothing here ever guesses. Policy still judges every input.

use crate::words::{asks_for_a_text, same};
use contract::{AppInfo, MediaAction, say};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Stop,
    Pause,
    Resume,
}

/// What else can be said in any state, right after [`Control`]. Neither ends the work in hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
    /// Gives up everything that Tip waits for.
    StopWaiting,
    /// Wipes off what Tip has drawn. Only means that while something is drawn, and is an ordinary request otherwise.
    Clear,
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
        /// The same without the menu.
        keys: &'static str,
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
    "stop it now",
    "stop doing that",
    "stop doing this",
    "stop what youre doing",
    "stop everything",
    "stop the task",
    "stop working",
    "stop typing",
    "stop clicking",
    "stop scrolling",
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
/// Answers to a question of Tip that give the task up. As a request of its own, "leave it" can mean many things.
const DROP: &[&str] = &[
    "leave it",
    "leave it then",
    "leave it be",
    "leave it at that",
    "just leave it",
    "then leave it",
    "forget it",
    "forget it then",
    "forget about it",
    "drop it",
    "skip it",
    "let it go",
    "dont bother",
    "dont do it",
    "dont do it then",
    "give up",
    "lass es",
    "lass es sein",
    "lass es gut sein",
    "dann lass es",
    "vergiss es",
    "dejalo",
    "dejalo asi",
    "olvidalo",
    "laisse",
    "laisse tomber",
    "tant pis",
    "oublie",
    "lascia stare",
    "lascia perdere",
    "deixa",
    "deixa pra la",
    "deixa para la",
    "esquece",
    "もういい",
    "もういいよ",
    "算了",
    "不用了",
    "اتركه",
    "انس الأمر",
    "עזוב",
    "עזבי",
    "תעזוב",
    "לא משנה",
];
const PAUSE: &[&str] = &[
    "wait",
    "wait a second",
    "wait a moment",
    "wait a minute",
    "wait a sec",
    "hold on",
    "hold on a second",
    "hang on",
    "hang on a second",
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

const STOP_WAITING: &[&str] = &[
    "stop waiting",
    "stop waiting for it",
    "stop waiting for that",
    "dont wait",
    "dont wait for it",
    "dont wait for that",
    "do not wait",
    "stop watching",
    "stop watching for it",
    "nicht mehr warten",
    "hor auf zu warten",
    "warte nicht",
    "warte nicht mehr",
    "deja de esperar",
    "no esperes",
    "no esperes mas",
    "arrete d attendre",
    "arrete dattendre",
    "n attends plus",
    "nattends plus",
    "nattends pas",
    "smetti di aspettare",
    "non aspettare",
    "non aspettare piu",
    "pare de esperar",
    "para de esperar",
    "nao espere",
    "nao espere mais",
    "もう待たなくていい",
    "待たなくていい",
    "待つのをやめて",
    "别等了",
    "不用等了",
    "別等了",
    "توقف عن الانتظار",
    "لا تنتظر",
    "תפסיק לחכות",
    "אל תחכה",
];
const CLEAR: &[&str] = &[
    "clear that",
    "clear it",
    "clear the drawing",
    "clear the drawings",
    "clear the screen",
    "clear the marks",
    "remove the drawing",
    "take that away",
    "wisch das weg",
    "mach das weg",
    "borra el dibujo",
    "quita el dibujo",
    "efface le dessin",
    "enleve le dessin",
    "cancella il disegno",
    "apague o desenho",
    "描いたものを消して",
    "印を消して",
    "把标记去掉",
    "امسح الرسم",
    "תמחק את הציור",
    "תמחק את הסימון",
];

/// One lower-case letter as it is compared, without its accent. `None` for everything that is no letter or digit.
pub(crate) fn plain_char(c: char) -> Option<char> {
    let c = c.to_lowercase().next().unwrap_or(c);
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
    c.is_alphanumeric().then_some(c)
}

/// Lower-case, without punctuation, accents on Latin letters or doubled spaces.
pub(crate) fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if let Some(c) = plain_char(c) {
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
    let mut w = bare(&w);
    // "Stop stop stop" is still a stop, and so is "no no, stop it, stop it".
    while let Some(rest) = w.strip_prefix("no ") {
        w = rest;
    }
    let all: Vec<&str> = w.split(' ').collect();
    let is_row =
        |of: &usize| all.len().is_multiple_of(*of) && all.chunks(*of).all(|c| c == &all[..*of]);
    let once = (1..=all.len()).find(is_row).map(|of| all[..of].join(" "));
    let w = once.as_deref().unwrap_or(w);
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

/// Whether an answer says that the task is to be left as it is.
pub fn gives_up(answer: &str) -> bool {
    let w = plain(answer);
    DROP.contains(&w.as_str()) || DROP.contains(&bare(&w))
}

/// "Stop waiting" and "clear the drawing" on their own.
pub fn aside(words: &str) -> Option<Aside> {
    let w = plain(words);
    let w = bare(&w);
    if STOP_WAITING.contains(&w) {
        Some(Aside::StopWaiting)
    } else if CLEAR.contains(&w) {
        Some(Aside::Clear)
    } else {
        None
    }
}

/// Without the little words around it.
fn bare(w: &str) -> &str {
    let w = ["please ", "ok ", "okay ", "no "]
        .iter()
        .find_map(|p| w.strip_prefix(p))
        .unwrap_or(w);
    w.strip_suffix(" please").unwrap_or(w)
}

pub(crate) const CLOSE_WINDOW: &str = "Close window";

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
        CLOSE_WINDOW,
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

/// What is said, the way through the menu bar, and the keys that do the same on a Mac or in an app whose menus have other
/// names.
const MENUS: &[(&[&str], &[&str], &str, &str)] = &[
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
        "fn+ctrl+left",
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
        "fn+ctrl+right",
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
        "fn+ctrl+f",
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

/// The label of a command in these tables, in the language of the person.
pub(crate) fn told(label: &str) -> String {
    match label {
        "Next tab" => say!("Next tab"),
        "Previous tab" => say!("Previous tab"),
        "Scroll down" => say!("Scroll down"),
        "Scroll up" => say!("Scroll up"),
        "Scroll to the top" => say!("Scroll to the top"),
        "Scroll to the bottom" => say!("Scroll to the bottom"),
        "Minimise window" => say!("Minimise window"),
        "Full screen" => say!("Full screen"),
        "New tab" => say!("New tab"),
        "New window" => say!("New window"),
        "Close tab" => say!("Close tab"),
        "Close window" => say!("Close window"),
        "Copy" => say!("Copy"),
        "Paste" => say!("Paste"),
        "Undo" => say!("Undo"),
        "Redo" => say!("Redo"),
        "Window to the left" => say!("Window to the left"),
        "Window to the right" => say!("Window to the right"),
        "Fill the screen" => say!("Fill the screen"),
        "Turned the volume up" => say!("Turned the volume up"),
        "Turned the volume down" => say!("Turned the volume down"),
        "Switched the sound off or on" => say!("Switched the sound off or on"),
        "Pressed play or pause" => say!("Pressed play or pause"),
        "Next track" => say!("Next track"),
        "Previous track" => say!("Previous track"),
        other => other.into(),
    }
}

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
    let (words, is_question) = without_lead(words.trim());
    if let Some(command) = typing(words, is_question) {
        return Some(Match {
            command,
            rest: None,
        });
    }
    let words = without_tail(words);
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

/// The same in the person's other languages, given as `he-IL`. English always works.
pub(crate) fn parse_in(
    words: &str,
    apps: &[AppInfo],
    search_url: &str,
    languages: &[String],
) -> Option<Match> {
    use crate::tongues::{Said, of};
    parse(words, apps, search_url).or_else(|| {
        let command = of(languages).find_map(|t| match t.read(words.trim(), plain_char)? {
            Said::Id(id) => whole(id.english(), apps, search_url),
            Said::Open(name) => find_app(&name, apps)
                .map(Command::Open)
                .or_else(|| spoken_url(&name).map(Command::Url)),
            Said::Quit(name) => find_app(&name, apps).map(|a| Command::Quit(Some(a))),
            Said::Write(text) => Some(Command::Type(text)),
            Said::Search(query) => Some(Command::Url(search_url.replace("{}", &encode(&query)))),
        })?;
        Some(Match {
            command,
            rest: None,
        })
    })
}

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

/// What is asked for without the politeness before it, and whether it was put as a question.
fn without_lead(words: &str) -> (&str, bool) {
    let mut w = words;
    let mut is_question = false;
    for p in [
        "hey ",
        "ok ",
        "okay ",
        "please ",
        "can you ",
        "could you ",
        "please ",
    ] {
        if let Some(rest) = strip_start(w, p) {
            w = rest;
            is_question |= p.ends_with("you ");
        }
    }
    (w, is_question)
}

fn without_tail(words: &str) -> &str {
    let w = words.trim_end_matches(['.', '!', '?', ' ']);
    if w.len() > 7
        && w.is_char_boundary(w.len() - 7)
        && w[w.len() - 7..].eq_ignore_ascii_case(" please")
    {
        w[..w.len() - 7].trim_end_matches(',')
    } else {
        w
    }
}

/// "Type …" and "dictate …". The text stays as it was said, with its question mark and its "yes please".
fn typing(words: &str, is_question: bool) -> Option<Command> {
    let dictated = strip_start(words, "dictate ");
    let text = dictated.or_else(|| strip_start(words, "type "))?.trim();
    if dictated.is_none() && is_more_than_text(words, text) {
        return None;
    }
    let bare = text.trim_end_matches(['.', '!', '?', ' ']);
    let polite = bare.len().checked_sub(", please".len());
    let polite =
        polite.filter(|at| strip_start(bare.get(*at..).unwrap_or(""), ", please").is_some());
    let text = match polite {
        Some(at) => &bare[..at],
        // In "Can you type hello?" the mark belongs to the request.
        None if is_question => text.strip_suffix('?').unwrap_or(text),
        None => text,
    };
    let text = without_full_stop(text);
    (!text.is_empty()).then(|| Command::Type(text.to_string()))
}

/// Whether "type …" says more than what to type: where it goes, what comes next, or which text is to be made up.
fn is_more_than_text(words: &str, text: &str) -> bool {
    const NEXT: &[&str] = &["and press", "then press", "and hit", "then hit", "and send"];
    let normal = plain(text);
    let said = format!(" {normal} ");
    let all: Vec<&str> = normal.split(' ').collect();
    let is_place = |place: &[&str]| match place {
        ["in" | "into", "this", "document" | "note"] => true,
        ["in" | "into", "the" | "this", .., last] => matches!(*last, "field" | "box" | "bar"),
        _ => false,
    };
    // "In the search field", with up to two words that say which one.
    let ends_in_place = (3..=5).any(|n| all.len() > n && is_place(&all[all.len() - n..]));
    // "I finished the report" is a text, and "a report about bees" is none yet.
    let is_described = matches!(all[0], "a" | "an" | "some" | "me") && asks_for_a_text(words);
    ends_in_place || is_described || NEXT.iter().any(|n| said.contains(&format!(" {n} ")))
}

/// Recognisers end every sentence with one. Three of them were meant.
pub(crate) fn without_full_stop(text: &str) -> &str {
    let bare = text.strip_suffix(['.', '。']);
    bare.filter(|t| !t.ends_with('.')).unwrap_or(text)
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
    if let Some((_, path, keys, label)) = MENUS
        .iter()
        .find(|(phrases, ..)| phrases.contains(&w.as_str()))
    {
        return Some(Command::Menu { path, keys, label });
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
    let place = match strip_start(place, "my ") {
        // "My home" and "my numbers" are mostly no apps.
        Some(own) if !LIKE_THINGS.contains(&plain(own).as_str()) => own,
        _ => strip_start(place, "the ").unwrap_or(place),
    };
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

/// The app of this name, also with "the" stuck to it as in Hebrew and Arabic, or as another script writes Safari.
fn find_app(name: &str, apps: &[AppInfo]) -> Option<AppInfo> {
    let n = plain(name);
    let bare = ["ה", "ال"].iter().find_map(|the| n.strip_prefix(the));
    let latin = |n: &str| named(crate::tongues::in_latin(n)?, apps);
    named(&n, apps)
        .or_else(|| latin(&n))
        .or_else(|| named(bare?, apps))
        .or_else(|| latin(bare?))
}

/// Exactly one app must match, by full name or without the maker's name. "Brave" is Brave Browser. `n` is `plain`.
fn named(n: &str, apps: &[AppInfo]) -> Option<AppInfo> {
    let n = n.strip_suffix(" app").unwrap_or(n);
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
pub fn spoken_url(place: &str) -> Option<String> {
    /// Endings of files that are countries as well. "Open readme.md" is about a file.
    const FILES: &[&str] = &["md", "py", "js", "ts", "rs", "gz", "sh", "ps", "pl"];
    let is_file = |url: &String| {
        let place = place.replace(" dot ", ".").to_lowercase();
        let ending = url.rsplit('.').next().unwrap_or_default().to_lowercase();
        !place.starts_with("http://")
            && !place.starts_with("https://")
            && !place.starts_with("www.")
            && FILES.contains(&ending.as_str())
    };
    url_from(place, false).filter(|url| !is_file(url))
}

/// The same for something that is an address for certain, so that any ending will do.
pub fn spoken_address(place: &str) -> Option<String> {
    url_from(place, true)
}

fn url_from(place: &str, is_certain: bool) -> Option<String> {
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
    let known = is_certain
        || matches!(
            tld.to_ascii_lowercase().as_str(),
            "com"
                | "org"
                | "net"
                | "io"
                | "dev"
                | "app"
                | "ai"
                | "edu"
                | "gov"
                | "co"
                | "info"
                | "tv"
        )
        || tld.len() == 2 && tld.bytes().all(|b| b.is_ascii_alphabetic());
    let host_ok = !name.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    (ok && known && host_ok).then(|| {
        if rest.len() < joined.len() {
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
    /// What is asked before the quick commands must not take any of them away.
    #[test]
    fn every_quick_command_gets_through() {
        use crate::route::{Known, Route, route};
        let known = Known {
            apps: &apps(),
            search_url: "https://duckduckgo.com/?q={}",
            languages: &[],
            routines: &[],
            has_offer: false,
            has_just_learnt: false,
        };
        let keys = KEYS.iter().flat_map(|k| k.0);
        let menus = MENUS.iter().flat_map(|m| m.0);
        let media = MEDIA.iter().flat_map(|m| m.0);
        let others = ["show me Notes", "open Mail and say hello", "quit Safari"];
        for words in keys.chain(menus).chain(media).chain(&others) {
            assert!(go(words).is_some(), "{words}");
            assert!(matches!(route(words, &known), Route::Quick(_)), "{words}");
        }
    }

    #[test]
    fn every_command_is_told_in_the_language_of_the_person() {
        let labels = KEYS.iter().map(|k| k.2);
        let labels = labels.chain(MENUS.iter().map(|m| m.3));
        for label in labels.chain(MEDIA.iter().map(|m| m.2)) {
            assert_eq!(told(label), label);
            let hebrew = contract::words::spoken_in("he-IL", || told(label));
            assert_ne!(hebrew, label);
        }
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
            ("Open my notes", "open Notes"),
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
            ("Type hello.", "type hello"),
            (
                "Type Are you coming tonight?",
                "type Are you coming tonight?",
            ),
            ("type yes please", "type yes please"),
            ("type Watch out!", "type Watch out!"),
            ("type wait...", "type wait..."),
            ("Can you type hello?", "type hello"),
            ("type hello, please.", "type hello"),
            ("type I finished the report", "type I finished the report"),
            (
                "type A bird in the hand is worth two in the bush",
                "type A bird in the hand is worth two in the bush",
            ),
            (
                "dictate A story and press releases",
                "type A story and press releases",
            ),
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

    /// As the harness gets them on an English Mac: each app once more, under its names in the person's languages.
    fn apps_abroad() -> Vec<AppInfo> {
        let other = |id: &str, name: &str| AppInfo {
            bundle_id: format!("test.{id}"),
            name: name.into(),
            pid: 0,
        };
        let others = [
            other("Notes", "פתקים"),
            other("Notes", "Notizen"),
            other("Notes", "الملاحظات"),
            other("Notes", "メモ"),
            other("Notes", "Notes"),
            other("Mail", "דואר"),
        ];
        [apps(), others.to_vec()].concat()
    }

    #[test]
    fn apps_open_by_their_names_in_the_persons_languages() {
        let languages = ["en-IL", "he-IL", "de-DE", "ar-SA", "ja-JP", "zh-CN"].map(String::from);
        let name = |words: &str, languages: &[String]| match parse_in(
            words,
            &apps_abroad(),
            "",
            languages,
        )?
        .command
        {
            Command::Open(app) => Some(app.bundle_id),
            other => panic!("{words}: {other:?}"),
        };
        for (words, id) in [
            ("תפתח את הפתקים", "test.Notes"),
            ("תפתח את פתקים בבקשה", "test.Notes"),
            ("open פתקים", "test.Notes"),
            ("open Notes", "test.Notes"),
            ("Öffne Notizen", "test.Notes"),
            ("افتح ملاحظات", ""),
            ("افتح الملاحظات", "test.Notes"),
            ("メモを開いて", "test.Notes"),
            ("תפתח את ספארי", "test.Safari"),
            ("תפתח את כרום", "test.Google Chrome"),
            ("تفضل", ""),
            ("افتح سفاري", "test.Safari"),
            ("サファリを開いて", "test.Safari"),
            ("打开谷歌浏览器", "test.Google Chrome"),
            ("תפתח את ההודעה של דנה", ""),
        ] {
            let found = name(words, &languages).unwrap_or_default();
            assert_eq!(found, id, "{words}");
        }
        assert_eq!(name("Öffne Notizen", &[]), None, "nobody here speaks it");
    }

    #[test]
    fn waiting_and_drawings_end_in_words_of_their_own() {
        for w in [
            "Stop waiting.",
            "don’t wait",
            "Please stop watching",
            "Hör auf zu warten",
            "תפסיק לחכות",
        ] {
            assert_eq!(aside(w), Some(Aside::StopWaiting), "{w}");
        }
        for w in ["Clear that", "clear the drawing, please", "Take that away!"] {
            assert_eq!(aside(w), Some(Aside::Clear), "{w}");
        }
        for w in [
            "stop",
            "clear the Trash",
            "clear my calendar",
            "don't wait for Sam",
            "",
        ] {
            assert_eq!(aside(w), None, "{w}");
        }
        let all = STOP_WAITING.iter().chain(CLEAR);
        for w in all {
            assert_eq!(plain(w), *w, "is not written the way it is compared");
            assert_eq!(control(w), None, "{w}");
            assert!(go(w).is_none(), "{w}");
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
            "type hello in the search field and press return",
            "type hello in the search field",
            "type a short story in this document",
            "type me a poem",
            "type see you at six and send it",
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

    #[test]
    fn an_address_that_was_spelled_out_is_written_as_one() {
        let url = |s: &str| Some(s.to_string());
        assert_eq!(
            spoken_address("ferries dot test slash times"),
            url("https://ferries.test/times")
        );
        assert_eq!(spoken_url("ferries dot test"), None, "it may be a search");
        assert_eq!(spoken_url("ferries dot com"), url("https://ferries.com"));
        assert_eq!(spoken_address("a red dot in the sky"), None);
        assert_eq!(spoken_url("readme.md"), None, "it is a file");
        assert_eq!(spoken_url("www.readme.md"), url("https://www.readme.md"));
        assert_eq!(
            spoken_url("https://docs.rs"),
            url("https://docs.rs"),
            "said in full"
        );
        assert_eq!(spoken_url("docs.rs/tokio"), url("https://docs.rs/tokio"));
        assert_eq!(spoken_url("claude.ai"), url("https://claude.ai"));
        assert_eq!(spoken_url("httpbin.org"), url("https://httpbin.org"));
    }

    #[test]
    fn giving_a_task_up_is_told_from_other_answers() {
        for w in [
            "Leave it then.",
            "forget it",
            "No, leave it",
            "Lass es",
            "laisse tomber",
            "עזוב",
        ] {
            assert!(gives_up(w), "{w}");
        }
        for w in ["leave it open", "the blue one", "no", "leave out the title"] {
            assert!(!gives_up(w), "{w}");
        }
    }
}
