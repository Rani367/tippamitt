//! Everything a person reads, in their language. The English sentence is the key, so the code stays readable, English
//! needs no file, and what is missing shows in English. No I/O: the files are part of the program.

use serde::Deserialize;
use std::{
    cell::Cell,
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tongue {
    #[default]
    En,
    He,
    Es,
    Fr,
    De,
    Ja,
}

impl Tongue {
    pub const ALL: [Self; 6] = [Self::En, Self::He, Self::Es, Self::Fr, Self::De, Self::Ja];

    /// Such as `he`.
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::He => "he",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::De => "de",
            Self::Ja => "ja",
        }
    }

    /// The first of the person's languages, given as `he-IL`, that we have.
    pub fn of(languages: &[String]) -> Self {
        let one = |l: &String| Self::from_code(l);
        languages.iter().find_map(one).unwrap_or_default()
    }

    fn from_code(language: &str) -> Option<Self> {
        match language.split(['-', '_']).next()? {
            "en" => Some(Self::En),
            "he" | "iw" => Some(Self::He),
            "es" => Some(Self::Es),
            "fr" => Some(Self::Fr),
            "de" => Some(Self::De),
            "ja" => Some(Self::Ja),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    One(String),
    /// By the number called `n`: `one`, `two` and `other`.
    Counted(HashMap<String, String>),
}

type Words = HashMap<String, Entry>;

static NOW: AtomicU8 = AtomicU8::new(0);
static ALL: LazyLock<[Words; 6]> = LazyLock::new(|| {
    macro_rules! file {
        ($name:literal) => {
            // A test reads every file, so a broken one never ships. Without it there is still English.
            serde_json::from_str(include_str!(concat!("../../../assets/words/", $name))).unwrap_or_default()
        };
    }
    [
        Words::new(),
        file!("he.json"),
        file!("es.json"),
        file!("fr.json"),
        file!("de.json"),
        file!("ja.json"),
    ]
});

/// Once at the start, and when the setting changes.
pub fn set(tongue: Tongue) {
    NOW.store(tongue as u8, Ordering::Relaxed);
}

/// The language that people read now.
pub fn now() -> Tongue {
    let index = usize::from(NOW.load(Ordering::Relaxed));
    Tongue::ALL.get(index).copied().unwrap_or_default()
}

thread_local! {
    /// The language of one answer, while it is put together.
    static HERE: Cell<Option<Tongue>> = const { Cell::new(None) };
}

/// What `answer` says through [`say!`](crate::say), in the language in which somebody has asked, such as `he-IL`. Stays in
/// the language that they read if there are no words for the other one.
pub fn spoken_in(language: &str, answer: impl FnOnce() -> String) -> String {
    let has_words = |t: &Tongue| *t == Tongue::En || !ALL[*t as usize].is_empty();
    HERE.set(Tongue::from_code(language).filter(has_words));
    let answer = answer();
    HERE.set(None);
    answer
}

/// Use [`say!`](crate::say), which finds the names for you.
pub fn tr(english: &'static str, with: &[(&str, &dyn std::fmt::Display)]) -> String {
    let tongue = HERE.get().unwrap_or_else(now);
    fill(&ALL[tongue as usize], english, with)
}

fn fill(words: &Words, english: &'static str, with: &[(&str, &dyn std::fmt::Display)]) -> String {
    let value = |name: &str| {
        with.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.to_string())
    };
    let text = match words.get(english) {
        Some(Entry::One(text)) => text,
        Some(Entry::Counted(forms)) => {
            let form = match value("n").as_deref() {
                Some("1") => "one",
                Some("2") => "two",
                _ => "other",
            };
            forms
                .get(form)
                .or_else(|| forms.get("other"))
                .map_or(english, String::as_str)
        }
        None => english,
    };
    // One pass, so that a value with braces in it is left alone.
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let known = after
            .split_once('}')
            .and_then(|(name, next)| Some((value(name)?, next)));
        match known {
            Some((value, next)) => {
                out.push_str(&value);
                rest = next;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// `say!("Could not press “{name}” in {app}", name = label, app = app)`
#[macro_export]
macro_rules! say {
    ($english:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::words::tr($english, &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_needs_no_file_and_what_is_missing_stays_english() {
        assert_eq!(
            say!("Clicked “{name}” in {app}", name = "Join", app = "Zoom"),
            "Clicked “Join” in Zoom"
        );
        assert_eq!(say!("Nothing to fill"), "Nothing to fill");
        assert_eq!(
            say!("{a} and {b}", a = "{b}", b = 2),
            "{b} and 2",
            "a value is never read as a pattern"
        );
    }

    #[test]
    fn numbers_pick_their_form_and_order_is_free() {
        let words: Words = serde_json::from_str(
            r#"{"{n} steps": {"one": "ein Schritt", "other": "{n} Schritte"}, "{verb} {target}": "{target}に{verb}"}"#,
        )
        .unwrap();
        assert_eq!(fill(&words, "{n} steps", &[("n", &1)]), "ein Schritt");
        assert_eq!(fill(&words, "{n} steps", &[("n", &2)]), "2 Schritte");
        assert_eq!(
            fill(
                &words,
                "{verb} {target}",
                &[("verb", &"V"), ("target", &"T")]
            ),
            "TにV"
        );
    }

    #[test]
    fn an_answer_is_in_the_language_of_the_question_if_there_are_words() {
        let copy = || say!("Copy");
        assert_eq!(spoken_in("he-IL", copy), "העתקה");
        assert_eq!(spoken_in("en-GB", copy), "Copy");
        assert_eq!(spoken_in("pt-BR", copy), "Copy");
        assert_eq!(copy(), "Copy", "only for that one answer");
    }

    #[test]
    fn every_file_can_be_read() {
        for text in [
            include_str!("../../../assets/words/he.json"),
            include_str!("../../../assets/words/es.json"),
            include_str!("../../../assets/words/fr.json"),
            include_str!("../../../assets/words/de.json"),
            include_str!("../../../assets/words/ja.json"),
        ] {
            serde_json::from_str::<Words>(text).unwrap();
        }
    }

    #[test]
    fn the_first_language_that_we_have_wins() {
        let of = |l: &[&str]| Tongue::of(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["pt-BR", "he-IL", "en"]), Tongue::He);
        assert_eq!(of(&["pt-BR"]), Tongue::En);
    }
}
