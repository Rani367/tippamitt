//! Which of several languages is being spoken: the one whose recogniser is the surest of its words.
//!
//! The words on screen follow while the person talks, and change over once at most. What counts is decided at the end.

use super::Transcript;

/// Another language is shown when it is ahead of the one on screen by this much …
const AHEAD: f32 = 0.15;
/// … in this many results in a row, …
const IN_A_ROW: u32 = 2;
/// … or in this many while the one on screen has not heard a word, because one recogniser may only be slower.
const IN_A_ROW_ALONE: u32 = 4;
/// Closer than this is a tie, and then people go on in the language of their last request. "Stop" is a word in many.
const TIE: f32 = 0.05;
/// If none is surer than this, nobody understood it. Only with two languages: a single one has nothing to be mistaken for.
const TOO_UNSURE: f32 = 0.35;
/// For text without a word on how sure it is. Some results have none.
const UNMEASURED: f32 = 0.5;

/// What one recogniser has heard.
#[derive(Clone, Debug, Default)]
struct Ear {
    heard: Transcript,
    committed: Weight,
    tentative: Weight,
}

/// How sure, times letters, and letters.
#[derive(Clone, Copy, Debug, Default)]
struct Weight {
    sum: f32,
    letters: f32,
}

impl Weight {
    fn of(text: &str, sure: f32) -> Self {
        let letters = text.chars().filter(|c| c.is_alphanumeric()).count() as f32;
        let sure = if sure.is_finite() && sure >= 0.0 {
            sure
        } else {
            UNMEASURED
        };
        Self {
            sum: sure * letters,
            letters,
        }
    }
}

impl Ear {
    /// Nothing heard is not sure at all.
    fn sure(&self) -> f32 {
        let letters = self.committed.letters + self.tentative.letters;
        if letters == 0.0 {
            0.0
        } else {
            (self.committed.sum + self.tentative.sum) / letters
        }
    }
}

/// Languages are known by their places in the list of those asked for.
#[derive(Debug)]
pub(crate) struct Choice {
    /// `None` for a language that is not listening, because macOS does not have it yet.
    ears: Vec<Option<Ear>>,
    /// The language of the last request.
    last: usize,
    shown: Option<usize>,
    lead: u32,
    changed_over: bool,
}

impl Choice {
    pub fn new(languages: usize, last: usize) -> Self {
        Self {
            ears: vec![None; languages],
            last,
            shown: None,
            lead: 0,
            changed_over: false,
        }
    }

    /// This one listens.
    pub fn present(&mut self, language: usize) {
        if let Some(ear) = self.ears.get_mut(language) {
            ear.get_or_insert_default();
            if self.shown.is_none() || language == self.last {
                self.shown = Some(language);
            }
        }
    }

    /// More text. Returns whether what is shown has changed.
    pub fn hear(&mut self, language: usize, text: &str, is_final: bool, sure: f32) -> bool {
        let Some(Some(ear)) = self.ears.get_mut(language) else {
            return false;
        };
        let weight = Weight::of(text, sure);
        if is_final {
            ear.heard.committed.push_str(text);
            ear.heard.tentative.clear();
            ear.committed.sum += weight.sum;
            ear.committed.letters += weight.letters;
            ear.tentative = Weight::default();
        } else {
            ear.heard.tentative = text.to_owned();
            ear.tentative = weight;
        }
        self.follow() || self.shown == Some(language)
    }

    /// Changes over to another language if it is clearly ahead. Returns whether it did.
    fn follow(&mut self) -> bool {
        let Some(shown) = self.shown.filter(|_| !self.changed_over) else {
            return false;
        };
        let Some((best, sure)) = self.surest() else {
            return false;
        };
        let current = self.sure(shown);
        if best == shown || sure - current < AHEAD {
            self.lead = 0;
            return false;
        }
        self.lead += 1;
        let needed = if current == 0.0 {
            IN_A_ROW_ALONE
        } else {
            IN_A_ROW
        };
        if self.lead < needed {
            return false;
        }
        (self.shown, self.changed_over) = (Some(best), true);
        true
    }

    fn sure(&self, language: usize) -> f32 {
        self.ears
            .get(language)
            .and_then(Option::as_ref)
            .map_or(0.0, Ear::sure)
    }

    /// The first of the surest that has heard anything.
    fn surest(&self) -> Option<(usize, f32)> {
        let all = (0..self.ears.len()).map(|i| (i, self.sure(i)));
        all.filter(|(_, sure)| *sure > 0.0)
            .reduce(|a, b| if b.1 > a.1 { b } else { a })
    }

    /// The language on screen and its words so far.
    pub fn shown(&self) -> Option<(usize, &Transcript)> {
        let language = self.shown?;
        let ear = self.ears.get(language)?.as_ref()?;
        Some((language, &ear.heard))
    }

    /// The language of the whole request and its text. `None` if nobody heard or understood anything.
    pub fn end(&self) -> Option<(usize, String)> {
        let listening = self.ears.iter().flatten().count();
        let (best, sure) = self.surest()?;
        if listening > 1 && sure < TOO_UNSURE {
            return None;
        }
        let last = self.sure(self.last);
        let chosen = if last > 0.0 && sure - last <= TIE {
            self.last
        } else {
            best
        };
        let text = self.ears.get(chosen)?.as_ref()?.heard.full();
        Some((chosen, text.trim().to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: usize = 0;
    const HE: usize = 1;

    fn both(last: usize) -> Choice {
        let mut choice = Choice::new(2, last);
        choice.present(EN);
        choice.present(HE);
        choice
    }

    fn shown(choice: &Choice) -> (usize, String) {
        let (language, heard) = choice.shown().unwrap();
        (language, heard.full())
    }

    #[test]
    fn the_language_on_screen_changes_once_and_not_back_and_forth() {
        let mut choice = both(EN);
        assert!(choice.hear(EN, "tiff", false, 0.5));
        assert!(!choice.hear(HE, "תפ", false, 0.9), "one result may be luck");
        assert_eq!(shown(&choice), (EN, "tiff".into()));
        assert!(choice.hear(HE, "תפתח", false, 0.9));
        assert_eq!(shown(&choice), (HE, "תפתח".into()));
        for _ in 0..5 {
            assert!(!choice.hear(EN, "tiff touch", false, 1.0));
        }
        assert_eq!(shown(&choice).0, HE);
        assert_eq!(
            choice.end().unwrap(),
            (EN, "tiff touch".into()),
            "but the end decides"
        );
    }

    #[test]
    fn a_lead_has_to_last() {
        let mut choice = both(EN);
        choice.hear(EN, "open", false, 0.6);
        choice.hear(HE, "אופ", false, 0.8);
        choice.hear(EN, "open Safari", false, 0.8);
        choice.hear(HE, "אופן", false, 0.99);
        assert_eq!(shown(&choice).0, EN);
    }

    #[test]
    fn one_that_is_only_slower_is_waited_for() {
        let mut choice = both(EN);
        for i in 0..IN_A_ROW_ALONE - 1 {
            assert!(!choice.hear(HE, "אופן", false, 0.7), "{i}");
        }
        choice.hear(EN, "open", false, 0.9);
        assert_eq!(shown(&choice), (EN, "open".into()));

        let mut silent = both(EN);
        for _ in 0..IN_A_ROW_ALONE {
            silent.hear(HE, "תפתח", false, 0.7);
        }
        assert_eq!(shown(&silent), (HE, "תפתח".into()));
    }

    #[test]
    fn a_tie_keeps_the_language_of_the_last_request() {
        for last in [EN, HE] {
            let mut choice = both(last);
            choice.hear(EN, "Safari", true, 0.90);
            choice.hear(HE, "ספארי", true, 0.93);
            assert_eq!(choice.end().unwrap().0, last);
        }
        let mut clear = both(EN);
        clear.hear(EN, "Safari", true, 0.80);
        clear.hear(HE, "ספארי", true, 0.93);
        assert_eq!(clear.end().unwrap(), (HE, "ספארי".into()));
    }

    #[test]
    fn if_both_are_unsure_nobody_understood_it() {
        let mut choice = both(EN);
        choice.hear(EN, "mumble", true, 0.2);
        choice.hear(HE, "ממממ", true, 0.3);
        assert_eq!(choice.end(), None);
        assert_eq!(both(EN).end(), None, "and nobody heard anything here");

        let mut alone = Choice::new(2, HE);
        alone.present(EN);
        alone.hear(EN, "mumble ", true, 0.2);
        assert_eq!(
            alone.end(),
            Some((EN, "mumble".into())),
            "with one language it is as before"
        );
    }

    #[test]
    fn long_pieces_count_more_than_short_ones() {
        let mut choice = both(EN);
        choice.hear(EN, "a ", true, 0.1);
        choice.hear(EN, "long sentence in English", true, 0.9);
        choice.hear(HE, "אה", true, 0.7);
        assert_eq!(choice.end().unwrap().0, EN);
        let mut unmeasured = both(EN);
        unmeasured.hear(EN, "open", true, -1.0);
        unmeasured.hear(HE, "אופן", true, f32::NAN);
        assert_eq!(unmeasured.end().unwrap().0, EN);
    }

    #[test]
    fn languages_that_do_not_listen_never_win() {
        let mut choice = Choice::new(2, HE);
        choice.present(EN);
        assert_eq!(choice.shown().unwrap().0, EN);
        assert!(!choice.hear(HE, "שלום", true, 1.0));
        assert!(!choice.hear(7, "?", true, 1.0));
        assert!(choice.hear(EN, "hello", true, 0.6));
        assert_eq!(choice.end().unwrap(), (EN, "hello".into()));
    }
}
