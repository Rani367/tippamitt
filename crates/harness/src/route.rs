//! What a request is, decided in one place and in one order. Used for the final words, for an answer that is begun early
//! and for commands that start while the person still speaks, so that these three never disagree.
//!
//! "Stop", "wait" and "go on" come before this, see [`crate::fastpath::control`].

use crate::fastpath::{self, Match, plain};
use crate::lesson::{Wish, wish};
use crate::memory::{Heard, heard};
use crate::myself::{self, Asked};
use crate::routine::{called, timed};
use contract::{AppInfo, keep::Routine};

/// What has to be known to tell.
pub(crate) struct Known<'a> {
    /// The apps, followed by the same ones under the names they have in the person's other languages.
    pub apps: &'a [AppInfo],
    pub search_url: &'a str,
    /// The language of the request, or all of the person's for typed words. Such as `he-IL`.
    pub languages: &'a [String],
    pub routines: &'a [Routine],
    /// An offer to remember something is on screen.
    pub has_offer: bool,
    /// The last request ended in a routine, which can still be given a name.
    pub has_just_learnt: bool,
}

/// What goes into the gaps of a routine. `None` was left out.
pub(crate) type Values = Vec<Option<String>>;

#[derive(Debug)]
pub(crate) enum Route<'a> {
    /// About memory and routines themselves.
    Shelf(Heard),
    /// A routine and the words that say when.
    Timed(&'a Routine, Values, String),
    Routine(&'a Routine, Values),
    /// The person wants to do it with their own hands.
    Lesson,
    /// "Tell me when the download is done".
    Download,
    /// Only about Tip himself, such as "who are you".
    Myself(Asked),
    Quick(Match),
    Model,
}

const DOWNLOAD: &[&str] = &[
    "tell me when the download is done",
    "tell me when the download is finished",
    "tell me when the download finishes",
    "tell me when it has downloaded",
    "let me know when the download is done",
    "let me know when the download is finished",
    "let me know when the download finishes",
    "say when the download is done",
    "sag mir wenn der download fertig ist",
    "sag bescheid wenn der download fertig ist",
];

pub(crate) fn route<'a>(words: &str, known: &Known<'a>) -> Route<'a> {
    match heard(words) {
        // The same words without an offer or a new routine are an ordinary request, such as "call it a day".
        Some(Heard::KeepOffer) if !known.has_offer => {}
        Some(Heard::Name { .. }) if !known.has_just_learnt => {}
        Some(heard) => return Route::Shelf(heard),
        None => {}
    }
    // "Forget the weekly report" is about a routine only if there is one.
    if let Some(what) = after_forget(words)
        && called(what, known.routines).is_some()
    {
        return Route::Shelf(Heard::Forget { what: what.into() });
    }
    if let Some((routine, values, when)) = timed(words, known.routines) {
        return Route::Timed(routine, values, when);
    }
    if let Some((routine, values)) = called(words, known.routines) {
        return Route::Routine(routine, values);
    }
    // Before the quick commands, or "zeig mir, wie ich drucke" would look for an app called "wie ich drucke".
    if wish(words, false) == Some(Wish::Show) {
        return Route::Lesson;
    }
    let bare = plain(words);
    let bare = bare.strip_prefix("please ").unwrap_or(&bare);
    if DOWNLOAD.contains(&bare.strip_suffix(" please").unwrap_or(bare)) || is_about_a_download(bare)
    {
        return Route::Download;
    }
    // Whole questions in ten languages, whichever one they are in. No command and no name of an app is among them.
    if let Some(asked) = myself::read(words) {
        return Route::Myself(asked);
    }
    match fastpath::parse_in(words, known.apps, known.search_url, known.languages) {
        Some(quick) => Route::Quick(quick),
        None => Route::Model,
    }
}

/// The same said more freely, as in "give me a shout once that download is through", if nothing else is to be done.
fn is_about_a_download(bare: &str) -> bool {
    const LONGEST: usize = 20;
    const WHEN: &str = "when once soon";
    const DOWNLOAD: &str = "download downloads downloaded downloading";
    const DONE: &str = "done finished finishes through complete completed ready over";
    /// Something else than being told.
    const DOES: &str = "and then but not no or open install move put delete play send show copy rename start run unzip click \
close stop pause cancel attach upload share what which who where why how did";
    let words: Vec<&str> = bare.split(' ').collect();
    let has = |list: &str| {
        words
            .iter()
            .any(|w| list.split_whitespace().any(|l| l == *w))
    };
    words.len() <= LONGEST && has(WHEN) && has(DOWNLOAD) && has(DONE) && !has(DOES)
}

/// The name of a language in English, for the model. `None` for English, and for those that nothing is known of.
pub(crate) fn english_name(code: &str) -> Option<&'static str> {
    Some(match code.split(['-', '_']).next()? {
        "he" | "iw" => "Hebrew",
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        "ja" => "Japanese",
        "zh" | "yue" => "Chinese",
        "ko" => "Korean",
        "ar" => "Arabic",
        "ru" => "Russian",
        _ => return None,
    })
}

fn after_forget(words: &str) -> Option<&str> {
    const FORGET: &[&str] = &[
        "forget ",
        "vergiss ",
        "olvida ",
        "oublie ",
        "dimentica ",
        "esquece ",
    ];
    let words = words.trim();
    let is_it = |f: &&&str| {
        words
            .get(..f.len())
            .is_some_and(|w| w.eq_ignore_ascii_case(f))
    };
    FORGET.iter().find(is_it).map(|f| &words[f.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastpath::control;
    use crate::routine::cut;

    fn app(name: &str) -> AppInfo {
        AppInfo {
            bundle_id: name.into(),
            name: name.into(),
            pid: 0,
        }
    }

    fn name_of(words: &str, languages: &[&str], after: bool) -> &'static str {
        let apps = ["Notes", "Safari", "Notizen", "פתקים"].map(app);
        let languages: Vec<String> = languages.iter().map(|l| l.to_string()).collect();
        let report = Routine {
            id: "k1".into(),
            name: "Weekly report".into(),
            say: cut("send the weekly report to Sam", &["Sam".into()]),
            gaps: vec!["Sam".into()],
            acts: vec![],
            proofs: vec![],
            done: vec![],
            by_hand: false,
            made: String::new(),
            stumbled: None,
            schedule: None,
            last: None,
        };
        let known = Known {
            apps: &apps,
            search_url: "https://search.test/?q={}",
            languages: &languages,
            routines: &[report],
            has_offer: after,
            has_just_learnt: after,
        };
        if control(words).is_some() {
            return "control";
        }
        match route(words, &known) {
            Route::Shelf(Heard::Keep { .. }) => "keep",
            Route::Shelf(Heard::KeepOffer) => "take the offer",
            Route::Shelf(Heard::KeepRoutine { .. }) => "learn",
            Route::Shelf(Heard::Watch { .. }) => "watch them",
            Route::Shelf(Heard::Name { .. }) => "name",
            Route::Shelf(Heard::Forget { .. } | Heard::ForgetAll) => "forget",
            Route::Timed(..) => "timed",
            Route::Routine(..) => "routine",
            Route::Lesson => "lesson",
            Route::Download => "download",
            Route::Myself(_) => "himself",
            Route::Quick(_) => "quick",
            Route::Model => "model",
        }
    }

    #[test]
    fn every_kind_of_request_goes_one_way() {
        for (words, wanted) in [
            ("open Notes", "quick"),
            ("show me Notes", "quick"),
            ("show me how to print this", "lesson"),
            ("let me show you", "watch them"),
            ("watch me do this", "watch them"),
            ("tell me when the download is done", "download"),
            ("let me know when the downloads are through", "download"),
            (
                "ping me as soon as my download is ready, please",
                "download",
            ),
            ("what did I download when I was done with school", "model"),
            ("tell me when the download is done and open it", "model"),
            ("tell me when Dana answers", "model"),
            ("click Join when it appears", "model"),
            ("remember that Sam means Sam Okafor", "keep"),
            ("remember how you did that", "learn"),
            ("remember to buy milk", "model"),
            ("send the weekly report to Dana", "routine"),
            ("every Friday at 4 send the weekly report to Sam", "timed"),
            (
                "send the weekly report to Sam when the export is done",
                "model",
            ),
            ("show me how to send the weekly report to Sam", "lesson"),
            ("forget the weekly report", "forget"),
            ("forget the milk", "model"),
            ("forget about the weekly report", "forget"),
            ("where is the export button", "model"),
            ("stop", "control"),
            ("wait", "control"),
            ("wait until the export is done", "model"),
            ("who are you", "himself"),
            ("what can you do", "himself"),
            ("who are you, write that in the note", "model"),
            ("show me who made this", "model"),
            ("How do you do?", "model"),
            ("how do you say good night in French", "model"),
            ("how do you do that", "lesson"),
            ("how do you do a mail merge", "lesson"),
            ("how do you print this", "lesson"),
        ] {
            assert_eq!(name_of(words, &["en-US"], false), wanted, "{words}");
        }
    }

    #[test]
    fn a_name_and_a_yes_need_something_that_they_are_about() {
        for (words, wanted) in [
            ("call it Friday mail", "name"),
            ("remember that", "take the offer"),
        ] {
            assert_eq!(name_of(words, &[], true), wanted, "{words}");
            assert_eq!(name_of(words, &[], false), "model", "{words}");
        }
    }

    #[test]
    fn it_is_the_same_in_other_languages() {
        for (words, language, wanted) in [
            ("Zeig mir Notizen", "de-DE", "quick"),
            ("Zeig mir, wie ich das drucke", "de-DE", "lesson"),
            ("Montre-moi comment imprimer", "fr-FR", "lesson"),
            ("Muéstrame cómo crear una carpeta", "es-ES", "lesson"),
            ("Mostrami come si stampa", "it-IT", "lesson"),
            ("Wie geht es dir?", "de-DE", "model"),
            ("Wie geht das?", "de-DE", "lesson"),
            ("Wie geht man auf Vollbild?", "de-DE", "lesson"),
            ("Schau mir zu", "de-DE", "watch them"),
            ("Merk dir, dass Mama Ruth Okafor heißt", "de-DE", "keep"),
            ("תפתח את פתקים", "he-IL", "quick"),
            ("מי אתה", "he-IL", "himself"),
            ("Wer bist du?", "en-US", "himself"),
            ("לא", "he-IL", "model"),
        ] {
            assert_eq!(name_of(words, &[language], false), wanted, "{words}");
        }
    }
}
