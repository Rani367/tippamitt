//! A recogniser with a second one behind it, so that a failure costs time but no words.
//!
//! The second one is also asked when the first heard nothing at all. Models lose a short word in a
//! noisy room now and then, and that word may be "stop".

use super::{Recognizer, Update, Utterance};
use crate::VoiceError;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Longest wait for the first recogniser's final text. It normally needs a tenth of a second. The
/// rest of [`FINAL_LIMIT`](crate::FINAL_LIMIT) is for the second one.
const PATIENCE: Duration = Duration::from_millis(1_500);
/// After this many failures in a row, the first recogniser is not asked again.
const MISSES: u32 = 2;

type Shared = Arc<Mutex<Box<dyn Recognizer>>>;

pub(crate) struct Backed {
    first: Box<dyn Recognizer>,
    second: Shared,
    misses: Arc<AtomicU32>,
    /// What the first one understands. The second one tells it by itself.
    language: Option<String>,
}

impl Backed {
    pub fn new(
        first: Box<dyn Recognizer>,
        second: Box<dyn Recognizer>,
        language: Option<String>,
    ) -> Self {
        Self {
            language,
            first,
            second: Arc::new(Mutex::new(second)),
            misses: Arc::default(),
        }
    }
}

fn begin(second: &Shared, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
    let mut second = second.lock().unwrap_or_else(PoisonError::into_inner);
    second.begin(vocabulary)
}

impl Recognizer for Backed {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        self.first.prepare()?;
        let mut second = self.second.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(e) = second.prepare() {
            tracing::warn!(error = %e, "there is no second speech recogniser");
        }
        Ok(())
    }

    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        if self.misses.load(Ordering::Relaxed) >= MISSES {
            return begin(&self.second, vocabulary);
        }
        match self.first.begin(vocabulary) {
            Ok(utterance) => Ok(Box::new(BackedUtterance {
                current: utterance,
                language: self.language.clone(),
                second: Some(self.second.clone()),
                misses: self.misses.clone(),
                vocabulary: vocabulary.to_vec(),
                audio: Vec::new(),
                paused: false,
                finished: None,
            })),
            Err(e) => {
                tracing::warn!(error = %e, "the second speech recogniser takes over");
                self.misses.fetch_add(1, Ordering::Relaxed);
                begin(&self.second, vocabulary)
            }
        }
    }
}

struct BackedUtterance {
    current: Box<dyn Utterance>,
    /// Until it was reported.
    language: Option<String>,
    /// `None` once it has taken over.
    second: Option<Shared>,
    misses: Arc<AtomicU32>,
    vocabulary: Vec<String>,
    /// Everything said so far, for as long as it may have to be said again.
    audio: Vec<f32>,
    paused: bool,
    finished: Option<Instant>,
}

impl BackedUtterance {
    fn fail(&mut self, second: &Shared, why: VoiceError) -> Option<Update> {
        tracing::warn!(error = %why, "the second speech recogniser takes over");
        self.misses.fetch_add(1, Ordering::Relaxed);
        self.switch(second, Update::Failed(why))
    }

    /// Hands everything to the second recogniser. If it does not start, `otherwise` stands.
    fn switch(&mut self, second: &Shared, otherwise: Update) -> Option<Update> {
        self.current = match begin(second, &self.vocabulary) {
            Ok(utterance) => utterance,
            Err(e) => {
                tracing::warn!(error = %e, "the second speech recogniser does not start");
                return Some(otherwise);
            }
        };
        self.current.feed(&std::mem::take(&mut self.audio));
        if self.finished.is_some() {
            self.current.finish();
        } else if self.paused {
            self.current.paused();
        }
        self.current.poll()
    }
}

impl Utterance for BackedUtterance {
    fn feed(&mut self, samples: &[f32]) {
        if self.second.is_some() {
            self.audio.extend_from_slice(samples);
        }
        self.current.feed(samples);
    }

    fn paused(&mut self) {
        self.paused = true;
        self.current.paused();
    }

    fn resumed(&mut self) {
        self.paused = false;
        self.current.resumed();
    }

    fn answers_pauses(&self) -> bool {
        self.current.answers_pauses()
    }

    fn finish(&mut self) {
        self.finished = Some(Instant::now());
        self.current.finish();
    }

    fn poll(&mut self) -> Option<Update> {
        if let Some(language) = self.language.take() {
            return Some(Update::Language(language));
        }
        let update = self.current.poll();
        let Some(second) = self.second.take() else {
            return update;
        };
        let late = self.finished.is_some_and(|at| at.elapsed() >= PATIENCE);
        match update {
            Some(Update::Done(text)) => {
                self.misses.store(0, Ordering::Relaxed);
                if text.is_empty() && !self.audio.is_empty() {
                    self.switch(&second, Update::Done(text))
                } else {
                    Some(Update::Done(text))
                }
            }
            Some(Update::Failed(e)) => self.fail(&second, e),
            _ if late => {
                let late = VoiceError::Recognition("it took too long".into());
                self.fail(&second, late)
            }
            update => {
                self.second = Some(second);
                update
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Transcript;
    use std::sync::atomic::AtomicUsize;

    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        Fine,
        FailsMidway,
        NeverAnswers,
        DoesNotStart,
        HearsNothing,
    }

    /// Repeats how many samples it heard.
    struct Counter {
        name: &'static str,
        mood: Mood,
        begun: Arc<AtomicUsize>,
    }

    struct Counting {
        name: &'static str,
        mood: Mood,
        heard: usize,
        finished: bool,
    }

    impl Recognizer for Counter {
        fn prepare(&mut self) -> Result<(), VoiceError> {
            Ok(())
        }
        fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
            assert_eq!(vocabulary, ["Priya"]);
            self.begun.fetch_add(1, Ordering::Relaxed);
            if self.mood == Mood::DoesNotStart {
                return Err(VoiceError::Recognition(self.name.into()));
            }
            Ok(Box::new(Counting {
                name: self.name,
                mood: self.mood,
                heard: 0,
                finished: false,
            }))
        }
    }

    impl Utterance for Counting {
        fn feed(&mut self, samples: &[f32]) {
            assert!(!self.finished);
            self.heard += samples.len();
        }
        fn finish(&mut self) {
            self.finished = true;
        }
        fn poll(&mut self) -> Option<Update> {
            let text = format!("{} {}", self.name, self.heard);
            match self.mood {
                Mood::FailsMidway if self.heard > 100 => {
                    Some(Update::Failed(VoiceError::Recognition(self.name.into())))
                }
                Mood::NeverAnswers => None,
                Mood::HearsNothing if self.finished => Some(Update::Done(String::new())),
                _ if self.finished => Some(Update::Done(text)),
                _ => Some(Update::Heard(Transcript {
                    committed: text,
                    tentative: String::new(),
                })),
            }
        }
    }

    fn pair(first: Mood, second: Mood) -> (Backed, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let (a, b) = (Arc::<AtomicUsize>::default(), Arc::default());
        let make = |name, mood, begun: &Arc<AtomicUsize>| {
            Box::new(Counter {
                name,
                mood,
                begun: begun.clone(),
            })
        };
        let backed = Backed::new(make("first", first, &a), make("second", second, &b), None);
        (backed, a, b)
    }

    fn end(utterance: &mut dyn Utterance) -> Update {
        let started = Instant::now();
        loop {
            match utterance.poll() {
                Some(end @ (Update::Done(_) | Update::Failed(_))) => return end,
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
            assert!(started.elapsed() < Duration::from_secs(5));
        }
    }

    fn say(backed: &mut Backed) -> Update {
        let mut utterance = backed.begin(&["Priya".into()]).unwrap();
        for _ in 0..3 {
            utterance.feed(&[0.0; 80]);
            let _ = utterance.poll();
        }
        utterance.finish();
        end(utterance.as_mut())
    }

    #[test]
    fn a_failure_in_the_middle_loses_no_words() {
        let (mut backed, first, second) = pair(Mood::FailsMidway, Mood::Fine);
        for _ in 0..4 {
            assert_eq!(say(&mut backed), Update::Done("second 240".into()));
        }
        assert_eq!(second.load(Ordering::Relaxed), 4);
        assert_eq!(
            first.load(Ordering::Relaxed),
            MISSES as usize,
            "it must not be asked for ever"
        );
    }

    #[test]
    fn the_language_comes_before_the_words() {
        let (mut backed, ..) = pair(Mood::Fine, Mood::Fine);
        backed.language = Some("en-GB".into());
        let mut utterance = backed.begin(&["Priya".into()]).unwrap();
        assert_eq!(utterance.poll(), Some(Update::Language("en-GB".into())));
        assert!(matches!(utterance.poll(), Some(Update::Heard(_))));
    }

    #[test]
    fn one_that_never_answers_is_replaced_in_time() {
        let (mut backed, ..) = pair(Mood::NeverAnswers, Mood::Fine);
        let started = Instant::now();
        assert_eq!(say(&mut backed), Update::Done("second 240".into()));
        assert!(started.elapsed() < crate::FINAL_LIMIT / 2);
    }

    #[test]
    fn one_that_does_not_start_is_skipped() {
        let (mut backed, ..) = pair(Mood::DoesNotStart, Mood::Fine);
        assert_eq!(say(&mut backed), Update::Done("second 240".into()));
    }

    #[test]
    fn the_second_one_stays_out_of_it_while_all_is_well() {
        let (mut backed, first, second) = pair(Mood::Fine, Mood::Fine);
        for _ in 0..4 {
            assert_eq!(say(&mut backed), Update::Done("first 240".into()));
        }
        assert_eq!(
            (
                first.load(Ordering::Relaxed),
                second.load(Ordering::Relaxed)
            ),
            (4, 0)
        );
    }

    #[test]
    fn silence_from_the_first_one_is_checked() {
        let (mut backed, first, second) = pair(Mood::HearsNothing, Mood::Fine);
        for _ in 0..4 {
            assert_eq!(say(&mut backed), Update::Done("second 240".into()));
        }
        let begun = (
            first.load(Ordering::Relaxed),
            second.load(Ordering::Relaxed),
        );
        assert_eq!(begun, (4, 4), "hearing nothing is no failure");
        let (mut backed, ..) = pair(Mood::HearsNothing, Mood::HearsNothing);
        assert_eq!(say(&mut backed), Update::Done(String::new()));
        let (mut backed, ..) = pair(Mood::HearsNothing, Mood::DoesNotStart);
        assert_eq!(say(&mut backed), Update::Done(String::new()));
    }

    #[test]
    fn if_both_fail_the_first_reason_is_told() {
        let (mut backed, ..) = pair(Mood::FailsMidway, Mood::DoesNotStart);
        assert_eq!(
            say(&mut backed),
            Update::Failed(VoiceError::Recognition("first".into()))
        );
    }
}
