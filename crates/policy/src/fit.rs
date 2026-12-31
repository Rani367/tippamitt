//! Whether a step belongs to the request at all. Nothing here is final, so nobody is asked: a step that does not fit is
//! not carried out, and the planner is told why.
//!
//! Three things do not fit. Prose does not go where addresses and searches go, or into any other field that is made for
//! a few words. What the person had open stays open unless they want it closed. And whoever is asked to write "in this
//! document" does not go looking for another one.

use crate::apps;
use crate::asked::begins_a_wish;
use crate::gate::Context;
use crate::keys::Chord;
use crate::lexicon::{self, Kind, Match, describes_effect, names_effect};
use crate::rules::stand_in;
use crate::scene::{ends_in_dots, is_editable};
use crate::task::Task;
use crate::text::{clean, has_phrase, is_dense, normalise, shorten};
use contract::{AppInfo, Element, Input, Snapshot, Target, WindowInfo, WindowRef};
use std::collections::HashSet;

/// Why a step is left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// The text does not belong into this field.
    Field(String),
    /// It closes or throws away what was the person's.
    Closes(String),
    /// It leaves the place that the person spoke of.
    Leaves(String),
    /// It is final, and what the person wants to come first may not have come yet.
    Early(String),
}

impl Unfit {
    /// For the planner, in one or two sentences.
    pub fn reason(&self) -> &str {
        let (Unfit::Field(why) | Unfit::Closes(why) | Unfit::Leaves(why) | Unfit::Early(why)) =
            self;
        why
    }
}

/// What was open when the person began to speak. Everything else that is open later was opened for the task.
#[derive(Default)]
pub(crate) struct Theirs {
    windows: HashSet<WindowRef>,
    apps: HashSet<String>,
    /// Names of windows and tabs.
    tabs: HashSet<String>,
    /// How many tabs Tip has opened in this task and not closed yet.
    own_tabs: u32,
    /// The app in front at that time.
    origin: Option<AppInfo>,
    /// Whether its window has a place for text, once somebody has looked.
    takes_text: Option<bool>,
}

/// What an input closes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Closing {
    /// By its name.
    Tab(String),
    Window,
    /// Every window of the app.
    App,
    /// It throws away what was not saved.
    Changes,
    /// An app that is not asked first, and need not be the one in front.
    Forced,
    /// Everything, because the Mac restarts, shuts down or logs out.
    Mac,
}

impl Theirs {
    pub fn found_open(&mut self, open: &[(AppInfo, WindowInfo)]) {
        for (app, w) in open {
            self.windows.insert(w.window);
            self.apps.insert(app.bundle_id.clone());
            self.tabs.insert(normalise(&w.title));
        }
    }

    pub fn started_in(&mut self, app: &AppInfo) {
        self.origin = Some(app.clone());
    }

    /// Tabs that were there before Tip opened one of its own, and what the first window of the task is like.
    pub fn observe(&mut self, app: &AppInfo, elements: &[Element]) {
        let is_origin = |o: &AppInfo| o.bundle_id == app.bundle_id;
        if self.takes_text.is_none() && self.origin.as_ref().is_some_and(is_origin) {
            let mut all = elements.iter();
            self.takes_text = Some(all.any(|e| !e.secure && (e.multiline || e.role == "editor")));
        }
        if self.own_tabs == 0 {
            let tabs = elements.iter().filter(|e| e.role == "tab");
            self.tabs.extend(tabs.map(|e| normalise(&e.name)));
        }
    }

    /// An input is about to run.
    pub fn runs(&mut self, input: &Input, ctx: &Context<'_>) {
        let is_web = apps::is_browser(&ctx.app.bundle_id);
        if opens_a_tab(input, is_web) {
            self.own_tabs += 1;
        } else if let Some(Closing::Tab(_)) = closes(input, ctx) {
            self.own_tabs = self.own_tabs.saturating_sub(1);
        }
    }

    fn is_theirs(&self, closing: &Closing, s: &Snapshot) -> bool {
        let window = self.windows.contains(&s.window.window);
        let app = self.apps.contains(&s.app.bundle_id);
        match closing {
            Closing::App => app,
            // A question may stand in a window of its own, and is about one of the others.
            Closing::Window | Closing::Changes => window || (s.window.modal && app),
            Closing::Tab(name) => window && (self.own_tabs == 0 || self.tabs.contains(name)),
            Closing::Forced | Closing::Mac => true,
        }
    }
}

fn opens_a_tab(input: &Input, is_web: bool) -> bool {
    let is_new_tab = |label: &str| normalise(label) == "new tab";
    match input {
        Input::OpenUrl { .. } => true,
        Input::Key { keys, .. } => {
            is_web
                && Chord::parse(keys).is_some_and(|c| c.cmd && !c.shift && !c.opt && c.key == "t")
        }
        Input::Menu { path, .. } => path.last().is_some_and(|l| is_new_tab(l)),
        Input::Click { target, .. } => is_web && is_new_tab(&target.name),
        _ => false,
    }
}

/// Whether this input closes a tab, a window or an app, or throws away what was not saved.
fn closes(input: &Input, ctx: &Context<'_>) -> Option<Closing> {
    let s = ctx.snapshot;
    let is_web = apps::is_browser(&ctx.app.bundle_id);
    let title = || normalise(&s.window.title);
    let by_label = |label: &str, tab: String| match lexicon::effect(label, Match::Anywhere)? {
        Kind::Discard => Some(Closing::Changes),
        Kind::Close => Some(closing_of(label, tab)),
        Kind::Power if is_forced(label) => Some(Closing::Forced),
        _ => None,
    };
    match input {
        Input::Key { keys, .. } => {
            let chord = Chord::parse(keys)?;
            let is_question = s.window.modal
                && s.elements.iter().any(|e| {
                    e.role == "button"
                        && lexicon::effect(&e.name, Match::Anywhere) == Some(Kind::Discard)
                });
            match (chord.key.as_str(), chord.cmd) {
                ("w", true) if is_web && !chord.shift && !chord.opt => Some(Closing::Tab(title())),
                ("w", true) => Some(Closing::Window),
                // The shortcut of the Apple menu for logging out.
                ("q", true) if chord.shift => Some(Closing::Mac),
                ("q", true) => Some(Closing::App),
                ("d" | "delete", true) if is_question => Some(Closing::Changes),
                _ => None,
            }
        }
        Input::Menu { path, .. } => match path.as_slice() {
            // macOS goes ahead by itself a minute after its question, and does not wait for an answer.
            [menu, item] if menu == "Apple" && ends_the_session(item) => Some(Closing::Mac),
            _ => by_label(path.last()?, title()),
        },
        Input::Click { target, .. }
            if matches!(
                target.role.as_str(),
                "button" | "menuitem" | "spot" | "link"
            ) =>
        {
            // The button that closes a tab stands behind its name.
            let at = s.elements.iter().position(|e| e.r == target.r);
            let tab = at.and_then(|at| s.elements[..at].iter().rfind(|e| e.role == "tab"));
            by_label(&target.name, tab.map_or_else(title, |t| normalise(&t.name)))
        }
        _ => None,
    }
}

/// "Force Quit", which loses what was not saved. With three dots it only opens the list of apps.
fn is_forced(label: &str) -> bool {
    const FORCED: &[&str] = &[
        "force quit",
        "forzar salida",
        "forcer a quitter",
        "sofort beenden",
        "forcar encerrar",
        "uscita forzata",
        "強制終了",
        "強制結束",
        "强制退出",
        "إنهاء إجباري",
        "סיום בכוח",
    ];
    let n = normalise(label);
    !ends_in_dots(label) && FORCED.iter().any(|w| n.contains(&normalise(w)))
}

/// Whether this entry of the Apple menu restarts, shuts down or logs out.
fn ends_the_session(item: &str) -> bool {
    let ends = matches!(
        lexicon::effect(item, Match::Anywhere),
        Some(Kind::Power | Kind::Account)
    );
    let n = normalise(item);
    ends && n != "sleep" && !n.starts_with("force quit")
}

fn closing_of(label: &str, tab: String) -> Closing {
    const TABS: &[&str] = &[
        "tab",
        "pestana",
        "onglet",
        "pannello",
        "タブ",
        "标签",
        "標籤",
        "כרטיסייה",
    ];
    const APPS: &[&str] = &[
        "quit",
        "salir",
        "quitter",
        "beenden",
        "encerrar",
        "esci",
        "終了",
        "退出",
        "إنهاء",
        "יציאה",
    ];
    let n = normalise(label);
    let says = |all: &[&str]| {
        all.iter().any(|w| {
            let w = normalise(w);
            has_phrase(&n, &w) || (w.chars().any(is_dense) && n.contains(&w))
        })
    };
    if says(APPS) {
        Closing::App
    } else if says(TABS) {
        Closing::Tab(tab)
    } else {
        Closing::Window
    }
}

/// Everything that speaks against this input, beside what it might do outside. `is_named` says that the person spoke of the
/// app or the page that it opens.
pub(crate) fn judge(
    task: &Task,
    theirs: &Theirs,
    input: &Input,
    ctx: &Context<'_>,
    is_named: bool,
) -> Option<Unfit> {
    if task.by_hand {
        // They have done this very step themselves, and want it done again.
        return None;
    }
    if let Input::Type { target, text, .. } = input {
        return misplaced(task, ctx.snapshot, target, Some(text)).map(Unfit::Field);
    }
    if let Some(closing) = closes(input, ctx)
        && theirs.is_theirs(&closing, ctx.snapshot)
        && !task.wants_closed(&closing)
    {
        let title = shorten(&ctx.snapshot.window.title, 60);
        let what = match closing {
            Closing::Tab(_) => "this closes a tab that the person had open".into(),
            Closing::Window => format!("this closes “{title}”, which the person had open"),
            Closing::App => format!(
                "this quits {}, which the person had open",
                clean(&ctx.app.name)
            ),
            Closing::Changes => "this throws away changes in what the person had open".into(),
            Closing::Forced => "this ends an app at once and loses what was not saved in it".into(),
            Closing::Mac => "this closes everything that the person had open".into(),
        };
        let instead = if closing == Closing::Changes {
            "Take the button that goes back or saves, or ask them whether to save it"
        } else {
            "Leave it open, and go on with the task"
        };
        return Some(Unfit::Closes(format!(
            "{what}, and they did not ask for that. {instead}"
        )));
    }
    if is_named {
        return None;
    }
    leaves(task, theirs, input, ctx).map(Unfit::Leaves)
}

/// "Write a story in this document" is about one window. Another app or page has nothing to do with it, unless the
/// person names it or something has to be looked up or sent.
fn leaves(task: &Task, theirs: &Theirs, input: &Input, ctx: &Context<'_>) -> Option<String> {
    // Finder has files and no places to write. "This form" is in a window behind it, or in the file that is selected.
    let origin = theirs
        .origin
        .as_ref()
        .filter(|o| !apps::is_finder(&o.bundle_id))?;
    let is_away = match input {
        Input::OpenApp { bundle_id } => *bundle_id != origin.bundle_id,
        Input::OpenUrl { .. } => true,
        Input::FocusWindow { .. } => ctx.app.bundle_id != origin.bundle_id,
        Input::Key { keys, .. } => {
            ctx.app.bundle_id == origin.bundle_id
                && Chord::parse(keys).is_some_and(|c| c.cmd && c.key == "tab")
        }
        _ => false,
    };
    (is_away && task.stays_here(theirs.takes_text == Some(true))).then(|| {
        format!(
            "the task is about the window in {} that was in front when the person spoke. Nothing in it needs another app or page. Stay there",
            clean(&origin.name)
        )
    })
}

/// How many words, and how many of them the person used as well. Scripts without spaces are counted by letters.
fn count(text: &str) -> usize {
    let n = normalise(text);
    let dense = n.chars().filter(|c| is_dense(*c)).count();
    n.split(' ')
        .filter(|w| !w.is_empty() && !w.chars().any(is_dense))
        .count()
        + dense / 2
}

/// Sentences, and not a search, a name or an address.
fn is_prose(text: &str) -> bool {
    const A_SEARCH: usize = 6;
    let words = count(text);
    // Browsers take spaces after the first part of an address.
    let first = text.split_whitespace().next().unwrap_or_default();
    let is_address = first.len() == text.trim().len()
        || first.contains("://")
        || ["javascript:", "data:", "mailto:", "about:", "file:"]
            .iter()
            .any(|scheme| first.to_ascii_lowercase().starts_with(scheme));
    let has_sentences = text
        .trim_end()
        .trim_end_matches(['.', '!', '?', '。'])
        .contains(['.', '!', '?', '。', '\n']);
    !is_address && (words > A_SEARCH || (words >= 4 && has_sentences))
}

/// Why this text does not belong into this field. `None` stands for text that is still to be written, which is long.
pub(crate) fn misplaced(
    task: &Task,
    s: &Snapshot,
    target: &Target,
    text: Option<&str>,
) -> Option<String> {
    /// More than anybody calls a thing, or writes into one line.
    const A_TITLE: usize = 25;
    const ONE_LINE: usize = 40;
    let known = s.elements.iter().find(|e| e.r == target.r).cloned();
    let field = known.unwrap_or_else(|| stand_in(target));
    if !is_editable(&field.role) || field.role == "editor" {
        return None;
    }
    let name = match clean(&field.name).as_str() {
        "" => "this field".into(),
        name => format!("“{}”", shorten(name, 50)),
    };
    let is_address = lexicon::ADDRESS_BAR.names(&field);
    let finds = is_address || (lexicon::SEARCH_FIELD.names(&field) && !field.multiline);
    if finds {
        let fits = text.is_some_and(|t| !is_prose(t) || task.may_search_for(t));
        return (!fits).then(|| {
            let holds = if is_address {
                "web addresses and searches"
            } else {
                "searches"
            };
            format!("{name} takes {holds}, and this text is neither. Nothing was typed")
        });
    }
    let is_long = |most: usize| text.is_none_or(|t| count(t) > most);
    let is_multiline = field.multiline || matches!(field.role.as_str(), "textarea" | "text");
    let others = || {
        let mut all = s.elements.iter();
        all.any(|e| e.r != target.r && !e.secure && (e.multiline || e.role == "editor"))
    };
    let is_short = !is_multiline && lexicon::SHORT_FIELD.is_in(&field.name);
    if (is_short && is_long(A_TITLE)) || (!is_multiline && is_long(ONE_LINE) && others()) {
        return Some(format!(
            "{name} takes one short line, and this text is much longer. Nothing was typed"
        ));
    }
    let is_exact = lexicon::EXACT_FIELD.is_in(&field.name) && !is_multiline;
    (is_exact && text.is_none_or(is_prose))
        .then(|| format!("{name} takes a value, and this text is none. Nothing was typed"))
}

impl Task {
    /// They want this closed, left or thrown away.
    fn wants_closed(&self, closing: &Closing) -> bool {
        const MORE: &[&str] = &[
            "quit",
            "exit",
            "clean up",
            "salir",
            "quitte",
            "quitter",
            "beende",
            "beenden",
            "esci",
            "sair",
            "sai",
            "終了",
            "退出",
            "أنه",
            "צא",
            // To close, in the forms that a button does not have.
            "zumachen",
            "zuzumachen",
            "cierre",
            "cierrame",
            "cierralo",
            "cierrala",
            "cierralos",
            "cierralas",
            "cerrarlo",
            "cerrarla",
            "fermez",
            "chiudilo",
            "chiudila",
            "chiudili",
            "chiuda",
            "feche",
            "关上",
            "關上",
            "اغلق",
            "سكر",
            "סגרי",
            "תסגור",
            "תסגרי",
            "סגרו",
            "תסגרו",
        ];
        /// Ways to ask for "Force Quit" without its name.
        const STUCK: &[&str] = &[
            "kill",
            "force",
            "frozen",
            "stuck",
            "hangs",
            "hanging",
            "not responding",
            "erzwinge",
            "hangt",
            "eingefroren",
            "fuerza",
            "bloqueado",
            "bloqueada",
            "bloque",
            "bloquee",
            "bloccato",
            "bloccata",
            "travado",
            "travou",
        ];
        const SHUT_DOWN: &[&str] = &[
            "reboot",
            "power off",
            "power down",
            "turn off the mac",
            "turn off my mac",
            "turn off this mac",
            "turn the mac off",
            "turn my mac off",
            "turn this mac off",
            "log out",
            "log me out",
            "logout",
            "sign out",
            "sign me out",
            "neustarten",
            "starte neu",
            "mac neu",
            "neustart",
            "herunterfahren",
            "herunter",
            "melde mich ab",
            "reinicia",
            "reiniciar",
            "apaga el mac",
            "cierra sesion",
            "cierra la sesion",
            "redemarre",
            "redemarrer",
            "eteins",
            "deconnecte",
            "riavvia",
            "spegni",
            "desliga",
            "encerra a sessao",
        ];
        match closing {
            // "Delete the last paragraph and close the window" is about the paragraph.
            Closing::Changes => {
                return self.names(Kind::Discard)
                    || self.mentions("verwirf")
                    || self.said("rid of it")
                    || self.wants_nothing_saved();
            }
            Closing::Forced => return self.names(Kind::Power) || self.holds_any(STUCK),
            Closing::Mac => return self.names(Kind::Power) || self.holds_any(SHUT_DOWN),
            Closing::Tab(_) | Closing::Window | Closing::App => {}
        }
        let words = shutting(self.words());
        names_effect(&words, Kind::Close)
            || describes_effect(&words, Kind::Close)
            || self.holds_any(MORE)
            || shuts_in_two_parts(&words)
            || (self.wants_rid() && self.speaks_of_windows())
    }

    /// Whoever wants a window closed may not know that something in it was never saved.
    fn wants_nothing_saved(&self) -> bool {
        const UNSAVED: &[&str] = &[
            "without saving",
            "don t save",
            "dont save",
            "do not save",
            "not save",
            "no need to save",
            "don t need to save",
            "don t need the changes",
            "don t need my changes",
            "don t need it",
            "don t keep the changes",
            "don t keep it",
            "forget the changes",
            "ohne zu sichern",
            "ohne zu speichern",
            "nicht sichern",
            "nicht speichern",
            "sin guardar",
            "no guardes",
            "sans enregistrer",
            "senza salvare",
            "sem salvar",
            "sem guardar",
            "保存せず",
            "保存しない",
            "不保存",
            "不要保存",
        ];
        UNSAVED.iter().any(|w| self.said(w)) || self.holds_any(&["保存せず", "不保存"])
    }

    /// They want something gone, whatever it is.
    fn wants_rid(&self) -> bool {
        const RID: &[&str] = &["get rid of", "done with", "discard", "verwirf"];
        [Kind::Discard, Kind::Delete].iter().any(|k| self.names(*k)) || self.holds_any(RID)
    }

    /// "Delete the last paragraph" is about the text, and "delete this tab" and "get rid of it" are about the window.
    fn speaks_of_windows(&self) -> bool {
        const WINDOWS: &[&str] = &[
            "window",
            "windows",
            "tab",
            "tabs",
            "app",
            "apps",
            "browser",
            "fenster",
            "ventana",
            "pestana",
            "fenetre",
            "onglet",
            "finestra",
            "scheda",
            "janela",
            "aba",
            "ウインドウ",
            "タブ",
            "窗口",
            "視窗",
            "标签",
            "標籤",
            "نافذة",
            "חלון",
            "כרטיסייה",
        ];
        const ALL_OF_IT: &[&str] = &[
            "rid of it",
            "rid of this",
            "rid of that",
            "rid of them",
            "done with it",
            "done with this",
            "done with that",
        ];
        self.holds_any(WINDOWS) || ALL_OF_IT.iter().any(|w| self.said(w))
    }

    fn holds_any(&self, words: &[&str]) -> bool {
        words.iter().any(|w| self.mentions(w))
    }

    /// They want to find something out or to go to a page.
    fn searches(&self) -> bool {
        const SEARCH: &[&str] = &[
            "search",
            "look up",
            "look for",
            "find",
            "find out",
            "browse",
            "research",
            "web",
            "website",
            "internet",
            "online",
            "address",
            "url",
            "wikipedia",
            "suche",
            "finde",
            "recherchiere",
            "webseite",
            "busca",
            "buscar",
            "encuentra",
            "investiga",
            "cherche",
            "recherche",
            "trouve",
            "cerca",
            "trova",
            "procura",
            "pesquisa",
            "検索",
            "調べ",
            // Something has to be read first, which may be anywhere.
            "look at",
            "check",
            "read",
            "copy",
            "based on",
            "according to",
            "from the",
            "from my",
            "from this",
            "from that",
            "lies",
            "aus dem",
            "aus der",
            "搜索",
            "搜尋",
            "查找",
            "查一下",
            "ابحث",
            "חפש",
        ];
        // "This Google doc" is no search.
        const MADE_BY_GOOGLE: &[&str] = &[
            "doc",
            "docs",
            "document",
            "sheet",
            "sheets",
            "spreadsheet",
            "slide",
            "slides",
            "drive",
            "form",
            "forms",
            "chrome",
            "dokument",
            "documento",
            "keep",
            "tabelle",
            "hoja",
        ];
        let is_verb = |rest: &str| {
            let next = rest.split(' ').find(|w| !w.is_empty()).unwrap_or_default();
            !MADE_BY_GOOGLE.contains(&next)
        };
        let words = self.words();
        let mut google = words
            .match_indices("google")
            .map(|(i, g)| &words[i + g.len()..]);
        self.holds_any(SEARCH) || (self.mentions("google") && google.any(is_verb))
    }

    /// They want something put into words or into a document.
    pub(crate) fn writes(&self) -> bool {
        const WRITE: &[&str] = &[
            "write",
            "type",
            "add",
            "put",
            "fill",
            "fill in",
            "insert",
            "continue",
            "finish",
            "draft",
            "compose",
            "reply",
            "answer",
            "append",
            "make",
            "format",
            "rewrite",
            "schreib",
            "schreibe",
            "tippe",
            "erganze",
            "fuge",
            "fulle",
            "setze",
            "verfasse",
            "antworte",
            "escribe",
            "escribeme",
            "redacta",
            "anade",
            "agrega",
            "continua",
            "rellena",
            "responde",
            "ecris",
            "redige",
            "ajoute",
            "remplis",
            "reponds",
            "scrivi",
            "aggiungi",
            "compila",
            "rispondi",
            "escreve",
            "escreva",
            "adiciona",
            "preenche",
            "書い",
            "書き",
            "入力",
            "続け",
            "写一",
            "写个",
            "写下",
            "写在",
            "续写",
            "寫一",
            "寫個",
            "寫下",
            "填写",
            "填入",
            "اكتب",
            "أضف",
            "כתוב",
            "תכתוב",
            "הוסף",
            "המשך",
        ];
        self.holds_any(WRITE)
    }

    /// Whether these words may go into a field for searches: they asked for a search, or it is their own question.
    fn may_search_for(&self, text: &str) -> bool {
        const LONGEST: usize = 20;
        const SHORT: usize = 12;
        let words = count(text);
        if text.trim().contains('\n') || words > LONGEST {
            return false;
        }
        let n = normalise(text);
        let all: Vec<&str> = n.split(' ').filter(|w| w.chars().count() >= 3).collect();
        let said = all.iter().filter(|w| self.mentions_some(w)).count();
        let is_theirs = said * 5 >= all.len() * 3;
        if self.searches() {
            words <= SHORT || is_theirs
        } else {
            !self.writes() && is_theirs
        }
    }

    /// The request is about writing something in the window in front, and nothing in it leads anywhere else. "The letter"
    /// is that window only if it `takes_text`.
    pub(crate) fn stays_here(&self, takes_text: bool) -> bool {
        // Only words that say so. "Write a letter to my landlord here" sends nothing.
        const GOES_OUT: &[&str] = &[
            "send",
            "email",
            "e mail",
            "mail",
            "message",
            "share",
            "post",
            "publish",
            "upload",
            "forward",
            "reply",
            "tell",
            "invite",
            "attach",
            "schick",
            "schicke",
            "sende",
            "teile",
            "envia",
            "manda",
            "comparte",
            "envoie",
            "partage",
            "invia",
            "condividi",
            "送って",
            "共有",
            "发送",
            "分享",
            "أرسل",
            "שלח",
        ];
        self.speaks_of_here(takes_text)
            && self.writes()
            && !self.searches()
            && !self.holds_any(GOES_OUT)
    }

    /// "Here", "in this document", "continue this text". "Make slides from this document" is about something else.
    fn speaks_of_here(&self, takes_text: bool) -> bool {
        const HERE: &[&str] = &[
            "here", "in here", "hier", "aqui", "aca", "ici", "qui", "ここ", "这里", "這裡", "هنا",
            "כאן", "פה",
        ];
        const THIS: &[&str] = &[
            "this", "these", "dieses", "diesem", "diesen", "diese", "dieser", "este", "esta", "ce",
            "cette", "cet", "questo", "questa", "neste", "nesta", "deste",
        ];
        const THE: &[&str] = &["the", "that", "my", "das", "dem", "el", "la", "le", "il"];
        // One of each, because recognisers write "in this documents" as well.
        const THINGS: &[&str] = &[
            "document",
            "doc",
            "google doc",
            "page",
            "text",
            "sheet",
            "spreadsheet",
            "table",
            "note",
            "file",
            "slide",
            "window",
            "paragraph",
            "story",
            "letter",
            "editor",
            "field",
            "box",
            "form",
            "dokument",
            "seite",
            "tabelle",
            "blatt",
            "formular",
            "documento",
            "pagina",
            "texto",
            "hoja",
            "tabla",
            "feuille",
            "tableau",
            "texte",
            "testo",
            "foglio",
            "tabella",
            "folha",
            "tabela",
        ];
        const WITHIN: &[&str] = &[
            "この文書",
            "このドキュメント",
            "このページ",
            "这个文档",
            "這個文件",
            "这份文档",
            "这个页面",
            "هذا المستند",
            "المستند",
            "במסמך",
        ];
        // What comes before the place where something is to be written.
        const INTO: &[&str] = &[
            "in", "into", "onto", "on", "to", "inside", "within", "auf", "en", "dans", "sur",
            "nel", "nella", "su", "em", "no", "na", "a", "al",
        ];
        const GOES_ON: &[&str] = &[
            "continue", "finish", "fill", "complete", "extend", "format", "rewrite", "edit", "out",
            "schreib", "fulle", "erganze", "continua", "rellena", "completa", "remplis", "compila",
            "preenche", "neste", "nesta",
        ];
        const PARTS: &[&str] = &[
            "end",
            "top",
            "bottom",
            "beginning",
            "start",
            "middle",
            "rest",
            "ende",
            "anfang",
            "final",
            "principio",
            "fin",
            "debut",
            "fine",
            "inizio",
        ];
        let words: Vec<&str> = self.words().split(' ').collect();
        let is_place = |these: &[&str]| {
            (0..words.len()).any(|at| {
                let things = [1, 2].iter().filter_map(|n| words.get(at + 1..at + 1 + n));
                let is_thing = |t: &[&str]| {
                    let name = t.join(" ");
                    THINGS
                        .iter()
                        .any(|x| name == *x || name.strip_suffix('s') == Some(x))
                };
                if !these.contains(&words[at]) || !things.into_iter().any(is_thing) {
                    return false;
                }
                let before = at.checked_sub(1).map(|i| words[i]).unwrap_or_default();
                let earlier = at.checked_sub(2).map(|i| words[i]).unwrap_or_default();
                INTO.contains(&before)
                    || GOES_ON.contains(&before)
                    || GOES_ON.contains(&words[at])
                    || PARTS.contains(&earlier)
            })
        };
        self.holds_any(HERE)
            || self.holds_any(WITHIN)
            || is_place(THIS)
            || (takes_text && is_place(THE))
    }
}

/// "Mach das Fenster zu": the other half of the German verb stands at the end.
fn shuts_in_two_parts(words: &str) -> bool {
    const AFTER_IT: &[&str] = &["und", "aber", "bitte", "dann", "danach", "·"];
    let all: Vec<&str> = words.split(' ').collect();
    let Some(first) = all
        .iter()
        .position(|w| matches!(*w, "mach" | "mache" | "macht"))
    else {
        return false;
    };
    let is_end = |at: usize| all.get(at + 1).is_none_or(|next| AFTER_IT.contains(next));
    (first + 1..all.len()).any(|at| all[at] == "zu" && is_end(at))
}

/// The words without a "close" that shuts nothing, as in "a close friend" and "when does the shop close".
fn shutting(words: &str) -> String {
    const NEARBY: &[&str] = &[
        "to",
        "by",
        "friend",
        "friends",
        "enough",
        "family",
        "relative",
        "relatives",
        "together",
        "up",
        "relationship",
        "ones",
    ];
    const WHAT: &[&str] = &[
        "it",
        "this",
        "that",
        "these",
        "those",
        "the",
        "all",
        "every",
        "everything",
        "my",
        "both",
        "any",
        "anything",
        "them",
        "other",
        "window",
        "windows",
        "tab",
        "tabs",
        "down",
        "out",
    ];
    let all: Vec<&str> = words.split(' ').collect();
    let is_kept = |(at, w): &(usize, &&str)| {
        if !w.starts_with("clos") {
            return true;
        }
        let next = all.get(at + 1).copied().unwrap_or_default();
        let start = all[..*at].iter().map(|w| w.len() + 1).sum();
        !NEARBY.contains(&next)
            && matches!(**w, "close" | "closing")
            && (begins_a_wish(words, start) || WHAT.contains(&next))
    };
    let kept = all.iter().enumerate().filter(is_kept);
    kept.map(|(_, w)| *w).collect::<Vec<_>>().join(" ")
}
