//! Which languages this Mac can hear, and which one a text is in.

use super::apple::within;
use super::c_string;
use crate::VoiceError;
use std::ffi::{CStr, c_char, c_void};
use std::time::Duration;

type Found = unsafe extern "C" fn(*mut c_void, i32, i32, *const u8, isize);

unsafe extern "C" {
    fn sky_asr_languages(languages: *const c_char, context: *mut c_void, found: Found);
    fn sky_asr_install(language: *const c_char) -> i32;
    fn sky_language_of(
        text: *const c_char,
        languages: *const c_char,
        likely: *const c_char,
        code: *mut c_char,
        capacity: isize,
    ) -> f32;
}

/// Looking takes a tenth of a second. Beyond this the system service hangs.
const LOOK_LIMIT: Duration = Duration::from_secs(30);
/// Some hundred megabytes on a slow line.
const FETCH_LIMIT: Duration = Duration::from_secs(3 * 60 * 60);

/// A language that macOS can recognise on this Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    /// As macOS has it: `en-US` for `en-IL`.
    pub code: String,
    /// Installed. Otherwise [`fetch_language`] brings it.
    pub is_ready: bool,
}

/// Looks up each language, given as `he-IL`. `None` for one that cannot be recognised. Blocks, loads nothing and asks for
/// nothing.
pub fn find_languages(wanted: &[String]) -> Result<Vec<Option<Heard>>, VoiceError> {
    let (list, count) = (c_string(&wanted.join("\n")), wanted.len());
    if count == 0 {
        return Ok(Vec::new());
    }
    within(LOOK_LIMIT, move || {
        let mut all: Vec<Option<Heard>> = vec![None; count];
        // SAFETY: both pointers outlive the call, and `found` runs only during it.
        unsafe { sky_asr_languages(list.as_ptr(), (&raw mut all).cast(), found) };
        all
    })
}

/// SAFETY: called by Swift during `sky_asr_languages`, with the list from `find_languages` and `length` readable bytes.
unsafe extern "C" fn found(
    context: *mut c_void,
    index: i32,
    readiness: i32,
    code: *const u8,
    length: isize,
) {
    // SAFETY: nobody else uses the list during the call.
    let all = unsafe { &mut *context.cast::<Vec<Option<Heard>>>() };
    // SAFETY: Swift passes a pointer that is never null, with its exact length.
    let code = unsafe { std::slice::from_raw_parts(code, length.max(0) as usize) };
    // Matches `Readiness` in swift/Recognizer.swift. The last one is a yes that waits for a permission.
    let is_ready = match readiness {
        0 | 3 => true,
        1 => false,
        _ => return,
    };
    let place = usize::try_from(index).ok().and_then(|i| all.get_mut(i));
    if let Some(place) = place {
        *place = Some(Heard {
            code: String::from_utf8_lossy(code).into_owned(),
            is_ready,
        });
    }
}

/// Lets macOS fetch a language from Apple, and waits for it, which can take many minutes. Shows nothing and asks nothing.
pub fn fetch_language(code: &str) -> Result<(), VoiceError> {
    let language = c_string(code);
    // SAFETY: the closure owns the string, which outlives this blocking call.
    let answer = within(FETCH_LIMIT, move || unsafe {
        sky_asr_install(language.as_ptr())
    })?;
    match answer {
        0 => Ok(()),
        2 => Err(VoiceError::UnsupportedLanguage(code.into())),
        3 => Err(VoiceError::SpeechAccess),
        _ => Err(VoiceError::MissingLanguage(code.into())),
    }
}

/// Every language that Tip understands, as Apple calls it.
const KNOWN: &str = "en\nes\nfr\nde\npt\nit\nja\nzh-Hans\nzh-Hant\nar\nhe";
/// How sure it has to be, for one of the person's own languages and for any other.
const SURE: f32 = 0.6;
const SURE_OF_ANOTHER: f32 = 0.95;
/// A word or two in a language that is not the person's own is more often a name.
const LETTERS_OF_ANOTHER: usize = 12;

/// The language of typed words. `own` are the person's languages, such as `he-IL`, and the answer is one of them as it is
/// given there, or a plain code such as `fr`. `None` if it is not clear.
pub fn language_of(text: &str, own: &[String]) -> Option<String> {
    let short = |l: &str| l.split(['-', '_']).next().unwrap_or_default().to_owned();
    let mine: Vec<String> = own.iter().map(|l| short(l)).collect();
    let likely: Vec<&str> = KNOWN.lines().filter(|k| mine.contains(&short(k))).collect();
    let mut code = [0; 16];
    let (text_c, known, likely) = (
        c_string(text),
        c_string(KNOWN),
        c_string(&likely.join("\n")),
    );
    // SAFETY: the strings outlive the call, and `code` has the room it says.
    let sure = unsafe {
        sky_language_of(
            text_c.as_ptr(),
            known.as_ptr(),
            likely.as_ptr(),
            code.as_mut_ptr(),
            code.len() as isize,
        )
    };
    // SAFETY: Swift ends what it writes with a zero, and the array began as zeros.
    let found = short(&unsafe { CStr::from_ptr(code.as_ptr()) }.to_string_lossy());
    if found.is_empty() {
        return None;
    }
    if let Some(at) = mine.iter().position(|l| *l == found) {
        return (sure >= SURE).then(|| own[at].clone());
    }
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    (sure >= SURE_OF_ANOTHER && letters >= LETTERS_OF_ANOTHER).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(languages: &[&str]) -> Vec<String> {
        languages.iter().map(|l| l.to_string()).collect()
    }

    #[test]
    fn typed_words_are_in_one_of_the_persons_languages() {
        let mine = own(&["en-IL", "he-IL"]);
        for (text, language) in [
            ("open Safari and look for flights to Paris", "en-IL"),
            ("reply to Dana that Thursday works", "en-IL"),
            ("open notes", "en-IL"),
            ("תפתח את הפתקים", "he-IL"),
            ("תזיז את התספורת ליום שישי בשלוש", "he-IL"),
            ("תפתח את Safari ותחפש טיסות לפריז", "he-IL"),
        ] {
            assert_eq!(
                language_of(text, &mine).as_deref(),
                Some(language),
                "{text}"
            );
        }
        for text in ["", "12:30", "Safari", "Mail Dana", "🎉"] {
            let found = language_of(text, &mine);
            assert!(
                found.as_deref().is_none_or(|l| l == "en-IL"),
                "{text}: {found:?}"
            );
        }
    }

    #[test]
    fn other_languages_need_more_than_a_word() {
        let mine = own(&["en-US"]);
        for (text, language) in [
            ("Contéstale a Dana que el jueves me va bien", "es"),
            ("Schreib Dana eine Mail, dass ich später komme", "de"),
            (
                "Mets deux bouilloires dans le panier, sans rien acheter",
                "fr",
            ),
            ("ダナに遅れるとメールを書いて、でもまだ送らないで", "ja"),
        ] {
            assert_eq!(
                language_of(text, &mine).as_deref(),
                Some(language),
                "{text}"
            );
        }
        for text in ["Notizen", "agenda", "le mail", "pizza da Gino"] {
            let found = language_of(text, &mine);
            assert!(
                found.as_deref().is_none_or(|l| l == "en-US"),
                "{text}: {found:?}"
            );
        }
    }

    #[test]
    fn this_mac_hears_english_and_says_what_it_does_not_know() {
        let found = find_languages(&own(&["en-IL", "he-IL", "tlh"])).unwrap();
        assert_eq!(found.len(), 3);
        assert!(found[0].as_ref().is_some_and(|h| h.code.starts_with("en")));
        assert_eq!(found[2], None);
        assert_eq!(find_languages(&[]), Ok(vec![]));
    }
}
