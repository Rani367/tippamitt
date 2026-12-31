//! Things Tip can do again without a model: how they are recognised, cut into fixed parts and gaps, and found again.

use crate::days::dates;
use crate::snapshot::{is_entry, prune};
use crate::words::{joins_words, telling};
use contract::keep::{Act, Origin, Phrase, Piece, Routine, Spot};
use contract::{Button, Element, Input, MediaAction, Ref, Snapshot, Target, say};
use policy::{clean, normalise, place_of};
use std::ops::Range;

// ---- Text with gaps ----

/// Replace every value that stands in `text` as whole words by its gap.
pub fn cut(text: &str, values: &[String]) -> Phrase {
    let mut out: Phrase = Vec::new();
    let mut fixed = String::new();
    let mut at = 0;
    let mut order: Vec<usize> = (0..values.len())
        .filter(|i| !values[*i].trim().is_empty())
        .collect();
    order.sort_by_key(|i| std::cmp::Reverse(values[*i].len()));
    while at < text.len() {
        let before = text[..at].chars().next_back();
        let hit = order.iter().find_map(|i| {
            let end = starts_with(&text[at..], &values[*i])? + at;
            let edge = |a: Option<char>, b: Option<char>| match (a, b) {
                (Some(a), Some(b)) => {
                    !(a.is_alphanumeric() && b.is_alphanumeric())
                        || joins_words(a)
                        || joins_words(b)
                }
                _ => true,
            };
            let first = text[at..].chars().next();
            (edge(before, first)
                && edge(text[..end].chars().next_back(), text[end..].chars().next()))
            .then_some((*i, end))
        });
        if let Some((i, end)) = hit {
            if !fixed.is_empty() {
                out.push(Piece::Text(std::mem::take(&mut fixed)));
            }
            out.push(Piece::Gap(i));
            at = end;
        } else {
            let c = text[at..].chars().next().unwrap_or_default();
            fixed.push(c);
            at += c.len_utf8();
        }
    }
    if !fixed.is_empty() {
        out.push(Piece::Text(fixed));
    }
    out
}

/// Where `value` ends if `text` begins with it, whatever the capitals.
fn starts_with(text: &str, value: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for v in value.chars() {
        let (_, c) = chars.next()?;
        if c != v && !c.to_lowercase().eq(v.to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(i, _)| i))
}

pub fn fill(phrase: &Phrase, values: &[String]) -> String {
    let part = |p: &Piece| match p {
        Piece::Text(t) => t.clone(),
        Piece::Gap(i) => values.get(*i).cloned().unwrap_or_default(),
    };
    phrase.iter().map(part).collect()
}

/// The same for an address, in which a value with spaces or an `&` in it would mean something else.
pub fn fill_url(url: &Phrase, values: &[String]) -> String {
    fill(url, &encoded(values))
}

fn encoded(values: &[String]) -> Vec<String> {
    let one = |b: u8| match b {
        b if b.is_ascii_alphanumeric() || b"-._~".contains(&b) => char::from(b).to_string(),
        b => format!("%{b:02X}"),
    };
    values
        .iter()
        .map(|v| v.bytes().map(one).collect())
        .collect()
}

pub fn has_gap(phrase: &Phrase, i: usize) -> bool {
    phrase.contains(&Piece::Gap(i))
}

// ---- What the person says ----

/// Stand before what goes into a gap.
const BEFORE: &str = "to for with fur zu mit para con pour avec per com";
const FILLER: &str = "the a an my please ok okay hey now again can could would you just der die das den dem ein eine einen mein meine bitte mal el la los las un una mi por favor le les une mon ma mes il lo gli uma os as meu minha";
const RUN: &str = "run do start perform make play launch fuhre starte mach haz ejecuta inicia fais lance esegui avvia fai faz executa";
/// Beginnings and joints that say that something else is asked for as well.
const MORE: &str = "but and then without except instead unless if also not no don dont aber und dann ohne ausser statt nicht pero y luego sin no mais et puis sans pas ma e poi senza non mas depois sem nao when once until till after before while wenn sobald bis nachdem bevor cuando hasta quand des apres avant quando appena dopo prima ate";

/// Whether a request is to be done only once something has come. No step that is written down says so by itself.
pub fn waits(request: &str) -> bool {
    const WORDS: &str =
        "when once until till sobald wenn bis cuando hasta quand quando appena finche ate";
    const PHRASES: &[&str] = &["as soon as", "en cuanto", "des que", "jusqu a", "assim que"];
    const WITHIN: &[&str] = &[
        "たら",
        "次第",
        "まで",
        "的时候",
        "的時候",
        "等到",
        "一旦",
        "עד ש",
        "כאשר",
        "ברגע ש",
        "לכש",
        "عندما",
        "حتى",
        "حالما",
    ];
    let n = format!(" {} ", normalise(request));
    WORDS.split(' ').any(|w| n.contains(&format!(" {w} ")))
        || PHRASES.iter().any(|p| n.contains(&format!(" {p} ")))
        || WITHIN.iter().any(|w| request.contains(w))
}

/// What has to come before a request is to be done, as "the export is done", and whether the request begins with it. "Until"
/// says when something ends, and not when it begins.
pub fn awaited(request: &str) -> Option<(String, bool)> {
    const BEFORE: &[&str] = &[
        "as soon as",
        "when",
        "once",
        "sobald",
        "wenn",
        "en cuanto",
        "cuando",
        "des que",
        "quand",
        "appena",
        "quando",
        "assim que",
    ];
    /// "Tell me when it is there" is about the telling. What else they want comes at once.
    const TELL: &[&str] = &[
        "tell me",
        "let me know",
        "say",
        "notify me",
        "remind me",
        "ask me",
        "sag mir",
        "sag bescheid",
        "sag mir bescheid",
        "dime",
        "avisame",
        "dis moi",
        "previens moi",
        "dimmi",
        "avvisami",
        "me avisa",
        "me diz",
    ];
    /// Whoever says one of these first has not begun yet.
    const LEADS: &str = "ok okay so um uh hey tip please and bitte";
    /// What Tip itself has done by then is a step of the task, and nothing to wait for: "once you've read it".
    const BY_TIP: &[&str] = &[
        "you ve ",
        "you have ",
        "you re done",
        "you are done",
        "du fertig bist",
        "tu as ",
        "hayas ",
    ];
    let clauses: Vec<&str> = request.split([',', ';']).collect();
    for (i, clause) in clauses.iter().enumerate() {
        let normal = normalise(clause);
        let padded = format!(" {normal} ");
        let found = BEFORE
            .iter()
            .filter_map(|b| Some((padded.find(&format!(" {b} "))?, b.len() + 2)));
        let Some((at, long)) = found.min() else {
            continue;
        };
        if TELL
            .iter()
            .any(|t| padded[..at].ends_with(&format!(" {t}")))
        {
            continue;
        }
        let said = padded[at + long..].trim();
        // "When it is done then move it"
        let said = said.split(" then ").next().unwrap_or(said);
        let leads = padded[..at]
            .split_whitespace()
            .all(|w| LEADS.split(' ').any(|l| l == w));
        if BY_TIP.iter().any(|b| said.starts_with(b)) {
            continue;
        }
        if !said.is_empty() {
            return Some((said.to_string(), i == 0 && leads));
        }
    }
    None
}

/// How a step that waits is written down, as in `until “Join” appears`.
const UNTIL: &str = "until ";
/// How a row begins that was picked by reading it. The rest is for the model.
const ROW: &str = "the right row in ";

pub fn is_wait(act: &Act) -> bool {
    matches!(act, Act::Sight { what } if what.starts_with(UNTIL))
}

/// `for_what` is such as `“Join” appears`.
pub fn a_wait(for_what: &str) -> Act {
    Act::Sight {
        what: format!("{UNTIL}{for_what}"),
    }
}

/// The wait that a request speaks of, where nobody has written down which one it was.
pub fn some_wait() -> Act {
    a_wait("it is time, as TASK says")
}

struct Token {
    text: String,
    at: Range<usize>,
}

fn tokens(s: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut from: Option<usize> = None;
    let mut push = |a: usize, b: usize| {
        let text = normalise(&s[a..b]).replace(' ', "");
        if !text.is_empty() {
            out.push(Token { text, at: a..b });
        }
    };
    for (i, c) in s.char_indices().chain([(s.len(), ' ')]) {
        let dense = matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{0E00}'..='\u{0E7F}');
        if !c.is_alphanumeric() && !is_combining(c) || dense {
            if let Some(a) = from.take() {
                push(a, i);
            }
            if dense {
                push(i, i + c.len_utf8());
            }
        } else if from.is_none() {
            from = Some(i);
        }
    }
    out
}

/// Marks that belong to the letter before them.
fn is_combining(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{0591}'..='\u{05C7}' | '\u{064B}'..='\u{0655}')
}

enum Want {
    Word(String),
    Gap(usize),
}

fn is_filler(w: &str) -> bool {
    FILLER.split(' ').any(|f| f == w)
}

/// Match words against a pattern. Every word of the pattern has to be there in its order and nothing else but filler.
fn fits(want: &[Want], got: &[Token], said: &str, values: &mut [Option<String>]) -> bool {
    const MOST: usize = 12;
    let Some(first) = want.first() else {
        return got.iter().all(|t| is_filler(&t.text));
    };
    match first {
        Want::Word(w) => {
            if got.first().is_some_and(|t| t.text == *w)
                && fits(&want[1..], &got[1..], said, values)
            {
                return true;
            }
            if is_filler(w) && fits(&want[1..], got, said, values) {
                return true;
            }
            got.first().is_some_and(|t| is_filler(&t.text)) && fits(want, &got[1..], said, values)
        }
        Want::Gap(i) => {
            if got.len() > 1
                && BEFORE.split(' ').any(|b| b == got[0].text)
                && fits(want, &got[1..], said, values)
            {
                return true;
            }
            for n in 1..=got.len().min(MOST) {
                if MORE.split(' ').any(|m| m == got[n - 1].text) {
                    return false;
                }
                let value = &said[got[0].at.start..got[n - 1].at.end];
                // A comma or a stop in the middle begins another thought.
                if value.contains([',', ';', '，', '。']) || value.contains(". ") {
                    return false;
                }
                // The same gap a second time holds the same words.
                let before = values[*i].clone();
                if before
                    .as_ref()
                    .is_some_and(|b| normalise(b) != normalise(value))
                {
                    continue;
                }
                values[*i] = Some(value.to_string());
                if fits(&want[1..], &got[n..], said, values) {
                    return true;
                }
                values[*i] = before;
            }
            false
        }
    }
}

fn pattern(phrase: &Phrase) -> Vec<Want> {
    let mut out = Vec::new();
    for p in phrase {
        match p {
            Piece::Text(t) => out.extend(tokens(t).into_iter().map(|t| Want::Word(t.text))),
            Piece::Gap(i) => out.push(Want::Gap(*i)),
        }
    }
    out
}

/// Which routine these words ask for, and what goes into its gaps. `None` in a gap means that it was left out.
pub fn called<'a>(
    words: &str,
    routines: &'a [Routine],
) -> Option<(&'a Routine, Vec<Option<String>>)> {
    let got = tokens(words);
    let after_run = got
        .iter()
        .position(|t| !is_filler(&t.text))
        .filter(|i| RUN.split(' ').any(|r| r == got[*i].text));
    // "Run", if it is there, is no part of the sentence.
    let starts = [Some(0), after_run.map(|i| i + 1)];
    for r in routines {
        let say = pattern(&r.say);
        let tells = |w: &Want| matches!(w, Want::Word(t) if !is_filler(t));
        for from in starts
            .into_iter()
            .flatten()
            .filter(|_| say.iter().any(tells))
        {
            let mut values = vec![None; r.gaps.len()];
            if fits(&say, &got[from..], words, &mut values) {
                return Some((r, values));
            }
        }
        // The name alone, "run" and the name, or everything up to a gap at the end.
        let name: Vec<Want> = tokens(&r.name)
            .into_iter()
            .map(|t| Want::Word(t.text))
            .collect();
        let mut short = pattern(&r.say);
        if let Some(Want::Gap(_)) = short.last() {
            short.pop();
            // "to", "for" and the like, which stand before it.
            if short.len() > 2 {
                short.pop();
            }
        }
        for want in [&name, &short] {
            if want.is_empty()
                || short.iter().any(|w| matches!(w, Want::Gap(_))) && std::ptr::eq(want, &short)
            {
                continue;
            }
            for from in starts.into_iter().flatten() {
                let mut none = vec![None; r.gaps.len()];
                if fits(want, &got[from..], words, &mut none) {
                    return Some((r, none));
                }
            }
        }
    }
    None
}

/// Words that make a routine come back by itself: "every Friday at 4 send the weekly report to Sam".
const EVERY: &str = "every each daily weekly weekdays mondays tuesdays wednesdays thursdays fridays saturdays sundays jeden jede taglich werktags montags dienstags mittwochs donnerstags freitags samstags sonntags cada diariamente chaque tous ogni tutti todos todas toda \u{6bce} \u{6bcf} \u{0643}\u{0644} \u{05db}\u{05dc}";

/// A routine with the words that say when. They stand before it or behind it.
pub fn timed<'a>(
    words: &str,
    routines: &'a [Routine],
) -> Option<(&'a Routine, Vec<Option<String>>, String)> {
    let all = tokens(words);
    let is_every = |t: &Token| EVERY.split(' ').any(|e| e == t.text);
    // "Weekly" may be part of the name, so each of these words gets its turn.
    let marks: Vec<usize> = (0..all.len()).filter(|i| is_every(&all[*i])).collect();
    let behind = marks
        .iter()
        .filter(|i| **i > 0)
        .map(|i| (&words[..all[*i].at.start], &words[all[*i].at.start..]));
    let first = *marks.first()?;
    let before =
        (first + 1..all.len()).map(|i| (&words[all[i].at.start..], &words[..all[i].at.start]));
    behind.chain(before).find_map(|(what, when)| {
        let what = what.trim_end_matches([' ', ',']);
        called(what, routines).map(|(r, v)| (r, v, when.trim_matches([' ', ',', '.']).to_string()))
    })
}

/// The one routine that a request is likely to be about, for the model to look at.
pub fn alike<'a>(words: &str, routines: &'a [Routine]) -> Option<&'a Routine> {
    let said = telling(words);
    let score = |r: &Routine| {
        let own = telling(&format!("{} {}", r.name, fill(&r.say, &[])));
        if own.is_empty() {
            0.0
        } else {
            own.intersection(&said).count() as f64 / own.len() as f64
        }
    };
    let mut all: Vec<(f64, &Routine)> = routines.iter().map(|r| (score(r), r)).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = all.first().filter(|(s, _)| *s >= 0.6)?;
    all.get(1)
        .is_none_or(|(s, _)| *s < best.0)
        .then_some(best.1)
}

// ---- Writing down what was done ----

/// What a control is called on screen: its name, or the label or the file name that is printed for it.
fn name_of(s: &Snapshot, r: Ref) -> String {
    let e = s.elements.iter().find(|e| e.r == r);
    let own = e.map(|e| clean(&e.name)).unwrap_or_default();
    // Rows of files are named by their columns, and hold the file name in a field.
    if !own.is_empty() && !e.is_some_and(|e| is_entry(&e.role)) {
        return own;
    }
    let shown = prune(s.elements.iter());
    let label = shown
        .iter()
        .find(|x| x.element.r == r)
        .and_then(|x| x.label);
    if let Some(l) = label {
        return clean(l);
    }
    own
}

/// The words of a long text that the person said as well. The rest is what a mail or a page says, which changes, and is
/// nobody's business on the disk.
fn gist(text: &str, said: &str) -> String {
    if !is_content(text) {
        return text.to_string();
    }
    let asked = telling(said);
    let is_said = |w: &&str| {
        telling(w)
            .iter()
            .any(|t| asked.iter().any(|a| crate::words::same(a, t)))
    };
    text.split_whitespace()
        .filter(is_said)
        .collect::<Vec<_>>()
        .join(" ")
}

fn mark(t: &Target, s: &Snapshot, said: &str) -> Spot {
    let text = |s: String| {
        vec![Piece::Text(s)]
            .into_iter()
            .filter(|p| *p != Piece::Text(String::new()))
            .collect()
    };
    let mut name = name_of(s, t.r);
    if name.is_empty() {
        name = clean(&t.name);
    }
    let place = Some(place(s, t.r)).filter(|w| !w.is_empty() && *w != name);
    if family(&t.role) == "entry" {
        name = gist(&name, said);
    }
    let place = place.map(|p| gist(&p, said));
    Spot {
        role: t.role.clone(),
        name: text(name),
        identifier: t.identifier.clone(),
        beside: text(place.unwrap_or_default()),
        group: s
            .elements
            .iter()
            .find(|e| e.r == t.r)
            .and_then(|e| e.group.clone()),
    }
}

/// One input as part of a routine. `None` for what a routine can do without.
pub fn write_down(
    input: &Input,
    s: &Snapshot,
    said: &str,
    app_name: impl Fn(&str) -> String,
) -> Option<Act> {
    if let Input::Click { target, .. } = input
        && family(&target.role) == "entry"
        && !name_of(s, target.r).is_empty()
        && gist(&name_of(s, target.r), said).is_empty()
    {
        // Picked by reading it, such as the newest one.
        let list = s
            .elements
            .iter()
            .find(|e| e.r == target.r)
            .and_then(|e| e.group.clone());
        return Some(Act::Sight {
            what: format!("{ROW}{}", list.unwrap_or("the list".into())),
        });
    }
    let whole = |t: &str| vec![Piece::Text(t.to_string())];
    let by_sight = |t: &Target| t.point.is_some() && !t.confirmed_name;
    Some(match input {
        Input::Click { target, .. } | Input::Type { target, .. } if by_sight(target) => {
            Act::Sight {
                what: clean(&target.name),
            }
        }
        Input::Click {
            target,
            button: Button::Right,
            ..
        } => Act::RightClick {
            at: mark(target, s, said),
        },
        Input::Click {
            target,
            count: 0 | 1,
            ..
        } => Act::Click {
            at: mark(target, s, said),
            to: s
                .elements
                .iter()
                .find(|e| e.r == target.r)
                .filter(|e| family(&e.role) == "toggle")
                .and_then(|e| e.states.checked)
                .map(|on| !on),
        },
        Input::Click { target, .. } => Act::DoubleClick {
            at: mark(target, s, said),
        },
        Input::Type { target, text, mode } => Act::Type {
            at: mark(target, s, said),
            text: whole(text),
            mode: *mode,
            origin: if dates(text).is_empty() {
                Origin::Fixed
            } else {
                Origin::Anew
            },
        },
        Input::Key { keys, .. } => Act::Key { keys: keys.clone() },
        Input::Menu { path, .. } => Act::Menu {
            path: path.iter().map(|p| whole(p)).collect(),
        },
        Input::Drag { from, to, .. } if by_sight(from) || by_sight(to) => Act::Sight {
            what: clean(&from.name),
        },
        Input::Drag { from, to, .. } => Act::Drag {
            at: mark(from, s, said),
            to: mark(to, s, said),
        },
        Input::Select { target, text } => Act::Select {
            at: mark(target, s, said),
            text: whole(text),
        },
        Input::Slide { target, to } => Act::Slide {
            at: mark(target, s, said),
            to: *to,
        },
        Input::Hover { target } => Act::Hover {
            at: mark(target, s, said),
        },
        Input::OpenApp { bundle_id } => Act::Open {
            app: bundle_id.clone(),
            name: app_name(bundle_id),
        },
        Input::OpenUrl { url } => Act::OpenUrl { url: whole(url) },
        Input::Media { action } => Act::Media { action: *action },
        Input::Scroll { target, dir } => Act::Scroll {
            at: mark(target, s, said),
            dir: *dir,
        },
        // Windows are brought up by their app.
        Input::FocusWindow { .. } => return None,
    })
}

/// Put gaps where the values stood.
pub fn with_gaps(acts: &[Act], values: &[String]) -> Vec<Act> {
    let c = |p: &Phrase| cut(&fill(p, values), values);
    let m = |k: &Spot| Spot {
        name: c(&k.name),
        beside: c(&k.beside),
        ..k.clone()
    };
    acts.iter()
        .map(|a| match a {
            Act::Click { at, to } => Act::Click { at: m(at), to: *to },
            Act::DoubleClick { at } => Act::DoubleClick { at: m(at) },
            Act::RightClick { at } => Act::RightClick { at: m(at) },
            Act::Scroll { at, dir } => Act::Scroll {
                at: m(at),
                dir: *dir,
            },
            Act::Type {
                at,
                text,
                mode,
                origin,
            } => Act::Type {
                at: m(at),
                text: c(text),
                mode: *mode,
                origin: *origin,
            },
            Act::Menu { path } => Act::Menu {
                path: path.iter().map(c).collect(),
            },
            Act::OpenUrl { url } => Act::OpenUrl {
                url: cut(&fill_url(url, values), &encoded(values)),
            },
            Act::Drag { at, to } => Act::Drag {
                at: m(at),
                to: m(to),
            },
            Act::Select { at, text } => Act::Select {
                at: m(at),
                text: c(text),
            },
            Act::Slide { at, to } => Act::Slide { at: m(at), to: *to },
            Act::Hover { at } => Act::Hover { at: m(at) },
            Act::Open { .. } | Act::Key { .. } | Act::Media { .. } | Act::Sight { .. } => a.clone(),
        })
        .collect()
}

/// Without a model, a gap is a text that was typed exactly as it was said.
pub fn plain_gaps(request: &str, acts: &[Act]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in acts {
        let Act::Type {
            text,
            origin: Origin::Fixed,
            ..
        } = a
        else {
            continue;
        };
        let text = fill(text, &[]);
        let one = vec![text.clone()];
        let is_said = !telling(&text).is_empty() && has_gap(&cut(request, &one), 0);
        if is_said && !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

/// Whether typed text holds something that nobody said and that a window showed, such as an order number. Then it has to
/// be read again next time.
pub fn was_read(
    text: &str,
    said: &str,
    witness: &crate::witness::Witness,
    check_numbers: bool,
) -> bool {
    let asked = telling(said);
    let is_read = |w: &String| !asked.iter().any(|a| crate::words::same(a, w)) && witness.knows(w);
    let (typed, said) = (normalise(text), normalise(said));
    let is_number = |w: &str| w.len() >= 2 && w.bytes().all(|b| b.is_ascii_digit());
    let is_new = |w: &str| is_number(w) && !said.split(' ').any(|s| s == w);
    telling(text).iter().any(is_read) || (check_numbers && typed.split(' ').any(is_new))
}

// ---- Finding a control again ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spotted {
    One(Ref),
    None,
    /// Several fit, and nothing tells them apart.
    Many,
}

fn family(role: &str) -> &str {
    match role {
        "field" | "combobox" | "textarea" | "searchfield" | "editor" => "text",
        "button" | "link" | "menuitem" | "popup" => "press",
        "row" | "cell" | "listitem" | "treeitem" => "entry",
        "checkbox" | "switch" => "toggle",
        other => other,
    }
}

fn letters(s: &str) -> String {
    normalise(s).replace(' ', "")
}

fn without_digits(s: &str) -> String {
    s.chars().filter(|c| !c.is_numeric()).collect()
}

/// The name of a mail or a note is its content. A place in a sidebar has a short name that stays.
fn is_content(name: &str) -> bool {
    let words = name.split_whitespace().count();
    words > 4 || (words > 2 && name.chars().any(char::is_numeric))
}

pub fn locate(mark: &Spot, values: &[String], s: &Snapshot) -> Spotted {
    let wanted = letters(&fill(&mark.name, values));
    let beside = telling(&fill(&mark.beside, values));
    let stands_there = |r: Ref| {
        let there = telling(&place(s, r));
        !beside.is_empty()
            && beside
                .iter()
                .all(|b| there.iter().any(|t| crate::words::same(b, t)))
    };
    let same_kind: Vec<&Element> = s
        .elements
        .iter()
        .filter(|e| !e.states.disabled && !e.secure && family(&e.role) == family(&mark.role))
        .collect();
    if wanted.is_empty() {
        // Without a name there is only the text beside it, the keyboard, or being the only one.
        let bare: Vec<&Element> = same_kind
            .iter()
            .copied()
            .filter(|e| letters(&name_of(s, e.r)).is_empty())
            .collect();
        let near = |e: &&Element| stands_there(e.r);
        let by_place: Vec<&Element> = bare.iter().copied().filter(near).collect();
        let focused: Vec<&Element> = bare
            .iter()
            .copied()
            .filter(|e| e.states.focused || s.focus == Some(e.r))
            .collect();
        for some in [by_place, focused, bare] {
            if let [one] = some.as_slice() {
                return Spotted::One(one.r);
            }
        }
        return Spotted::None;
    }
    let id = mark.identifier.as_deref().filter(|i| !i.is_empty());
    let named: Vec<(&Element, String)> = same_kind
        .iter()
        .map(|e| (*e, letters(&name_of(s, e.r))))
        .collect();
    let numbers = without_digits(&wanted);
    let keys = telling(&fill(&mark.name, values));
    let holds_keys = |e: &Element| {
        let there = telling(&format!("{} {}", e.name, name_of(s, e.r)));
        !keys.is_empty()
            && keys
                .iter()
                .all(|k| there.iter().any(|t| crate::words::same(k, t)))
    };
    type Tier<'a> = Box<dyn Fn(&(&Element, String)) -> bool + 'a>;
    let tiers: [Tier; 5] = [
        Box::new(|(e, n)| {
            *n == wanted && e.role == mark.role && id.is_some() && e.identifier.as_deref() == id
        }),
        Box::new(|(e, n)| *n == wanted && e.role == mark.role),
        Box::new(|(_, n)| *n == wanted),
        // "Inbox (3)" is "Inbox (12)" a day later.
        Box::new(|(_, n)| {
            numbers.chars().count() >= 3 && numbers != wanted && without_digits(n) == numbers
        }),
        // Of a mail or a note only the words are kept that the person said, and one entry has to have them all.
        Box::new(|(e, _)| family(&e.role) == "entry" && holds_keys(e)),
    ];
    for tier in &tiers {
        let fits: Vec<Ref> = named.iter().filter(|x| tier(x)).map(|(e, _)| e.r).collect();
        match fits.as_slice() {
            [] => {}
            [one] => return Spotted::One(*one),
            many => {
                let near: Vec<Ref> = many.iter().copied().filter(|r| stands_there(*r)).collect();
                let grouped: Vec<Ref> = named
                    .iter()
                    .map(|(e, _)| *e)
                    .filter(|e| {
                        many.contains(&e.r) && mark.group.is_some() && e.group == mark.group
                    })
                    .map(|e| e.r)
                    .collect();
                return match (near.as_slice(), grouped.as_slice()) {
                    ([one], _) => Spotted::One(*one),
                    ([], [one]) => Spotted::One(*one),
                    _ => Spotted::Many,
                };
            }
        }
    }
    Spotted::None
}

/// The words of the row that something is in, or beside it. A file name in a list is a field that holds it.
fn place(s: &Snapshot, r: Ref) -> String {
    if let Some(place) = place_of(&s.elements, r) {
        return place.words;
    }
    let field = s
        .elements
        .iter()
        .find(|e| e.r == r && !e.secure && !e.multiline);
    let value = field.filter(|e| family(&e.role) == "text" && clean(&e.name).is_empty());
    value
        .and_then(|e| e.value.as_deref())
        .map(|v| policy::shorten(v, 60))
        .unwrap_or_default()
}

/// One act in words, for the page and for the model.
pub fn tell(act: &Act, values: &[String]) -> String {
    use crate::snapshot::quote;
    let at = |m: &Spot| {
        let name = fill(&m.name, values);
        let place = fill(&m.beside, values);
        let mut out = if name.is_empty() {
            m.role.clone()
        } else {
            format!("{} {}", m.role, quote(&name, 60))
        };
        if !place.is_empty() {
            out.push_str(&format!(" beside {}", quote(&place, 60)));
        }
        out
    };
    match act {
        Act::Open { name, .. } => format!("open {}", quote(name, 40)),
        Act::Click { at: m, .. } => format!("click {}", at(m)),
        Act::DoubleClick { at: m } => format!("double_click {}", at(m)),
        Act::RightClick { at: m } => format!("right_click {}", at(m)),
        Act::Type {
            at: m,
            text,
            origin,
            ..
        } => {
            let text = quote(&fill(text, values), 160);
            match origin {
                Origin::Fixed => format!("type into {} {text}", at(m)),
                Origin::Anew => format!(
                    "type into {} something like {text}, but right for now",
                    at(m)
                ),
                Origin::Read => format!(
                    "type into {} what the screen says now, as {text} was last time",
                    at(m)
                ),
                Origin::MadeUp => {
                    format!("write into {} a new text, as {text} was last time", at(m))
                }
            }
        }
        Act::Drag { at: m, to } => format!("drag {} onto {}", at(m), at(to)),
        Act::Select { at: m, text } => {
            format!("select {} in {}", quote(&fill(text, values), 160), at(m))
        }
        Act::Slide { at: m, to } => format!("slide {} to {to}", at(m)),
        Act::Hover { at: m } => format!("hover {}", at(m)),
        Act::Key { keys } => format!("key {keys}"),
        Act::Scroll { dir, .. } => format!("scroll {dir:?}").to_lowercase(),
        Act::Menu { path } => format!(
            "menu {}",
            quote(
                &path
                    .iter()
                    .map(|p| fill(p, values))
                    .collect::<Vec<_>>()
                    .join(" > "),
                80
            )
        ),
        Act::OpenUrl { url } => format!("open_url {}", quote(&fill_url(url, values), 160)),
        Act::Media { action } => format!("media {action:?}"),
        Act::Sight { what } if is_wait(act) => format!("wait {}", clean(what)),
        Act::Sight { what } => format!("look for {} and click it", quote(what, 60)),
    }
}

/// One act for the person to read. Gaps show what stood in them last.
pub fn label(act: &Act, values: &[String]) -> String {
    use crate::snapshot::cut_words;
    let q = |p: &Phrase| format!("“{}”", cut_words(&clean(&fill(p, values)), 60));
    let at = |m: &Spot| {
        if fill(&m.name, values).trim().is_empty() {
            say!("a place without a name")
        } else {
            q(&m.name)
        }
    };
    match act {
        Act::Open { name, .. } => say!("Open {name}", name = name),
        Act::Click { at: m, .. } => say!("Click {name}", name = at(m)),
        Act::DoubleClick { at: m } => say!("Double-click {name}", name = at(m)),
        Act::RightClick { at: m } => say!("Right-click {name}", name = at(m)),
        Act::Type {
            at: m,
            text,
            origin,
            ..
        } => {
            let (text, name) = (q(text), at(m));
            match origin {
                Origin::Fixed => say!("Type {text} into {name}", text = text, name = name),
                Origin::Anew | Origin::MadeUp => {
                    say!(
                        "Write something like {text} into {name}",
                        text = text,
                        name = name
                    )
                }
                Origin::Read => say!(
                    "Look up what goes into {name}. Last time: {text}",
                    text = text,
                    name = name
                ),
            }
        }
        Act::Drag { at: m, to } => say!("Drag {name} to {place}", name = at(m), place = at(to)),
        Act::Select { at: m, text } if fill(text, values).is_empty() => {
            say!("Select all of {name}", name = at(m))
        }
        Act::Select { at: m, text } => {
            say!("Select {text} in {name}", text = q(text), name = at(m))
        }
        Act::Slide { at: m, to } => say!("Set {name} to {n}%", name = at(m), n = to),
        Act::Hover { at: m } => say!("Point at {name}", name = at(m)),
        Act::Key { keys } => say!("Press {keys}", keys = crate::lesson::symbols(keys)),
        Act::Scroll { .. } => say!("Scroll if needed"),
        Act::Menu { path } => {
            let path: Vec<String> = path.iter().map(|p| fill(p, values)).collect();
            say!("Choose “{path}”", path = path.join(" ▸ "))
        }
        Act::OpenUrl { url } => say!("Open {name}", name = cut_words(&fill_url(url, values), 60)),
        Act::Media { action } => match action {
            MediaAction::PlayPause => say!("Play or pause"),
            MediaAction::Next => say!("Next track"),
            MediaAction::Previous => say!("Previous track"),
            MediaAction::VolumeUp => say!("Turn the volume up"),
            MediaAction::VolumeDown => say!("Turn the volume down"),
            MediaAction::Mute => say!("Switch the sound off or on"),
        },
        Act::Sight { .. } if is_wait(act) => say!("Wait for what you said"),
        Act::Sight { what } if what.starts_with(ROW) => {
            say!("Pick the right one in the list")
        }
        Act::Sight { what } => say!("Look for “{name}”", name = clean(what)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{el, snapshot};

    #[test]
    fn a_step_reads_like_something_that_people_do() {
        let keys = Act::Key {
            keys: "cmd+shift+d".into(),
        };
        assert_eq!(label(&keys, &[]), "Press ⇧⌘D");
        let mut s = snapshot(
            "Mail",
            "Inbox",
            vec![el(1, "row", "Your invoice for December from Ruth")],
        );
        s.elements[0].group = Some("list \"Messages\"".into());
        let click = Input::Click {
            target: Target {
                r: s.elements[0].r,
                role: "row".into(),
                name: "Your invoice for December from Ruth".into(),
                confirmed_name: true,
                identifier: None,
                secure: false,
                multiline: false,
                frame: None,
                point: None,
            },
            button: Button::Left,
            count: 1,
        };
        let act = write_down(&click, &s, "open the newest mail", |_| String::new()).unwrap();
        assert!(matches!(&act, Act::Sight { what } if what.contains("Messages")));
        assert_eq!(label(&act, &[]), "Pick the right one in the list");
    }

    #[test]
    fn a_time_is_told_from_the_rest() {
        let all = [routine(
            "Weekly report",
            "Send the weekly report to Sam",
            &["Sam"],
        )];
        let got =
            |w: &str| timed(w, &all).map(|(_, v, when)| (v[0].clone().unwrap_or_default(), when));
        let some = |v: &str, w: &str| Some((v.to_string(), w.to_string()));
        assert_eq!(
            got("send the weekly report to Sam every Friday at 4 pm"),
            some("Sam", "every Friday at 4 pm")
        );
        assert_eq!(
            got("Every Friday at 4, send the weekly report to Dana Levi."),
            some("Dana Levi", "Every Friday at 4")
        );
        assert_eq!(
            got("run weekly report each morning at eight"),
            some("", "each morning at eight")
        );
        assert_eq!(got("send the weekly report to Sam"), None);
        assert_eq!(got("archive every mail from Sam"), None);
    }

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }
    fn routine(name: &str, request: &str, gaps: &[&str]) -> Routine {
        let gaps = v(gaps);
        Routine {
            id: name.into(),
            name: name.into(),
            say: cut(request, &gaps),
            gaps,
            acts: vec![],
            proofs: vec![],
            done: vec![],
            by_hand: false,
            made: String::new(),
            stumbled: None,
            schedule: None,
            last: None,
        }
    }

    #[test]
    fn gaps_are_whole_words_whatever_the_capitals() {
        let p = cut("Hi sam, the sample for Sam", &v(&["Sam"]));
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            r#"["Hi ",0,", the sample for ",0]"#
        );
        assert_eq!(fill(&p, &v(&["Dana"])), "Hi Dana, the sample for Dana");
        assert_eq!(
            fill(&cut("サムに送って", &v(&["サム"])), &v(&["田中"])),
            "田中に送って"
        );
    }

    #[test]
    fn a_routine_is_called_in_the_words_it_was_taught_in() {
        let all = [
            routine("Weekly report", "Send the weekly report to Sam", &["Sam"]),
            routine(
                "Morning mail",
                "archive everything from the newsletter",
                &[],
            ),
            routine("レポート", "サムに週報を送って", &["サム"]),
        ];
        let got = |w: &str| called(w, &all).map(|(r, g)| (r.name.clone(), g));
        let some = |n: &str, g: &[Option<&str>]| {
            Some((
                n.to_string(),
                g.iter().map(|x| x.map(str::to_string)).collect::<Vec<_>>(),
            ))
        };
        assert_eq!(
            got("send the weekly report to Dana Levi."),
            some("Weekly report", &[Some("Dana Levi")])
        );
        assert_eq!(
            got("Please send weekly report to dana@corp.test"),
            some("Weekly report", &[Some("dana@corp.test")])
        );
        assert_eq!(got("run weekly report"), some("Weekly report", &[None]));
        assert_eq!(
            got("send the weekly report"),
            some("Weekly report", &[None])
        );
        assert_eq!(got("Morning mail"), some("Morning mail", &[]));
        assert_eq!(
            got("please run send the weekly report to Dana"),
            some("Weekly report", &[Some("Dana")])
        );
        assert_eq!(got("田中に週報を送って"), some("レポート", &[Some("田中")]));
        for other in [
            "send the weekly report to Sam but without the numbers",
            "send the weekly report to Sam and then open Notes",
            "send the weekly report to Sam when the export is done",
            "send the weekly report to Sam once Dana has answered",
            "send the monthly report to Sam",
            "do not send the weekly report to Sam",
            "send the weekly report to Sam, not to Dana",
            "delete the weekly report",
            "open the weekly report",
            "what is in the weekly report",
            "report",
        ] {
            assert_eq!(got(other), None, "{other}");
        }
        assert_eq!(
            alike("could Dana get the weekly report, send it", &all).map(|r| r.name.as_str()),
            Some("Weekly report")
        );
        assert_eq!(alike("open the door", &all).map(|r| r.name.as_str()), None);
    }

    #[test]
    fn a_request_that_waits_is_known_by_its_words() {
        for words in [
            "send the report to Sam when the export is done",
            "click Join as soon as the host lets me in",
            "Schick den Bericht, sobald der Export fertig ist",
            "書き出しが終わったら送って",
        ] {
            assert!(waits(words), "{words}");
        }
        assert!(!waits("send the weekly report to Sam"));
        assert_eq!(
            tell(&some_wait(), &[]),
            "wait until it is time, as TASK says"
        );
    }

    #[test]
    fn a_value_in_an_address_is_written_as_an_address_needs_it() {
        let act = |url: &str| Act::OpenUrl { url: cut(url, &[]) };
        let taught = with_gaps(
            &[act("https://search.test/?q=night%20trains&page=1")],
            &v(&["night trains"]),
        );
        let [Act::OpenUrl { url }] = taught.as_slice() else {
            panic!("{taught:?}")
        };
        assert!(has_gap(url, 0));
        assert_eq!(
            fill_url(url, &v(&["fish & chips"])),
            "https://search.test/?q=fish%20%26%20chips&page=1"
        );
    }

    #[test]
    fn both_ends_of_a_drag_and_selected_words_have_gaps_too() {
        let at = |name: &str| Spot {
            role: "row".into(),
            name: cut(name, &[]),
            identifier: None,
            beside: vec![],
            group: None,
        };
        let acts = [
            Act::Drag {
                at: at("Q3 report.pdf"),
                to: at("Taxes"),
            },
            Act::Select {
                at: at("Letter"),
                text: cut("Taxes", &[]),
            },
        ];
        let taught = with_gaps(&acts, &v(&["Taxes"]));
        let told: Vec<String> = taught.iter().map(|a| label(a, &v(&["Travel"]))).collect();
        assert_eq!(
            told,
            [
                "Drag “Q3 report.pdf” to “Travel”",
                "Select “Travel” in “Letter”"
            ]
        );
    }

    #[test]
    fn a_control_is_found_by_name_and_never_by_guess() {
        let m = |role: &str, name: &str, beside: &str| Spot {
            role: role.into(),
            name: cut(name, &[]),
            identifier: None,
            beside: cut(beside, &[]),
            group: None,
        };
        let s = snapshot(
            "Mail",
            "Inbox",
            vec![
                el(1, "button", "Send Later"),
                el(2, "link", "Send"),
                el(3, "button", "Archive"),
                el(4, "button", "Archive"),
                el(5, "tab", "Inbox (12)"),
            ],
        );
        assert_eq!(
            locate(&m("button", "Send", ""), &[], &s),
            Spotted::One(Ref(2))
        );
        assert_eq!(locate(&m("button", "Archive", ""), &[], &s), Spotted::Many);
        assert_eq!(locate(&m("button", "Delete", ""), &[], &s), Spotted::None);
        assert_eq!(
            locate(&m("tab", "Inbox (3)", ""), &[], &s),
            Spotted::One(Ref(5))
        );
    }

    #[test]
    fn what_has_to_come_first_is_cut_out_of_the_request() {
        let clause = |w: &str| awaited(w);
        let some = |clause: &str, leads| Some((clause.to_string(), leads));
        assert_eq!(
            clause("When the upload is done, close the tab"),
            some("the upload is done", true)
        );
        assert_eq!(
            clause("ok once Tom has answered then archive it"),
            some("tom has answered", true)
        );
        assert_eq!(
            clause("close the tab as soon as the upload is done"),
            some("the upload is done", false)
        );
        assert_eq!(clause("archive the letter once you've printed it"), None);
        assert!(clause("press play when you see the menu").is_some());
        assert_eq!(clause("book a room from three until four"), None);
        assert_eq!(clause("close the tab"), None);
        assert_eq!(clause("close the tab and tell me when it is gone"), None);
    }
}
