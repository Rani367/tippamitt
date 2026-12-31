//! The languages that the person speaks to Tip. Nobody picks them: they are the ones of System Settings, and what macOS does
//! not have yet it fetches quietly.

use super::{lock, mac};
use crate::{
    network::Network,
    types::{Fault, SpeechLanguage, SpeechState},
};
use objc2_foundation::{NSLocale, NSString};
use std::{
    sync::{Mutex, OnceLock},
    thread,
    time::Duration,
};
use tokio::sync::watch;
use voice::{
    AppleRecognizer, EventSink, Heard, Hearing, Languages, Recognizer, SessionConfig, VoiceError,
    VoiceSession,
};

/// More would cost time with every request.
const MOST: usize = 2;
/// Waits before a language is asked for again, such as after a time without internet. The last one repeats.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(10 * 60),
    Duration::from_secs(60 * 60),
    Duration::from_secs(6 * 60 * 60),
];
/// How often to look whether the connection is a better one.
const GLANCE: Duration = Duration::from_secs(30);

/// On their way from Apple.
static COMING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The person's languages, as `he-IL`, the first one first.
fn own() -> &'static [String] {
    static OWN: OnceLock<Vec<String>> = OnceLock::new();
    OWN.get_or_init(|| {
        NSLocale::preferredLanguages()
            .iter()
            .map(|l| l.to_string())
            .collect()
    })
}

fn primary(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or_default()
}

/// The voice of this Mac. It hears the person's first language at once, and the second as soon as macOS has told which ones
/// it knows. While the microphone is off nothing is loaded or fetched.
pub fn voice(
    events: EventSink,
    hearing: Hearing,
    network: watch::Receiver<Network>,
) -> Result<VoiceSession, VoiceError> {
    let session = VoiceSession::system(
        &mac::locale(),
        hearing.clone(),
        SessionConfig::default(),
        events,
    )?;
    let languages = session.languages();
    let looking = thread::Builder::new()
        .name("languages".into())
        .spawn(move || {
            if let Err(e) = follow(&languages, &hearing, &network) {
                tracing::debug!("the languages stay as they are: {e}");
            }
        });
    if let Err(e) = looking {
        tracing::warn!("only the first language is heard: {e}");
    }
    Ok(session)
}

/// Ends when every language is there, or when the voice session is gone.
fn follow(
    session: &Languages,
    hearing: &Hearing,
    network: &watch::Receiver<Network>,
) -> Result<(), VoiceError> {
    hearing.wait();
    let wanted = wanted()?;
    let (ready, missing): (Vec<Heard>, Vec<Heard>) =
        wanted.iter().cloned().partition(|l| l.is_ready);
    let codes = |all: &[Heard]| all.iter().map(|l| l.code.clone()).collect::<Vec<_>>();
    listen(session, codes(&ready))?;
    for language in missing {
        let mut waits = RETRIES.iter();
        let mut wait = RETRIES[RETRIES.len() - 1];
        while let Err(e) = fetch(&language.code, hearing, network) {
            wait = waits.next().copied().unwrap_or(wait);
            tracing::info!("{} is not here yet: {e}", language.code);
            thread::sleep(wait);
        }
        // Those that are still missing are left out by themselves.
        hearing.wait();
        listen(session, codes(&wanted))?;
    }
    Ok(())
}

fn listen(session: &Languages, languages: Vec<String>) -> Result<(), VoiceError> {
    // With none of them there, the first one says what is wrong.
    if languages.is_empty() {
        return Ok(());
    }
    // Loading takes a moment, and here nobody waits for it.
    if let Err(e) = AppleRecognizer::new(languages.clone()).prepare() {
        tracing::warn!("a language is not ready: {e}");
    }
    session.listen_for(languages)
}

/// Without internet it would only fail, and then nobody would try again for a long time.
fn may_fetch(network: Network) -> bool {
    network.online && !network.costly
}

/// Never at the person's expense, and not while the microphone is off.
fn fetch(
    code: &str,
    hearing: &Hearing,
    network: &watch::Receiver<Network>,
) -> Result<(), VoiceError> {
    hearing.wait();
    while !may_fetch(*network.borrow()) {
        thread::sleep(GLANCE);
        hearing.wait();
    }
    lock(&COMING).push(code.to_owned());
    let done = voice::fetch_language(code);
    lock(&COMING).retain(|c| c != code);
    done
}

/// What the voice session listens for, once it is all there.
fn wanted() -> Result<Vec<Heard>, VoiceError> {
    Ok(heard(voice::find_languages(own())?.into_iter().flatten()))
}

/// The first two of the person's languages that can be recognised, and English in place of the second if it stands anywhere
/// in the list. Two kinds of one language count once.
fn heard(found: impl Iterator<Item = Heard>) -> Vec<Heard> {
    let mut all: Vec<Heard> = Vec::new();
    for language in found {
        if !all
            .iter()
            .any(|l| primary(&l.code) == primary(&language.code))
        {
            all.push(language);
        }
    }
    if let Some(at) = all.iter().position(|l| primary(&l.code) == "en")
        && at >= MOST
    {
        all.swap(at, MOST - 1);
    }
    all.truncate(MOST);
    all
}

/// The language of a text, such as `he-IL`. `None` if it is not clear.
pub fn of(text: &str) -> Option<String> {
    voice::language_of(text, own())
}

/// The language of typed words. What could be in any of the person's languages counts as their first one, and never as the
/// one of whatever they said before.
pub fn typed(text: &str) -> String {
    of(text).unwrap_or_else(|| own().first().cloned().unwrap_or_else(|| "en".into()))
}

/// Whether Tip listens for English and nothing else. Looks at macOS the first time, which takes a moment.
pub fn hears_only_english() -> bool {
    static ONLY: OnceLock<bool> = OnceLock::new();
    if let Some(known) = ONLY.get() {
        return *known;
    }
    let Ok(all) = wanted() else {
        return false;
    };
    *ONLY.get_or_init(|| !all.is_empty() && all.iter().all(|l| primary(&l.code) == "en"))
}

/// The languages that Tip listens for, whatever else macOS could recognise.
pub fn all() -> Result<Vec<SpeechLanguage>, Fault> {
    let wanted = wanted().map_err(|e| Fault::new(e.to_string()))?;
    Ok(shown(wanted, &lock(&COMING)))
}

fn shown(wanted: Vec<Heard>, coming: &[String]) -> Vec<SpeechLanguage> {
    let list = wanted.into_iter().map(|language| SpeechLanguage {
        name: name(&language.code),
        state: if language.is_ready {
            SpeechState::Ready
        } else if coming.contains(&language.code) {
            SpeechState::Adding
        } else {
            SpeechState::Missing
        },
        code: language.code,
    });
    list.collect()
}

/// As the person calls it, or else its code.
fn name(code: &str) -> String {
    NSLocale::currentLocale()
        .localizedStringForLanguageCode(&NSString::from_str(primary(code)))
        .map_or_else(|| code.to_owned(), |n| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(codes: &[&str]) -> Vec<String> {
        let found = codes.iter().map(|c| Heard {
            code: c.to_string(),
            is_ready: true,
        });
        heard(found).into_iter().map(|l| l.code).collect()
    }

    #[test]
    fn two_languages_are_heard_and_english_is_one_of_them() {
        assert_eq!(chosen(&["en-US", "he-IL"]), ["en-US", "he-IL"]);
        assert_eq!(chosen(&["he-IL", "es-ES", "en-GB"]), ["he-IL", "en-GB"]);
        assert_eq!(chosen(&["he-IL", "es-ES", "fr-FR"]), ["he-IL", "es-ES"]);
        assert_eq!(chosen(&["en-US", "en-GB", "de-DE"]), ["en-US", "de-DE"]);
        assert_eq!(chosen(&["de-AT"]), ["de-AT"]);
        assert!(chosen(&[]).is_empty());
    }

    #[test]
    fn every_language_that_tip_understands_can_be_recognised() {
        let known = [
            "en-US", "es-ES", "fr-FR", "de-DE", "pt-BR", "it-IT", "ja-JP", "zh-CN", "ar-SA",
            "he-IL",
        ];
        let found = voice::find_languages(&known.map(String::from)).unwrap();
        assert!(found.iter().all(Option::is_some), "{found:?}");
        assert!(known.iter().all(|code| !name(code).is_empty()));
    }

    #[test]
    fn settings_names_the_languages_that_he_listens_for_and_no_others() {
        let language = |code: &str, is_ready| Heard {
            code: code.into(),
            is_ready,
        };
        let coming = ["en-GB".to_owned()];
        let states = |found: Vec<Heard>| -> Vec<(String, SpeechState)> {
            let list = shown(heard(found.into_iter()), &coming);
            list.into_iter().map(|l| (l.code, l.state)).collect()
        };
        assert_eq!(
            states(vec![
                language("he-IL", true),
                language("es-ES", true),
                language("en-GB", false),
            ]),
            [
                ("he-IL".into(), SpeechState::Ready),
                ("en-GB".into(), SpeechState::Adding)
            ],
            "Spanish is there, and he does not hear it"
        );
        let missing = states(vec![language("de-DE", false)]);
        assert_eq!(missing, [("de-DE".into(), SpeechState::Missing)]);
    }

    #[test]
    fn a_language_is_fetched_only_where_there_is_internet_that_costs_nothing() {
        let on = |online, costly| may_fetch(Network { online, costly });
        assert!(on(true, false) && may_fetch(Network::default()));
        assert!(!on(false, false) && !on(true, true) && !on(false, true));
    }
}
