//! Two recognisers that listen at the same time.
//!
//! The quick one writes along while somebody speaks. The careful one, if there is one, reads what was said at every
//! pause and at the end, and [`merge`] makes one text of both. If one of them fails, the other one is there already,
//! so a failure costs no words.
//!
//! Names that neither of them wrote but that sound like something they did are looked for in a second reading, which
//! knows only those names. That takes a tenth of a second, and only when there is a reason.

use super::merge::{Candidate, Names, candidates, distinctive, finish, merge, with_names};
use super::{AppleRecognizer, Recognizer, Transcript, Update, Utterance, is_english};
use crate::VoiceError;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Longest wait for the careful one's final text. It normally needs a tenth of a second. The rest of
/// [`FINAL_LIMIT`](crate::FINAL_LIMIT) is for the quick one.
const PATIENCE: Duration = Duration::from_millis(2_000);
/// The same after it was late, until it is on time again. The graphics chip may be busy with the model that thinks.
const SHORT_PATIENCE: Duration = Duration::from_millis(800);
/// Longest wait for the quick one after the careful one is done.
const GRACE: Duration = Duration::from_millis(800);
/// The same if the careful one heard nothing. The word it lost may be "stop".
const GRACE_FOR_SILENCE: Duration = Duration::from_millis(2_500);
/// Longest wait for the second reading.
const AGAIN: Duration = Duration::from_millis(500);
/// After this many failures in a row, the careful one is left alone.
const MISSES: u32 = 2;
/// For this many turns.
const REST: u32 = 10;

type Shared = Arc<Mutex<Box<dyn Recognizer>>>;

/// A [`Recognizer`] made of two, or of a quick one alone.
pub struct Pair {
    careful: Option<Shared>,
    quick: Box<dyn Recognizer>,
    misses: Arc<AtomicU32>,
    late: Arc<AtomicBool>,
    /// What is known about words and their sounds holds for English only. With several languages, the quick one tells
    /// which of them it is.
    english: bool,
    /// The one that the careful one understands. The quick one tells its own by itself.
    language: Option<String>,
}

impl Pair {
    /// `english` turns on what is known about English words and their sounds.
    pub fn new(
        careful: Option<Box<dyn Recognizer>>,
        quick: Box<dyn Recognizer>,
        english: bool,
    ) -> Self {
        Self {
            careful: careful.map(|c| Arc::new(Mutex::new(c))),
            quick,
            misses: Arc::default(),
            late: Arc::default(),
            english,
            language: None,
        }
    }

    /// Apple's recogniser alone, with the same care for names. The likeliest language comes first.
    pub fn apple(languages: Vec<String>) -> Self {
        let english = !languages.is_empty() && languages.iter().all(|l| is_english(l));
        let language = languages.first().cloned();
        let quick = Box::new(AppleRecognizer::new(languages));
        Self {
            language,
            ..Self::new(None, quick, english)
        }
    }

    /// Together with one that knows only the first of the languages.
    #[cfg(feature = "parakeet")]
    pub(crate) fn with_careful(self, careful: Box<dyn Recognizer>) -> Self {
        Self {
            careful: Some(Arc::new(Mutex::new(careful))),
            ..self
        }
    }
}

fn begin(shared: &Shared, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
    let mut recognizer = shared.lock().unwrap_or_else(PoisonError::into_inner);
    recognizer.begin(vocabulary)
}

impl Recognizer for Pair {
    fn prepare(&mut self) -> Result<(), VoiceError> {
        let quick = self.quick.prepare();
        let Some(careful) = &self.careful else {
            return quick;
        };
        if let Err(e) = quick {
            tracing::warn!(error = %e, "there is no second speech recogniser");
        }
        careful
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .prepare()
    }

    fn rest(&mut self) {
        self.quick.rest();
        if let Some(careful) = &self.careful {
            careful
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .rest();
        }
    }

    fn let_go(&mut self) {
        self.quick.let_go();
        if let Some(careful) = &self.careful {
            careful
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .let_go();
        }
    }

    fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
        let misses = self.misses.load(Ordering::Relaxed);
        let trusted = !(MISSES..MISSES + REST).contains(&misses);
        if !trusted {
            self.misses.fetch_add(1, Ordering::Relaxed);
        } else if misses >= MISSES {
            // One more failure is enough for another rest.
            self.misses.store(MISSES - 1, Ordering::Relaxed);
        }
        // The careful one does better without names at first. With a whole screen of them it wrote "Don't Save it" for
        // "Don't send it". The second reading brings in those that may have been said.
        let known = if self.english { &[] } else { vocabulary };
        let careful = self.careful.as_ref().filter(|_| trusted).and_then(|c| {
            begin(c, known)
                .inspect_err(|e| {
                    tracing::warn!(error = %e, "the other speech recogniser takes over");
                    self.misses.fetch_add(1, Ordering::Relaxed);
                })
                .ok()
        });
        let told = if self.english {
            distinctive(vocabulary)
        } else {
            vocabulary.to_vec()
        };
        let quick = match self.quick.begin(&told) {
            Ok(utterance) => Some(utterance),
            Err(e) if careful.is_none() => return Err(e),
            Err(e) => {
                tracing::warn!(error = %e, "the live text is missing");
                None
            }
        };
        Ok(Box::new(PairUtterance {
            language: self.language.clone().filter(|_| careful.is_some()),
            again: self.careful.clone().filter(|_| careful.is_some()),
            careful,
            quick,
            failure: None,
            misses: self.misses.clone(),
            late: self.late.clone(),
            english: self.english,
            names: Names::new(vocabulary),
            audio: Vec::new(),
            live: Transcript::default(),
            quick_final: None,
            reading: None,
            second: None,
            settled: None,
            answer: None,
            paused: false,
            answer_due: false,
            finished: None,
            read_at: None,
            ended: false,
        }))
    }
}

struct PairUtterance {
    /// Until it was reported, which comes before any words in it.
    language: Option<String>,
    careful: Option<Box<dyn Utterance>>,
    /// For the second reading.
    again: Option<Shared>,
    quick: Option<Box<dyn Utterance>>,
    /// Told if nothing is left that could answer.
    failure: Option<VoiceError>,
    misses: Arc<AtomicU32>,
    late: Arc<AtomicBool>,
    english: bool,
    names: Names,
    /// Everything said so far, for the second reading.
    audio: Vec<f32>,
    /// The quick one's text.
    live: Transcript,
    quick_final: Option<String>,
    /// The careful one's text, up to the last pause or to the end.
    reading: Option<Reading>,
    second: Option<Second>,
    /// What was shown at the last pause. New words are added to it.
    settled: Option<String>,
    /// The final text, if it was there before the end.
    answer: Option<String>,
    paused: bool,
    /// The session waits for a word about the pause.
    answer_due: bool,
    finished: Option<Instant>,
    /// When the careful one was done.
    read_at: Option<Instant>,
    ended: bool,
}

struct Reading {
    text: String,
    /// What was looked for in a second reading already.
    checked: Vec<String>,
}

/// The second reading while it is under way.
struct Second {
    utterance: Box<dyn Utterance>,
    wanted: Vec<Candidate>,
    since: Instant,
}

impl PairUtterance {
    /// The best text there is by now.
    fn text(&self) -> String {
        let quick = self.quick_final.clone().unwrap_or_else(|| self.live.full());
        if !self.english {
            let reading = self.reading.as_ref().map(|r| r.text.trim());
            let best = reading
                .filter(|text| !text.is_empty())
                .unwrap_or(quick.trim());
            return best.to_owned();
        }
        match &self.reading {
            Some(reading) => {
                let merged = merge(&reading.text, &quick, &self.names);
                finish(&merged, Some(&quick), &self.names)
            }
            None => finish(&quick, None, &self.names),
        }
    }

    /// Starts a second reading if a name on the screen may have been said. Returns whether one is under way.
    fn look_again(&mut self) -> bool {
        if self.second.is_some() {
            return true;
        }
        let (Some(reading), Some(shared)) = (&mut self.reading, &self.again) else {
            return false;
        };
        let quick = self.quick_final.clone().unwrap_or_else(|| self.live.full());
        let other = (!quick.trim().is_empty()).then_some(quick.as_str());
        if !self.english {
            return false;
        }
        let wanted = candidates(&reading.text, other, &self.names);
        let terms = Candidate::terms(&wanted);
        if terms.iter().all(|term| reading.checked.contains(term)) {
            return false;
        }
        reading.checked.extend(terms.iter().cloned());
        match begin(shared, &terms) {
            Ok(mut utterance) => {
                utterance.feed(&self.audio);
                utterance.finish();
                self.second = Some(Second {
                    utterance,
                    wanted,
                    since: Instant::now(),
                });
                true
            }
            Err(e) => {
                tracing::debug!(error = %e, "there is no second reading");
                false
            }
        }
    }

    fn follow_second(&mut self) {
        let Some(second) = &mut self.second else {
            return;
        };
        let found = match second.utterance.poll() {
            Some(Update::Language(_)) => return,
            Some(Update::Done(text)) => Some(text),
            Some(Update::Failed(_)) => None,
            _ if second.since.elapsed() < AGAIN => return,
            _ => None,
        };
        if let (Some(text), Some(reading)) = (found, &mut self.reading) {
            reading.text = with_names(&reading.text, &text, &second.wanted);
        }
        self.second = None;
    }

    /// Returns whether something new was heard.
    fn follow_quick(&mut self) -> bool {
        let Some(quick) = &mut self.quick else {
            return false;
        };
        match quick.poll() {
            Some(Update::Heard(live)) => {
                let news = live != self.live;
                self.live = live;
                news
            }
            Some(Update::Language(code)) => {
                self.english = is_english(&code);
                self.language = Some(code);
                false
            }
            Some(Update::Done(text)) => {
                self.quick_final = Some(text);
                self.quick = None;
                true
            }
            Some(Update::Failed(e)) => {
                tracing::warn!(error = %e, "the live text stopped");
                self.quick = None;
                self.failure.get_or_insert(e);
                false
            }
            None => false,
        }
    }

    /// Returns whether it has read what was said.
    fn follow_careful(&mut self) -> bool {
        let Some(careful) = &mut self.careful else {
            return false;
        };
        let patience = match self.late.load(Ordering::Relaxed) {
            true if self.quick_final.is_some() => SHORT_PATIENCE,
            _ => PATIENCE,
        };
        let late = self.finished.is_some_and(|at| at.elapsed() >= patience);
        let failure = match careful.poll() {
            // It knows only one, which was reported at the beginning.
            Some(Update::Language(_)) => return false,
            Some(Update::Heard(heard)) => {
                self.keep(heard.full());
                return true;
            }
            Some(Update::Done(text)) => {
                self.misses.store(0, Ordering::Relaxed);
                self.late.store(false, Ordering::Relaxed);
                self.careful = None;
                self.read_at = Some(Instant::now());
                self.keep(text);
                return true;
            }
            Some(Update::Failed(e)) => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                e
            }
            None if late && self.paused && self.reading.is_some() => {
                // It read everything at the pause, and nothing was said since.
                self.careful = None;
                self.read_at = Some(Instant::now());
                return true;
            }
            None if late => {
                // Slow is not broken, so this is no reason to do without it next time.
                self.late.store(true, Ordering::Relaxed);
                self.misses.store(0, Ordering::Relaxed);
                VoiceError::Recognition("it took too long".into())
            }
            None => return false,
        };
        tracing::warn!(error = %failure, "the other speech recogniser takes over");
        self.failure = Some(failure);
        (self.careful, self.again, self.second, self.reading) = (None, None, None, None);
        false
    }

    /// Keeps a reading, unless it only repeats the one before.
    fn keep(&mut self, text: String) {
        self.second = None;
        self.reading = Some(Reading {
            text,
            checked: Vec::new(),
        });
    }

    fn poll_end(&mut self) -> Option<Update> {
        if let Some(answer) = self.answer.take() {
            self.ended = true;
            return Some(Update::Done(answer));
        }
        if self.careful.is_some() || self.second.is_some() {
            return None;
        }
        let lost = self.reading.as_ref().is_some_and(|r| r.text.is_empty());
        let grace = if lost { GRACE_FOR_SILENCE } else { GRACE };
        let waited = self.read_at.is_some_and(|at| at.elapsed() >= grace);
        if self.quick.is_some() && !(self.reading.is_some() && waited) {
            return None;
        }
        if self.look_again() {
            return None;
        }
        self.ended = true;
        let nothing = self.reading.is_none() && self.quick_final.is_none();
        match self.failure.take() {
            Some(e) if nothing => Some(Update::Failed(e)),
            _ => Some(Update::Done(self.text())),
        }
    }

    /// During speech the text of the last pause stays, and what was said since is added.
    fn shown(&self) -> Transcript {
        let Some(settled) = &self.settled else {
            return self.live.clone();
        };
        let live = self.live.full();
        match after(settled, &live) {
            Some(rest) => Transcript {
                committed: settled.clone(),
                tentative: rest.to_owned(),
            },
            None => self.live.clone(),
        }
    }
}

/// What `live` has beyond `settled`, which was written by somebody else. `None` if the two do not fit together.
fn after<'a>(settled: &str, live: &'a str) -> Option<&'a str> {
    let plain = |w: &str| -> String {
        w.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let (length, last) = (
        settled.split_whitespace().count(),
        settled.split_whitespace().next_back()?,
    );
    let mut words = 0;
    let mut best: Option<(usize, usize)> = None;
    for word in live.split_whitespace() {
        words += 1;
        let distance = length.abs_diff(words);
        if plain(word) == plain(last) && distance <= 3 && best.is_none_or(|(d, _)| distance < d) {
            // It borrows from `live`, so the distance is the position.
            let end = word.as_ptr() as usize - live.as_ptr() as usize + word.len();
            best = Some((distance, end));
        }
    }
    best.map(|(_, end)| &live[end..])
}

impl Utterance for PairUtterance {
    fn feed(&mut self, samples: &[f32]) {
        if self.again.is_some() {
            self.audio.extend_from_slice(samples);
        }
        for utterance in [&mut self.careful, &mut self.quick].into_iter().flatten() {
            utterance.feed(samples);
        }
    }

    fn paused(&mut self) {
        self.paused = true;
        self.reading = None;
        self.second = None;
        self.answer_due = self.answers_pauses();
        for utterance in [&mut self.careful, &mut self.quick].into_iter().flatten() {
            utterance.paused();
        }
    }

    fn resumed(&mut self) {
        (self.paused, self.answer_due) = (false, false);
        for utterance in [&mut self.careful, &mut self.quick].into_iter().flatten() {
            utterance.resumed();
        }
    }

    fn answers_pauses(&self) -> bool {
        self.careful.as_ref().is_some_and(|c| c.answers_pauses())
    }

    fn finish(&mut self) {
        self.finished = Some(Instant::now());
        // Nothing was said since the pause, so what was worked out then is the answer.
        let known = self
            .settled
            .take_if(|_| self.paused && !self.answer_due && self.second.is_none());
        self.answer = known.filter(|known| self.reading.is_some() && *known == self.text());
        if self.answer.is_some() {
            (self.careful, self.quick) = (None, None);
        }
        for utterance in [&mut self.careful, &mut self.quick].into_iter().flatten() {
            utterance.finish();
        }
    }

    fn poll(&mut self) -> Option<Update> {
        if self.ended {
            return None;
        }
        if let Some(language) = self.language.take() {
            return Some(Update::Language(language));
        }
        let news = self.follow_quick();
        if let Some(language) = self.language.take() {
            return Some(Update::Language(language));
        }
        let read = self.follow_careful();
        self.follow_second();
        if self.finished.is_some() {
            return self.poll_end();
        }
        if self.quick.is_none() && self.careful.is_none() {
            self.ended = true;
            let e = self.failure.take();
            return Some(Update::Failed(e.unwrap_or_else(|| {
                VoiceError::Recognition("it stopped early".into())
            })));
        }
        if self.paused && self.reading.is_some() {
            // The answer to the pause, and later every correction of it.
            if self.look_again() || !(self.answer_due || news || read) {
                return None;
            }
            let text = self.text();
            let changed = self.settled.as_ref() != Some(&text);
            if !changed && !self.answer_due {
                return None;
            }
            self.answer_due = false;
            self.settled = Some(text.clone());
            return Some(Update::Heard(Transcript {
                committed: text,
                tentative: String::new(),
            }));
        }
        if self.answer_due && self.careful.is_none() {
            self.answer_due = false;
            return Some(Update::Heard(self.shown()));
        }
        (news && !self.answer_due).then(|| Update::Heard(self.shown()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        Fine,
        FailsMidway,
        NeverAnswers,
        DoesNotStart,
        HearsNothing,
    }

    #[test]
    fn both_rest_when_memory_is_wanted_elsewhere() {
        struct Rests(Arc<AtomicUsize>);
        impl Recognizer for Rests {
            fn prepare(&mut self) -> Result<(), VoiceError> {
                Ok(())
            }
            fn rest(&mut self) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
            fn begin(&mut self, _: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
                Err(VoiceError::Stopped)
            }
        }
        let rests = Arc::<AtomicUsize>::default();
        let one = || Box::new(Rests(rests.clone())) as Box<dyn Recognizer>;
        let mut pair = Pair::new(Some(one()), one(), true);
        pair.rest();
        assert_eq!(rests.load(Ordering::Relaxed), 2);
        pair.let_go();
        assert_eq!(
            rests.load(Ordering::Relaxed),
            4,
            "and everything goes while the microphone is off"
        );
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

    fn pair(first: Mood, second: Mood) -> (Pair, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let (a, b) = (Arc::<AtomicUsize>::default(), Arc::default());
        let make = |name, mood, begun: &Arc<AtomicUsize>| {
            Box::new(Counter {
                name,
                mood,
                begun: begun.clone(),
            })
        };
        let careful = make("first", first, &a);
        let pair = Pair::new(Some(careful), make("second", second, &b), false);
        (pair, a, b)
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

    fn say(pair: &mut Pair) -> Update {
        let mut utterance = pair.begin(&["Priya".into()]).unwrap();
        for _ in 0..3 {
            utterance.feed(&[0.0; 80]);
            if let Some(end @ (Update::Done(_) | Update::Failed(_))) = utterance.poll() {
                return end;
            }
        }
        utterance.finish();
        end(utterance.as_mut())
    }

    #[test]
    fn a_failure_in_the_middle_loses_no_words() {
        let (mut both, first, second) = pair(Mood::FailsMidway, Mood::Fine);
        for _ in 0..4 {
            assert_eq!(say(&mut both), Update::Done("second 240".into()));
        }
        assert_eq!(second.load(Ordering::Relaxed), 4);
        assert_eq!(
            first.load(Ordering::Relaxed),
            MISSES as usize,
            "it must not be asked every time"
        );
        for _ in 0..REST {
            say(&mut both);
        }
        assert_eq!(
            first.load(Ordering::Relaxed),
            MISSES as usize + 1,
            "it deserves another chance"
        );
    }

    #[test]
    fn one_that_never_answers_is_replaced_in_time() {
        let (mut both, first, _) = pair(Mood::NeverAnswers, Mood::Fine);
        let started = Instant::now();
        assert_eq!(say(&mut both), Update::Done("second 240".into()));
        assert!(started.elapsed() < crate::FINAL_LIMIT / 2);
        // It is asked again, because it may only have been busy, but not waited for as long.
        for turns in 2..5 {
            let started = Instant::now();
            assert_eq!(say(&mut both), Update::Done("second 240".into()));
            assert!(started.elapsed() < crate::FINAL_LIMIT / 4);
            assert_eq!(first.load(Ordering::Relaxed), turns);
        }
        // And the other way round.
        let (mut both, ..) = pair(Mood::Fine, Mood::NeverAnswers);
        let started = Instant::now();
        assert_eq!(say(&mut both), Update::Done("first 240".into()));
        assert!(started.elapsed() < crate::FINAL_LIMIT / 4);
    }

    #[test]
    fn one_that_does_not_start_is_skipped() {
        let (mut both, ..) = pair(Mood::DoesNotStart, Mood::Fine);
        assert_eq!(say(&mut both), Update::Done("second 240".into()));
        let (mut both, ..) = pair(Mood::Fine, Mood::DoesNotStart);
        assert_eq!(say(&mut both), Update::Done("first 240".into()));
        let (mut both, ..) = pair(Mood::DoesNotStart, Mood::DoesNotStart);
        assert!(both.begin(&["Priya".into()]).is_err());
    }

    #[test]
    fn the_careful_one_has_the_last_word_and_the_quick_one_is_shown() {
        let (mut both, first, second) = pair(Mood::Fine, Mood::Fine);
        let mut utterance = both.begin(&["Priya".into()]).unwrap();
        utterance.feed(&[0.0; 80]);
        let Some(Update::Heard(shown)) = utterance.poll() else {
            panic!("nothing is shown")
        };
        assert_eq!(shown.full(), "second 80");
        drop(utterance);
        assert_eq!(say(&mut both), Update::Done("first 240".into()));
        assert_eq!(
            (
                first.load(Ordering::Relaxed),
                second.load(Ordering::Relaxed)
            ),
            (2, 2)
        );
    }

    #[test]
    fn silence_from_the_careful_one_is_checked() {
        let (mut both, first, second) = pair(Mood::HearsNothing, Mood::Fine);
        for _ in 0..4 {
            assert_eq!(say(&mut both), Update::Done("second 240".into()));
        }
        let begun = (
            first.load(Ordering::Relaxed),
            second.load(Ordering::Relaxed),
        );
        assert_eq!(begun, (4, 4), "hearing nothing is no failure");
        let (mut both, ..) = pair(Mood::HearsNothing, Mood::HearsNothing);
        assert_eq!(say(&mut both), Update::Done(String::new()));
        let (mut both, ..) = pair(Mood::HearsNothing, Mood::DoesNotStart);
        assert_eq!(say(&mut both), Update::Done(String::new()));
    }

    #[test]
    fn if_both_fail_the_first_reason_is_told() {
        let (mut both, ..) = pair(Mood::FailsMidway, Mood::DoesNotStart);
        assert_eq!(
            say(&mut both),
            Update::Failed(VoiceError::Recognition("first".into()))
        );
        let (mut both, ..) = pair(Mood::FailsMidway, Mood::FailsMidway);
        let mut utterance = both.begin(&["Priya".into()]).unwrap();
        utterance.feed(&[0.0; 240]);
        assert_eq!(
            end(utterance.as_mut()),
            Update::Failed(VoiceError::Recognition("first".into()))
        );
    }

    /// Says what the test tells it to.
    #[derive(Clone, Default)]
    struct Script(Arc<Mutex<Lines>>);

    #[derive(Default)]
    struct Lines {
        live: Option<&'static str>,
        at_pause: &'static str,
        last: &'static str,
        /// With only a few names, which is the second reading.
        again: &'static str,
        wanted: Vec<Vec<String>>,
        read: usize,
    }

    struct Line {
        script: Script,
        again: bool,
        paused: bool,
        finished: bool,
    }

    impl Recognizer for Script {
        fn prepare(&mut self) -> Result<(), VoiceError> {
            Ok(())
        }
        fn begin(&mut self, vocabulary: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
            let mut lines = self.0.lock().unwrap();
            lines.wanted.push(vocabulary.to_vec());
            Ok(Box::new(Line {
                script: self.clone(),
                again: lines.wanted.len() > 1,
                paused: false,
                finished: false,
            }))
        }
    }

    impl Utterance for Line {
        fn feed(&mut self, _: &[f32]) {}
        fn paused(&mut self) {
            self.paused = true;
        }
        fn answers_pauses(&self) -> bool {
            true
        }
        fn finish(&mut self) {
            self.finished = true;
        }
        fn poll(&mut self) -> Option<Update> {
            let mut lines = self.script.0.lock().unwrap();
            if self.finished {
                lines.read += 1;
                let text = if self.again { lines.again } else { lines.last };
                return Some(Update::Done(text.into()));
            }
            let text = match std::mem::take(&mut self.paused) {
                true => Some(lines.at_pause).filter(|t| !t.is_empty()),
                false => lines.live.take(),
            };
            text.map(|text| {
                Update::Heard(Transcript {
                    committed: String::new(),
                    tentative: text.into(),
                })
            })
        }
    }

    /// Tells its languages first, and then says something.
    struct Speaks(Vec<Update>);

    impl Recognizer for Speaks {
        fn prepare(&mut self) -> Result<(), VoiceError> {
            Ok(())
        }
        fn begin(&mut self, _: &[String]) -> Result<Box<dyn Utterance>, VoiceError> {
            let mut left = self.0.clone();
            left.reverse();
            Ok(Box::new(Speaks(left)))
        }
    }

    impl Utterance for Speaks {
        fn feed(&mut self, _: &[f32]) {}
        fn finish(&mut self) {}
        fn poll(&mut self) -> Option<Update> {
            self.0.pop()
        }
    }

    #[test]
    fn the_language_comes_before_the_words() {
        let language = |code: &str| Update::Language(code.into());
        let quick = Speaks(vec![language("he-IL"), Update::Done("תפתח פתקים".into())]);
        let mut alone = Pair::new(None, Box::new(quick), false);
        let mut utterance = alone.begin(&["Notes".into()]).unwrap();
        utterance.finish();
        assert_eq!(utterance.poll(), Some(language("he-IL")));
        assert_eq!(
            end(utterance.as_mut()),
            Update::Done("תפתח פתקים".into()),
            "nothing is done to words that are not English"
        );

        // The careful one has only one, which it does not tell by itself.
        let (mut both, ..) = pair(Mood::Fine, Mood::DoesNotStart);
        both.language = Some("en-GB".into());
        let mut utterance = both.begin(&["Priya".into()]).unwrap();
        assert_eq!(utterance.poll(), Some(language("en-GB")));
    }

    fn scripted(names: &[&str]) -> (Script, Script, Box<dyn Utterance>) {
        let (careful, quick) = (Script::default(), Script::default());
        let mut pair = Pair::new(
            Some(Box::new(careful.clone())),
            Box::new(quick.clone()),
            true,
        );
        let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        let utterance = pair.begin(&names).unwrap();
        (careful, quick, utterance)
    }

    fn heard(utterance: &mut dyn Utterance) -> Option<String> {
        (0..5).find_map(|_| match utterance.poll() {
            Some(Update::Heard(text)) => Some(text.full()),
            Some(end) => panic!("{end:?}"),
            None => None,
        })
    }

    #[test]
    fn the_better_words_of_a_pause_stay_while_the_person_goes_on() {
        let (careful, quick, mut utterance) = scripted(&["Xcode"]);
        let live = |text| quick.0.lock().unwrap().live = Some(text);
        utterance.feed(&[0.1; 1_600]);
        live("move this car to done");
        assert_eq!(heard(utterance.as_mut()).unwrap(), "move this car to done");
        careful.0.lock().unwrap().at_pause = "Move this card to done";
        utterance.paused();
        assert_eq!(heard(utterance.as_mut()).unwrap(), "Move this card to done");
        assert_eq!(
            heard(utterance.as_mut()),
            None,
            "the same words are sent once"
        );
        utterance.resumed();
        live("move this car to done and close it");
        assert_eq!(
            heard(utterance.as_mut()).unwrap(),
            "Move this card to done and close it"
        );
        live("something else entirely");
        assert_eq!(
            heard(utterance.as_mut()).unwrap(),
            "something else entirely"
        );
        careful.0.lock().unwrap().last = "Move this card to done and close it.";
        quick.0.lock().unwrap().last = "Move this car to done and close it";
        utterance.finish();
        assert_eq!(
            end(utterance.as_mut()),
            Update::Done("Move this card to done and close it.".into())
        );
    }

    #[test]
    fn a_name_on_the_screen_is_looked_for_in_a_second_reading() {
        let (careful, quick, mut utterance) = scripted(&["Finder", "Ghostty", "Notes"]);
        utterance.feed(&[0.1; 1_600]);
        {
            let mut lines = careful.0.lock().unwrap();
            lines.last = "Switch to Gosti and clear the screen.";
            lines.again = "Switch to Ghostty and clear the screen.";
        }
        quick.0.lock().unwrap().last = "Switch to ghosts and clear the screen";
        utterance.finish();
        assert_eq!(
            end(utterance.as_mut()),
            Update::Done("Switch to Ghostty and clear the screen.".into())
        );
        let lines = careful.0.lock().unwrap();
        assert_eq!(lines.wanted[1], ["Ghostty", "to Ghostty"]);
    }

    #[test]
    fn what_was_worked_out_at_the_pause_is_the_answer_if_nothing_follows() {
        let (careful, quick, mut utterance) = scripted(&[]);
        utterance.feed(&[0.1; 1_600]);
        careful.0.lock().unwrap().at_pause = "Undo.";
        quick.0.lock().unwrap().live = Some("Undo");
        utterance.paused();
        assert_eq!(heard(utterance.as_mut()).unwrap(), "Undo.");
        utterance.finish();
        assert_eq!(utterance.poll(), Some(Update::Done("Undo.".into())));
        assert_eq!(
            careful.0.lock().unwrap().read,
            0,
            "it was read once already"
        );
    }

    #[test]
    fn new_words_after_the_pause_are_read_again() {
        let (careful, quick, mut utterance) = scripted(&[]);
        utterance.feed(&[0.1; 1_600]);
        careful.0.lock().unwrap().at_pause = "Send it.";
        quick.0.lock().unwrap().live = Some("Send it");
        utterance.paused();
        assert!(heard(utterance.as_mut()).is_some());
        // Said too quietly to count as speech, but the quick one noticed.
        quick.0.lock().unwrap().live = Some("Send it to nobody");
        let _ = utterance.poll();
        quick.0.lock().unwrap().last = "Send it to nobody";
        careful.0.lock().unwrap().last = "Send it to nobody.";
        utterance.resumed();
        utterance.finish();
        assert_eq!(
            end(utterance.as_mut()),
            Update::Done("Send it to nobody.".into())
        );
    }
}
