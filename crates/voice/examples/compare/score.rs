//! Word error rate and names, after evening out ways to write the same words.

/// Pairs that sound the same and mean the same.
const SAME: &[(&str, &str)] = &[
    ("wifi", "wi fi"),
    ("dont", "do not"),
    ("cant", "can not"),
    ("cannot", "can not"),
    ("neighbors", "neighbours"),
    ("harbor", "harbour"),
    ("2", "two"),
    ("3", "three"),
    ("5", "five"),
    ("7", "seven"),
    ("8", "eight"),
    ("10", "ten"),
    ("12", "twelve"),
    ("15", "fifteen"),
    ("20", "twenty"),
    ("30", "thirty"),
    ("50", "fifty"),
    ("git hub", "github"),
    ("whats app", "whatsapp"),
    ("face time", "facetime"),
    ("da vinci", "davinci"),
    ("summarize", "summarise"),
    ("ok", "okay"),
    ("4", "four"),
];

pub fn words(text: &str) -> Vec<String> {
    let plain: String = text
        .to_lowercase()
        .replace(['\'', '\u{2019}'], "")
        .replace('%', " percent ")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut text = format!(
        " {} ",
        plain.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    for (from, to) in SAME {
        text = text.replace(&format!(" {from} "), &format!(" {to} "));
    }
    // Thinking aloud and repeating a word are no part of what was meant.
    let mut words: Vec<String> = text
        .split_whitespace()
        .filter(|w| !matches!(*w, "um" | "uh" | "uhm" | "erm" | "er" | "hmm"))
        .map(str::to_owned)
        .collect();
    words.dedup();
    words
}

/// Words that turn a request into another one when they get lost or are made up.
const SMALL: &[&str] = &[
    "not", "no", "never", "stop", "cancel", "yes", "except", "without", "only", "off", "on", "up",
    "down", "to", "too", "for", "one", "two", "three", "four", "five", "ten", "twelve", "fifteen",
    "twenty", "thirty", "fifty", "first", "second", "third", "last",
];

/// Whether each small word that matters was heard as often as it was said.
pub fn meaning_kept(said: &[String], heard: &[String]) -> bool {
    let count = |all: &[String], word: &str| all.iter().filter(|w| *w == word).count();
    SMALL
        .iter()
        .all(|word| count(said, word) == count(heard, word))
}

/// Words to insert, delete or replace to get from `heard` to `said`.
pub fn errors(said: &[String], heard: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, s) in said.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, h) in heard.iter().enumerate() {
            let replaced = diagonal + usize::from(s != h);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[heard.len()]
}

/// Spaces do not count, so "What's App" is right for WhatsApp.
pub fn has_name(heard: &str, name: &str) -> bool {
    words(heard).concat().contains(&words(name).concat())
}
