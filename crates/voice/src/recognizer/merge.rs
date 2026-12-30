//! One text from two recognisers and the names that are likely.
//!
//! Parakeet makes fewer mistakes with ordinary words. Apple's recogniser makes better use of the names,
//! and now and then it hears a word that Parakeet lost. Where they agree, nothing is touched.

use super::sound::{likeness, sound};
use std::ops::Range;

/// Words that carry the meaning of a request, so losing one is worse than any other mistake.
const DENIALS: &[&str] = &[
    "not", "dont", "never", "no", "cannot", "cant", "wont", "doesnt", "shouldnt", "isnt", "stop",
    "cancel", "except", "without",
];
/// What people begin a request with.
const REQUESTS: &[&str] = &[
    "open",
    "close",
    "quit",
    "click",
    "press",
    "tap",
    "write",
    "type",
    "send",
    "reply",
    "call",
    "play",
    "pause",
    "show",
    "find",
    "search",
    "move",
    "copy",
    "paste",
    "delete",
    "rename",
    "create",
    "make",
    "add",
    "put",
    "take",
    "turn",
    "switch",
    "go",
    "scroll",
    "read",
    "tell",
    "ask",
    "remind",
    "book",
    "buy",
    "order",
    "print",
    "share",
    "save",
    "undo",
    "redo",
    "mute",
    "message",
    "email",
    "forward",
    "invite",
    "translate",
    "summarise",
    "summarize",
    "choose",
    "select",
    "start",
    "look",
    "check",
    "bring",
    "set",
    "drag",
    "drop",
    "is",
    "what",
    "when",
    "where",
    "who",
    "how",
    "did",
    "does",
    "stop",
    "wait",
    "leave",
    "change",
    "edit",
];
/// Sounds of somebody thinking.
const FILLERS: &[&str] = &[
    "um", "uh", "uhm", "umm", "uhh", "erm", "er", "hmm", "mm", "mhm",
];
/// Small words that people repeat while they think.
const STUTTERED: &[&str] = &[
    "the", "a", "an", "to", "from", "with", "in", "on", "of", "and", "i", "my", "for", "at", "is",
    "it", "that",
];
/// Longest name in words, as the recogniser may have cut it up.
const MOST_WORDS: usize = 5;
/// More would weaken the second reading.
const MOST_CANDIDATES: usize = 10;

/// From here on, a name may be what was meant. The sound decides.
const POSSIBLE: f32 = 0.67;
/// From here on, what the second one heard as a name counts, and more is needed for an ordinary word.
const HEARD: f32 = 0.4;
const HEARD_ORDINARY: f32 = 0.7;
/// From here on, a word that neither recogniser is sure of is the name.
const LIKELY: f32 = 0.74;
/// From here on, it is the name even if both recognisers wrote it differently.
const SURE: f32 = 0.88;

/// Words that people say all the time and that are on buttons, too. Such a name proves little.
const ORDINARY: &str = "a about account add after again all an and another any app apps are as ask at away back be been \
    before best big board bold book books both box break bring budget but button by calendar call can cancel change chat \
    check chess choose clear click clock close comments contacts contents continue copy craft create cursor date day delete desk \
    did do document documents does done dont down download downloads draft drafts drop edit email empty end every export favorites \
    feedback file files filter final find finish first five folder folders font for form format forward four free friday from \
    front full get give go good group had has have he help her here hide him his history home house how i if image images in \
    inbox info insert into is it italic items its journal just keep kind know last later launch layout left let library light \
    like line linear link list little log long look mail make map maps mark market me meeting meetings menu message messages \
    minutes miss monday month more most move much music mute my name new news next night no normal not note notes now number \
    numbers of off office ok old on once one only open or order other our out over page pages paper part paste people phone \
    photo photos picture pin place play please podcasts preview previous print project put quick quit read ready recent \
    recents record red reminders remove rename reply report reports request right run same save say schedule screen search \
    see select send sent set settings share she sheet shop short show sign signal size slack slow so some sort start status \
    step still stocks stop story style summary sunday support switch tab table tag take task team tell terminal text than \
    thank that the their them then there these they thing things think this three thursday time tips title to today tomorrow \
    too tools top trash travel tuesday turn two type under undo up update us use very video view wait want was watch \
    we weather wednesday week weekly well what when where which who why will window windows with word words work world write \
    year yes yet you your zoom";

struct Name {
    shown: String,
    plain: String,
    sound: Vec<u8>,
    ordinary: bool,
}

/// The names that are likely, most likely first.
pub(super) struct Names(Vec<Name>);

/// The names that are no ordinary words. Favouring "Save" and "Documents" would make mistakes out of "send" and
/// "document".
pub(super) fn distinctive(vocabulary: &[String]) -> Vec<String> {
    vocabulary
        .iter()
        .filter(|name| !is_ordinary(name))
        .cloned()
        .collect()
}

fn is_ordinary(name: &str) -> bool {
    let known = |w: &Word| has(REQUESTS, w) || ORDINARY.split_whitespace().any(|o| o == w.plain);
    words(name).iter().all(known)
}

impl Names {
    pub fn new(vocabulary: &[String]) -> Self {
        let names = vocabulary.iter().map(|shown| Name {
            shown: shown.trim().to_owned(),
            plain: plain(shown),
            sound: sound(shown),
            ordinary: is_ordinary(shown),
        });
        Self(names.filter(|n| n.plain.chars().count() >= 3).collect())
    }

    /// The name that these words are, however they are cut up.
    fn exact(&self, words: &[Word]) -> Option<&Name> {
        let joined: String = words.iter().map(|w| w.plain.as_str()).collect();
        let owned = |n: &&Name| {
            joined == n.plain || joined.strip_suffix('s').is_some_and(|stem| stem == n.plain)
        };
        self.0.iter().find(owned)
    }

    /// Where names stand in a text.
    fn found(&self, words: &[Word]) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let mut at = 0;
        while at < words.len() {
            let longest = (at + 1..=(at + MOST_WORDS).min(words.len()))
                .rev()
                .find(|end| self.exact(&words[at..*end]).is_some());
            if let Some(end) = longest {
                found.push(at..end);
            }
            at = longest.unwrap_or(at + 1);
        }
        found
    }

    /// The name that sounds most like these words, and how much. `None` if two are equally near.
    fn nearest(&self, words: &[Word]) -> Option<(&Name, f32)> {
        let said = sound(&text_of(words));
        let mut best: Option<(&Name, f32)> = None;
        let mut second = 0.0;
        for name in &self.0 {
            let near = likeness(&said, &name.sound);
            match best {
                Some((_, most)) if near <= most => second = f32::max(second, near),
                _ => {
                    second = best.map_or(0.0, |(_, most)| most);
                    best = Some((name, near));
                }
            }
        }
        best.filter(|(_, near)| *near > second + 0.02)
    }
}

/// One word as it was written, and only its letters.
#[derive(Clone, Debug, PartialEq)]
struct Word {
    shown: String,
    plain: String,
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn words(text: &str) -> Vec<Word> {
    text.split_whitespace()
        .map(|shown| Word {
            shown: shown.to_owned(),
            plain: plain(shown),
        })
        .filter(|w| !w.plain.is_empty())
        .collect()
}

fn text_of(words: &[Word]) -> String {
    let shown: Vec<&str> = words.iter().map(|w| w.shown.as_str()).collect();
    shown.join(" ")
}

fn has(list: &[&str], word: &Word) -> bool {
    list.contains(&word.plain.as_str())
}

/// Whether these words forbid something or make an exception.
fn denies(words: &[Word]) -> bool {
    words.iter().any(|w| has(DENIALS, w))
}

/// Punctuation at the end of a word.
fn ending(shown: &str) -> &str {
    &shown[shown.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..]
}

/// The stretches where two texts differ, as positions in both.
fn differences(a: &[Word], b: &[Word]) -> Vec<(Range<usize>, Range<usize>)> {
    const MISSING: f32 = 0.8;
    let swap = |x: &Word, y: &Word| {
        if x.plain == y.plain {
            0.0
        } else {
            1.3 - 0.8 * likeness(&sound(&x.shown), &sound(&y.shown))
        }
    };
    let wide = b.len() + 1;
    let mut cost = vec![0.0_f32; (a.len() + 1) * wide];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            let mut best = if i + j == 0 { 0.0 } else { f32::MAX };
            if i > 0 {
                best = best.min(cost[(i - 1) * wide + j] + MISSING);
            }
            if j > 0 {
                best = best.min(cost[i * wide + j - 1] + MISSING);
            }
            if i > 0 && j > 0 {
                best = best.min(cost[(i - 1) * wide + j - 1] + swap(&a[i - 1], &b[j - 1]));
            }
            cost[i * wide + j] = best;
        }
    }
    let (mut i, mut j) = (a.len(), b.len());
    let mut out: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    while i + j > 0 {
        let here = cost[i * wide + j];
        let (to_i, to_j) = if i > 0
            && j > 0
            && here == cost[(i - 1) * wide + j - 1] + swap(&a[i - 1], &b[j - 1])
        {
            (i - 1, j - 1)
        } else if i > 0 && here == cost[(i - 1) * wide + j] + MISSING {
            (i - 1, j)
        } else {
            (i, j - 1)
        };
        let same = i > to_i && j > to_j && a[to_i].plain == b[to_j].plain;
        if !same {
            match out.last_mut() {
                Some((x, y)) if x.start == i && y.start == j => (x.start, y.start) = (to_i, to_j),
                _ => out.push((to_i..i, to_j..j)),
            }
        }
        (i, j) = (to_i, to_j);
    }
    out.reverse();
    out
}

fn overlaps(spans: &[Range<usize>], region: &Range<usize>) -> bool {
    spans
        .iter()
        .any(|s| s.start < region.end && region.start < s.end)
}

/// A name that may have been said, although it was written down as something else.
pub(super) struct Candidate {
    name: String,
    near: f32,
    /// Where, in the words of the text.
    at: Range<usize>,
    before: String,
}

impl Candidate {
    /// What the second reading should know: the name, and the name after the word that comes before it. The model
    /// favours a term only once it has begun, so without that word it would hardly begin a rare name.
    pub fn terms(all: &[Self]) -> Vec<String> {
        all.iter()
            .flat_map(|c| {
                let together = (!c.before.is_empty()).then(|| format!("{} {}", c.before, c.name));
                [Some(c.name.clone()), together].into_iter().flatten()
            })
            .collect()
    }
}

/// Names that sound like something in `first` that is in doubt: the two recognisers disagree there, or it was written
/// like a name that is not known.
pub(super) fn candidates(first: &str, second: Option<&str>, names: &Names) -> Vec<Candidate> {
    let first = words(first);
    let there = names.found(&first);
    let mut found: Vec<Candidate> = Vec::new();
    let mut add = |near: f32, name: &Name, at: Range<usize>, doubted: bool| {
        let least = match (doubted, name.ordinary) {
            (true, false) => POSSIBLE,
            (true, true) => HEARD_ORDINARY,
            // Both wrote the same, so only a name that sounds just like it will do.
            (false, _) => LIKELY,
        };
        if near < least {
            return;
        }
        let before = at.start.checked_sub(1).map_or("", |b| &first[b].shown);
        let before = before
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_owned();
        let new = Candidate {
            name: name.shown.clone(),
            near,
            at,
            before,
        };
        match found.iter_mut().find(|c| c.name == new.name) {
            Some(known) if near > known.near => *known = new,
            Some(_) => {}
            None => found.push(new),
        }
    };
    let second = second.map(words).unwrap_or_default();
    let regions = if second.is_empty() {
        Vec::new()
    } else {
        differences(&first, &second)
    };
    for start in 0..first.len() {
        for end in start + 1..=(start + 3).min(first.len()) {
            let span = start..end;
            // A small word more or less says nothing about a name.
            let doubted = regions
                .iter()
                .any(|(r, other)| !other.is_empty() && r.start < span.end && span.start < r.end);
            if overlaps(&there, &span) || !(doubted || unknown_name(&first, &span)) {
                continue;
            }
            if let Some((name, near)) = names.nearest(&first[span.clone()]) {
                if name.ordinary && !doubted {
                    continue;
                }
                add(near, name, span, doubted || second.is_empty());
            }
        }
    }
    // What the other one heard as a name.
    for span in names.found(&second) {
        let region = regions
            .iter()
            .find(|(_, b)| span.start < b.end && b.start < span.end);
        if let (Some((a, _)), Some(name)) = (region, names.exact(&second[span]))
            && !a.is_empty()
            && !denies(&first[a.clone()])
        {
            add(if name.ordinary { 0.0 } else { 1.0 }, name, a.clone(), true);
        }
    }
    found.sort_by(|a, b| b.near.total_cmp(&a.near));
    found.truncate(MOST_CANDIDATES);
    found
}

/// Whether these words begin with capitals in the middle of a sentence.
fn unknown_name(all: &[Word], span: &Range<usize>) -> bool {
    let capital = |w: &Word| w.shown.starts_with(char::is_uppercase) && w.plain != "i";
    let begins = span.start == 0 || ending(&all[span.start - 1].shown).contains(['.', '?', '!']);
    !begins && all[span.clone()].iter().all(capital)
}

/// `first`, with the names that a second reading of the same sound found where they were looked for.
pub(super) fn with_names(first: &str, again: &str, candidates: &[Candidate]) -> String {
    let wanted: Vec<String> = candidates.iter().map(|c| c.name.clone()).collect();
    let places: Vec<Range<usize>> = candidates.iter().map(|c| c.at.clone()).collect();
    let names = Names::new(&wanted);
    let (first, again) = (words(first), words(again));
    let new = names.found(&again);
    // If other words changed along with it, the name was forced upon the sound.
    // And no name is worth a "not".
    build(&first, &again, |a, b| {
        new.contains(b)
            && !denies(&first[a.clone()])
            && places.iter().any(|p| p.start <= a.start && a.end <= p.end)
    })
}

/// `first` with the stretches of `second` that `better` prefers.
fn build(
    first: &[Word],
    second: &[Word],
    better: impl Fn(&Range<usize>, &Range<usize>) -> bool,
) -> String {
    let mut out: Vec<Word> = Vec::new();
    let mut at = 0;
    for (a, b) in differences(first, second) {
        out.extend_from_slice(&first[at..a.start]);
        at = a.end;
        if !better(&a, &b) {
            out.extend_from_slice(&first[a]);
            continue;
        }
        let from = out.len();
        out.extend_from_slice(&second[b]);
        // The punctuation of the first one stays.
        if let (true, Some(old), Some(new)) = (out.len() > from, first[a].last(), out.last_mut()) {
            let bare = new.shown.len() - ending(&new.shown).len();
            new.shown.truncate(bare);
            new.shown.push_str(ending(&old.shown));
        }
    }
    out.extend_from_slice(&first[at..]);
    // What was the first word no longer is, so it loses its capital, unless it is a name.
    if let (Some(old), Some(new)) = (first.first(), out.first())
        && old != new
        && let Some(moved) = out.iter_mut().skip(1).find(|w| *w == old)
        && is_ordinary(&moved.shown)
    {
        moved.shown = moved.shown.to_lowercase();
    }
    text_of(&out)
}

/// The best of both. `first` is right where nothing speaks for `second`.
pub(super) fn merge(first: &str, second: &str, names: &Names) -> String {
    let (a, b) = (words(first), words(second));
    if a.is_empty() {
        return second.trim().to_owned();
    }
    let (in_a, in_b) = (names.found(&a), names.found(&b));
    let alike = |x: &[Word], y: &[Word]| likeness(&sound(&text_of(x)), &sound(&text_of(y)));
    build(&a, &b, |ra, rb| {
        let (x, y) = (&a[ra.clone()], &b[rb.clone()]);
        if y.is_empty() || y.iter().all(|w| has(FILLERS, w)) {
            return false;
        }
        if x.is_empty() {
            // Words that only the second one heard. At the edges they are mostly real, and a "not" always counts.
            let repeated = y.iter().all(|w| {
                ra.start
                    .checked_sub(1)
                    .is_some_and(|i| a[i].plain == w.plain)
                    || a.get(ra.end).is_some_and(|n| n.plain == w.plain)
            });
            return !repeated && (denies(y) || ra.start == 0 || ra.end == a.len());
        }
        // "Nordlicht" is no "not late".
        let known = in_a.iter().filter(|n| n.start < ra.end && ra.start < n.end);
        if known
            .filter_map(|n| names.exact(&a[n.clone()]))
            .any(|name| !name.ordinary)
        {
            return false;
        }
        if denies(x) != denies(y) {
            return denies(y) && y.len() <= 2 && alike(x, y) >= 0.4;
        }
        if overlaps(&in_a, ra) {
            return false;
        }
        let name = in_b.iter().find(|n| n.start < rb.end && rb.start < n.end);
        if let Some(name) = name.and_then(|n| names.exact(&b[n.clone()])) {
            return alike(x, y) >= if name.ordinary { HEARD_ORDINARY } else { HEARD };
        }
        if let ([old], [new]) = (x, y)
            && begins_request(&a[..ra.start])
            && has(REQUESTS, old) != has(REQUESTS, new)
        {
            return has(REQUESTS, new) && alike(x, y) >= 0.5;
        }
        number_or_direction(x, y, a.get(ra.end)).unwrap_or(false)
    })
}

/// Whether the next word is where people say what they want done.
fn begins_request(before: &[Word]) -> bool {
    const LEADS: &[&str] = &[
        "and", "then", "please", "now", "can", "could", "you", "so", "ok", "okay", "just",
    ];
    before.iter().all(|w| has(LEADS, w) || has(FILLERS, w))
        || before
            .last()
            .is_some_and(|w| has(&["and", "then", "please"], w))
}

/// "to", "too" and "two" sound the same, and only the next word tells which one it is.
fn number_or_direction(x: &[Word], y: &[Word], next: Option<&Word>) -> Option<bool> {
    let ([x], [y]) = (x, y) else { return None };
    // At a pause this also tells that the person has not finished: "remind me tomorrow to".
    if x.plain == "too" && y.plain == "to" {
        return Some(true);
    }
    let number = |w: &Word| matches!(w.plain.as_str(), "two" | "2" | "four" | "4");
    let direction = |w: &Word| matches!(w.plain.as_str(), "to" | "too" | "for");
    if !(number(x) && direction(y) || direction(x) && number(y)) {
        return None;
    }
    Some(counts(next?) == number(y))
}

/// Whether a number may stand before this word.
fn counts(next: &Word) -> bool {
    const AFTER_A_NUMBER: &[&str] = &["more", "of", "people", "other", "best", "new", "star"];
    let many = next.plain.ends_with('s') && !next.plain.ends_with("ss") && next.plain.len() > 3;
    has(AFTER_A_NUMBER, next)
        || (many && !matches!(next.plain.as_str(), "this" | "thats" | "whats"))
}

/// The finishing touches, whoever heard it: names are written as they are on the screen, and thinking aloud goes.
pub(super) fn finish(text: &str, other: Option<&str>, names: &Names) -> String {
    let mut all = words(text);
    let other = other.map(words).unwrap_or_default();
    let mut at = 0;
    while at < all.len() {
        let known = (at + 1..=(at + MOST_WORDS).min(all.len()))
            .rev()
            .find_map(|end| names.exact(&all[at..end]).map(|n| (end, n)));
        let found = known.or_else(|| {
            (at + 1..=(at + 3).min(all.len()))
                .filter(|end| unknown_name(&all, &(at..*end)))
                .filter_map(|end| {
                    let span = &all[at..end];
                    let (name, near) = names.nearest(span)?;
                    let agreed = !other.is_empty()
                        && other
                            .windows(span.len())
                            .any(|w| w.iter().zip(span).all(|(x, y)| x.plain == y.plain));
                    (near >= if agreed { SURE } else { LIKELY }).then_some((end, name, near))
                })
                .max_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(end, name, _)| (end, name))
        });
        if let Some((end, name)) = found {
            let last = &all[end - 1];
            let owner = plain(&text_of(&all[at..end])) == format!("{}s", name.plain)
                && last.shown.contains(['\'', '\u{2019}']);
            // An ordinary word that happens to be on a button keeps its small letter.
            let small = end == at + 1 && all[at].plain == name.plain;
            if !small && !owner {
                let shown = format!("{}{}", name.shown, ending(&last.shown));
                let plain = name.plain.clone();
                all.splice(at..end, [Word { shown, plain }]);
            }
        }
        at += 1;
    }
    tidy(all)
}

fn tidy(all: Vec<Word>) -> String {
    let mut out: Vec<Word> = Vec::new();
    for word in all {
        let small = |w: &Word| ending(&w.shown).is_empty() || ending(&w.shown) == ",";
        if has(FILLERS, &word) {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.plain == word.plain && has(STUTTERED, &word) && small(last) => {
                *last = word;
            }
            _ => out.push(word),
        }
    }
    // People hesitate before the first word, too, and the next one then has a small letter.
    if let Some(first) = out.first_mut()
        && first.shown.chars().skip(1).all(|c| !c.is_uppercase())
    {
        let mut letters = first.shown.chars();
        if let Some(c) = letters.next() {
            first.shown = c.to_uppercase().chain(letters).collect();
        }
    }
    text_of(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Names {
        let list: Vec<String> = list.iter().map(|n| (*n).to_owned()).collect();
        Names::new(&list)
    }

    /// Without a second reading.
    fn both(careful: &str, quick: &str, list: &[&str]) -> String {
        let names = names(list);
        finish(&merge(careful, quick, &names), Some(quick), &names)
    }

    #[test]
    fn where_they_agree_nothing_is_touched() {
        let list = ["Rita", "Save", "Documents", "Noah", "Finder"];
        for text in [
            "Write a short story in this document.",
            "Don't send it.",
            "No, not that one.",
            "Find the email from Sam.",
        ] {
            assert_eq!(both(text, text, &list), text);
        }
    }

    #[test]
    fn a_word_that_turns_the_meaning_round_is_never_lost() {
        for (careful, quick, right) in [
            ("Send it yet.", "don't send it yet", "Don't send it yet."),
            (
                "Delete the first page but the second.",
                "delete the first page but not the second",
                "Delete the first page but not the second.",
            ),
            (
                "Write that I am now coming.",
                "write that I am not coming",
                "Write that I am not coming.",
            ),
            (
                "Do not reply to Olivia.",
                "do now reply to Olivia",
                "Do not reply to Olivia.",
            ),
            ("", "stop", "Stop"),
            (
                "Rename it to Project Nordlicht.",
                "rename it to project not late",
                "Rename it to Project Nordlicht.",
            ),
            (
                "Turn off Bluetooth but not Wi Fi",
                "turn off Bluetooth Wi-Fi",
                "Turn off Bluetooth but not Wi-Fi",
            ),
        ] {
            assert_eq!(
                both(careful, quick, &["Nordlicht", "Wi-Fi", "Bluetooth"]),
                right
            );
        }
        // It must sound like it, too.
        assert_eq!(
            both("Open the garage.", "open never", &[]),
            "Open the garage."
        );
    }

    #[test]
    fn words_that_only_one_of_them_heard_count_at_the_edges() {
        assert_eq!(
            both("the calendar", "open the calendar", &[]),
            "Open the calendar"
        );
        assert_eq!(both("Scroll", "scroll down", &[]), "Scroll down");
        assert_eq!(
            both("Go to the page", "go to the the page", &[]),
            "Go to the page"
        );
        assert_eq!(both("Close it", "um close it uh", &[]), "Close it");
    }

    #[test]
    fn two_is_told_from_to_by_the_word_after_it() {
        assert_eq!(
            both("Give me to more minutes", "give me two more minutes", &[]),
            "Give me two more minutes"
        );
        assert_eq!(
            both("Move two the top.", "move to the top", &[]),
            "Move to the top."
        );
        assert_eq!(
            both("Remind me too call", "remind me to call", &[]),
            "Remind me to call"
        );
        assert_eq!(
            both("Send two files to Tom", "send to files to Tom", &[]),
            "Send two files to Tom"
        );
    }

    #[test]
    fn a_to_at_a_pause_stays_open() {
        let said = both("Remind me tomorrow too.", "remind me tomorrow to", &[]);
        assert_eq!(said, "Remind me tomorrow to.");
    }

    #[test]
    fn a_request_begins_with_something_to_do() {
        assert_eq!(
            both("Quick Brave Browser", "quit Brave Browser", &[]),
            "Quit Brave Browser"
        );
        assert_eq!(
            both("Write back that it works", "right back that it works", &[]),
            "Write back that it works"
        );
        assert_eq!(
            both("Open Notes and past it", "open notes and paste it", &[]),
            "Open Notes and paste it"
        );
    }

    #[test]
    fn a_name_counts_if_it_sounds_like_what_was_heard() {
        let list = ["WhatsApp", "GitHub", "Notes", "Xiomara", "Save"];
        for (careful, quick, right) in [
            (
                "Open the last chat in Hearts app.",
                "open the last chat in WhatsApp",
                "Open the last chat in WhatsApp.",
            ),
            (
                "Open Safari, nose and Keynote",
                "open Safari notes and Keynote",
                "Open Safari, notes and Keynote",
            ),
            (
                "Show the requests in get hub",
                "show the requests in GitHub",
                "Show the requests in GitHub",
            ),
            (
                "Share the file with Ziamara.",
                "share the file with Zara",
                "Share the file with Xiomara.",
            ),
            ("Don't send it", "don't Save it", "Don't send it"),
        ] {
            assert_eq!(both(careful, quick, &list), right);
        }
    }

    #[test]
    fn a_name_that_is_not_on_the_screen_stays_as_it_was_heard() {
        let list = ["Dan", "Marco", "Anna"];
        for text in ["Reply to Dana.", "Call Marcus on FaceTime.", "Ask Hannah."] {
            assert_eq!(both(text, text, &list), text);
        }
    }

    #[test]
    fn names_are_looked_for_only_where_there_is_doubt() {
        let list = names(&["Finder", "Ghostty", "Rita", "Telegram"]);
        let terms = |a: &str, b: &str| Candidate::terms(&candidates(a, Some(b), &list));
        assert_eq!(
            terms("Switch to Gosti now", "switch to ghosts now"),
            ["Ghostty", "to Ghostty"]
        );
        for (a, b) in [
            ("Write a story", "write a story"),
            ("Find the email from Sam", "find email from Sam"),
            ("Switch to Ghostty", "switch to Ghostty"),
        ] {
            assert!(terms(a, b).is_empty(), "{a}: {:?}", terms(a, b));
        }
    }

    #[test]
    fn the_second_reading_may_change_nothing_but_the_name() {
        let list = names(&["Ghostty", "Telegram"]);
        let first = "Switch to Gosti and find email";
        let wanted = candidates(first, Some("switch to ghosts and find email"), &list);
        let again = |text| with_names(first, text, &wanted);
        assert_eq!(
            again("Switch to Ghostty and find email"),
            "Switch to Ghostty and find email"
        );
        assert_eq!(again("Switching Ghostty and find email"), first);
        assert_eq!(again("Switch to Gosti and find Telegram"), first);

        let first = "Turn off Bluetooth but not Wi Fi";
        let list = names(&["Bluetooth", "Wi-Fi"]);
        let wanted = candidates(first, Some("turn off Bluetooth Wi-Fi"), &list);
        let again = with_names(first, "Turn off Bluetooth Wi-Fi", &wanted);
        assert!(again.contains("but not"), "{again}");
    }

    #[test]
    fn thinking_aloud_is_left_out() {
        let none = names(&[]);
        let tidy = |text| finish(text, None, &none);
        assert_eq!(tidy("um, open the, the calendar"), "Open the calendar");
        assert_eq!(tidy("Can you, uh, find it"), "Can you, find it");
        assert_eq!(tidy("Hmm."), "");
        assert_eq!(tidy("Send two two-page files"), "Send two two-page files");
    }
}
