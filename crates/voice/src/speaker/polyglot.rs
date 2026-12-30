//! Speaks each text with the best voice for its language: English with a downloaded one, and everything else with the Mac's.

#[cfg(feature = "phonon")]
use super::phonon::{Phonon, PhononSynthesizer};
use super::{Pcm, Synthesizer};
use crate::VoiceError;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

type Shared = Arc<Mutex<Box<dyn Synthesizer>>>;

pub(crate) struct Polyglot {
    /// Knows every language.
    mac: Shared,
    #[cfg(feature = "phonon")]
    english: Option<PhononSynthesizer>,
}

fn lock(mac: &Shared) -> MutexGuard<'_, Box<dyn Synthesizer>> {
    mac.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Polyglot {
    pub fn new(mac: Box<dyn Synthesizer>) -> Self {
        Self {
            mac: Arc::new(Mutex::new(mac)),
            #[cfg(feature = "phonon")]
            english: PhononSynthesizer::start()
                .inspect_err(|e| tracing::warn!(error = %e, "there is no better voice"))
                .ok(),
        }
    }

    /// For those who look after its files and its memory. Until it has files, the Mac speaks.
    #[cfg(feature = "phonon")]
    pub fn better(&self) -> Option<Phonon> {
        self.english.as_ref().map(PhononSynthesizer::handle)
    }
}

impl Synthesizer for Polyglot {
    /// Only the Mac's voice, which costs no memory of ours.
    fn warm_up(&mut self, language: &str) {
        lock(&self.mac).warm_up(language);
    }

    fn render(&mut self, text: &str, language: &str) -> Result<Receiver<Pcm>, VoiceError> {
        #[cfg(feature = "phonon")]
        if let Some(voice) = &mut self.english
            && voice.is_ready()
            && crate::recognizer::is_english(language)
        {
            let (mac, again, code) = (self.mac.clone(), text.to_owned(), language.to_owned());
            let otherwise = Box::new(move || lock(&mac).render(&again, &code));
            if let Some(audio) = voice.render(text, otherwise) {
                return Ok(audio);
            }
        }
        lock(&self.mac).render(text, language)
    }

    fn stop(&mut self) {
        #[cfg(feature = "phonon")]
        if let Some(voice) = &mut self.english {
            voice.stop();
        }
        lock(&self.mac).stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[derive(Clone, Default)]
    struct Mac(Arc<Mutex<Vec<String>>>);

    impl Synthesizer for Mac {
        fn warm_up(&mut self, _: &str) {}
        fn render(&mut self, text: &str, language: &str) -> Result<Receiver<Pcm>, VoiceError> {
            self.0.lock().unwrap().push(format!("{language}: {text}"));
            Ok(channel().1)
        }
        fn stop(&mut self) {
            self.0.lock().unwrap().push("stop".into());
        }
    }

    #[test]
    fn without_a_better_voice_the_mac_says_everything_in_its_language() {
        let mac = Mac::default();
        let mut voice = Polyglot::new(Box::new(mac.clone()));
        voice.render("Done.", "en-US").unwrap();
        voice.render("סיימתי.", "he-IL").unwrap();
        voice.stop();
        assert_eq!(
            *mac.0.lock().unwrap(),
            ["en-US: Done.", "he-IL: סיימתי.", "stop"]
        );
    }
}
