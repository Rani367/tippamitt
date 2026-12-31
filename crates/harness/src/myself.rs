//! What Tip knows about himself. The usual questions about him are answered from here, at once and without the model,
//! because every open model has read much that other assistants said about themselves. For the same reason,
//! [`set_right`] looks at what the model has him say.

mod guard;
mod said;

pub(crate) use guard::set_right;

use crate::fastpath::plain;
use contract::{say, words::spoken_in};
use said::{
    AFTER, BEFORE, BEINGS, FAMILIES, HELLOS, HIMSELF, JOINED, JOINERS, OTHERS, SMALL, SPEECHES,
    Speech,
};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum About {
    /// Nobody asks anything. They say hello.
    Hello,
    Who,
    /// Whether he is some other assistant.
    Other,
    /// Whether he is an AI, a person or a machine.
    Being,
    Model,
    Maker,
    Listening,
    Privacy,
    Skills,
}

impl About {
    /// True for every person and every setting, because nothing is looked up for it. The microphone opens when somebody calls
    /// him, and by itself only for the answer to a question of his. It never opens for somebody who only types. No sound is
    /// stored, and the words of a request are, unless "Keep activity" is off.
    fn answer(self) -> String {
        match self {
            Self::Hello => greeting(),
            Self::Who => say!(
                "I’m Tip, a little flying squirrel. I live in the notch, and I do things on this Mac for you."
            ),
            Self::Other => {
                say!("No, I’m Tip. I live in the notch, and I run entirely on this Mac.")
            }
            Self::Being => {
                say!("I’m Tip, an AI helper and not a person. I run entirely on this Mac.")
            }
            Self::Model => say!(
                "I think with an open model that runs on this Mac. “About Tippamitt” names it."
            ),
            Self::Maker => say!(
                "I’m Tip, and my app is called Tippamitt. I think with an open model that others have made. It runs on this Mac, and “About Tippamitt” names it."
            ),
            Self::Listening => say!(
                "No. My microphone only opens when you call me or when I ask you something, and it closes when I leave or you stay quiet. I never keep recordings. What you asked for is listed under “Activity”, unless you switch that off."
            ),
            // The same words as in the tour.
            Self::Privacy => say!(
                "What you tell me, what I see and what I think stays on this Mac. I only send what you ask me to send."
            ),
            Self::Skills => say!(
                "I can use your Mac for you: open apps, write mails and notes, find files and change settings. Just tell me what you need."
            ),
        }
    }
}

/// Somebody who says hello twice does not hear the same twice.
fn greeting() -> String {
    static GREETED: AtomicUsize = AtomicUsize::new(0);
    match GREETED.fetch_add(1, Ordering::Relaxed) % 4 {
        0 => say!("Hello! What can I do for you?"),
        1 => say!("Hi! Good to hear from you. What shall we do?"),
        2 => say!("Hey there! What do you need?"),
        _ => say!("Hello, hello! I’m all ears."),
    }
}

/// One or more questions about Tip, and nothing else.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    about: Vec<About>,
    /// The language they were asked in, such as `he`.
    language: &'static str,
}

impl Asked {
    /// Somebody only says hello.
    pub fn is_hello(&self) -> bool {
        self.about == [About::Hello]
    }

    /// The same while he works.
    pub fn hello_at_work(&self) -> String {
        spoken_in(self.language, || say!("Hello! I’m still at it."))
    }

    pub fn answer(&self) -> String {
        let has = |a: About| self.about.contains(&a);
        // Some answers have others in them.
        let is_said = |a: &About| match a {
            About::Who => has(About::Other) || has(About::Being) || has(About::Maker),
            About::Model => has(About::Maker),
            _ => false,
        };
        let about = self.about.iter().filter(|a| !is_said(a));
        spoken_in(self.language, || {
            about.map(|a| a.answer()).collect::<Vec<_>>().join(" ")
        })
    }
}

/// What he says instead of a bare "Claude", or of a bare yes to whether he is somebody else (`names_another`). `None` if the
/// answer to a question about him is neither.
pub(crate) fn instead(answer: &str, names_another: bool, language: &str) -> Option<String> {
    let about = if names_another && guard::is_only_a_yes(answer) {
        About::Other
    } else if guard::is_only_a_name(answer) {
        About::Who
    } else {
        return None;
    };
    Some(spoken_in(language, || about.answer()))
}

type Found = (About, &'static str);

/// The questions about Tip that these words are. `None` as soon as there is anything else in them.
pub(crate) fn read(words: &str) -> Option<Asked> {
    /// Nobody needs more for such a question, and this is asked with every word that comes in.
    const LONGEST: usize = 200;
    // "Wer sind Sie?" is meant for him, and "wer sind sie?" for others.
    let is_about_them = words
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == "sie");
    if words.chars().count() > LONGEST || is_about_them {
        return None;
    }
    if let Some(language) = says_hello(words) {
        return Some(Asked {
            about: vec![About::Hello],
            language,
        });
    }
    // In some languages there is a comma in the middle of a question.
    let whole = read_part(&folded(words)).filter(|found| !found.is_empty());
    let mut found: Vec<Found> = whole.unwrap_or_default();
    let is_whole = !found.is_empty();
    for clause in clauses(words).filter(|_| !is_whole) {
        match read_clause(&clause) {
            Some(more) => found.extend(more),
            // "Are you Claude, or ChatGPT?"
            None if matches!(found.last(), Some((About::Other, _)))
                && read_slot(&clause).is_some_and(|s| s.others) => {}
            None => return None,
        }
    }
    let language = found.first()?.1;
    let mut about: Vec<About> = Vec::new();
    for (a, _) in found {
        if !about.contains(&a) {
            about.push(a);
        }
    }
    Some(Asked { about, language })
}

/// The language in which somebody says hello, and nothing else.
fn says_hello(words: &str) -> Option<&'static str> {
    let whole = clauses(words).collect::<Vec<_>>().join(" ");
    let mut rest = whole.as_str();
    let mut language = None;
    while !rest.is_empty() {
        let after = |phrase: &str| {
            let after = rest.strip_prefix(phrase)?;
            let ends = after.is_empty() || after.starts_with(' ') || after.starts_with(is_dense);
            ends.then(|| after.trim_start())
        };
        let hellos = HELLOS
            .iter()
            .flat_map(|(code, all)| all.split('|').map(|p| (Some(*code), p)));
        let all = hellos.chain(HIMSELF.split('|').map(|p| (None, p)));
        let found = all.filter_map(|(code, phrase)| Some((code, after(phrase)?)));
        let (code, next) = found.min_by_key(|(_, after)| after.len())?;
        language = language.or(code);
        rest = next;
    }
    language
}

/// The parts of a sentence, as they are compared, without empty ones.
pub(crate) fn clauses(words: &str) -> impl Iterator<Item = String> + '_ {
    let is_end = |c: char| ".,;:?!…\n¿¡،؛؟。、，；：？！".contains(c);
    words.split(is_end).map(folded).filter(|c| !c.is_empty())
}

/// As [`plain`], and without points and marks inside of words.
fn folded(words: &str) -> String {
    let is_mark = |c: &char| matches!(c, '\u{0591}'..='\u{05C7}' | '\u{05F3}' | '\u{05F4}' | '\u{064B}'..='\u{0652}');
    let words: String = words.chars().filter(|c| !is_mark(c)).collect();
    plain(&words).replace('ß', "ss")
}

/// Without a word in front that changes nothing, in every way in which that is possible. The same for the end.
pub(crate) fn stripped(clause: &str) -> impl Iterator<Item = &str> {
    let is_free =
        |rest: &str, c: Option<char>| rest.is_empty() || c == Some(' ') || c.is_some_and(is_dense);
    let before = BEFORE.split('|').filter_map(move |w| {
        let rest = clause.strip_prefix(w)?;
        is_free(rest, rest.chars().next()).then(|| rest.trim_start())
    });
    let after = AFTER.split('|').filter_map(move |w| {
        let rest = clause.strip_suffix(w)?;
        is_free(rest, rest.chars().next_back()).then(|| rest.trim_end())
    });
    before.chain(after)
}

/// Written without spaces.
fn is_dense(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}')
}

fn read_clause(clause: &str) -> Option<Vec<Found>> {
    if let Some(found) = read_part(clause) {
        return Some(found);
    }
    // "Who are you and what can you do?"
    let mut parts = vec![String::new()];
    for word in clause.split(' ') {
        let rest = ['ו', 'و'].iter().find_map(|and| word.strip_prefix(*and));
        let rest = rest.filter(|r| JOINED.split(' ').any(|w| w == *r));
        let is_joiner = JOINERS.split(' ').any(|w| w == word);
        if is_joiner || rest.is_some() {
            parts.push(String::new());
        }
        if let (false, Some(part)) = (is_joiner, parts.last_mut()) {
            if !part.is_empty() {
                part.push(' ');
            }
            part.push_str(rest.unwrap_or(word));
        }
    }
    if parts.len() < 2 {
        return None;
    }
    let found: Option<Vec<_>> = parts.iter().map(|p| read_part(p)).collect();
    Some(found?.concat())
}

fn read_part(part: &str) -> Option<Vec<Found>> {
    if part.is_empty() {
        return Some(Vec::new());
    }
    let whole = SPEECHES.iter().find_map(|s| s.read(part));
    whole
        .map(|found| vec![found])
        .or_else(|| stripped(part).find_map(read_part))
}

impl Speech {
    fn read(&self, part: &str) -> Option<Found> {
        // Recognisers put a space into Japanese and Chinese here and there.
        let joined = matches!(self.code, "ja" | "zh").then(|| part.replace(' ', ""));
        let part = joined.as_deref().unwrap_or(part);
        let phrase = self
            .phrases
            .iter()
            .find(|(_, all)| all.split('|').any(|p| p == part));
        let slot = |frames: &str| {
            frames.split('|').find_map(|frame| {
                let (head, tail) = frame.split_once("{}")?;
                read_slot(part.strip_prefix(head)?.strip_suffix(tail)?)
            })
        };
        let about = phrase
            .map(|(about, _)| *about)
            .or_else(|| {
                let slot = slot(self.made)?;
                (slot.others || slot.families).then_some(About::Maker)
            })
            .or_else(|| slot(self.are)?.about())?;
        Some((about, self.code))
    }
}

/// What the gap of a question holds. `None` for a word that is none of these.
#[derive(Default)]
struct Slot {
    others: bool,
    families: bool,
    beings: bool,
}

impl Slot {
    fn about(&self) -> Option<About> {
        match self {
            // Whether the model is one of these is for "About Tippamitt" to say.
            Self { families: true, .. } => Some(About::Model),
            Self { others: true, .. } => Some(About::Other),
            Self { beings: true, .. } => Some(About::Being),
            _ => None,
        }
    }
}

/// Whether the name of another assistant is among these words.
pub(crate) fn names_another(clause: &str) -> bool {
    let mut words = clause.split(' ');
    words.any(|w| OTHERS.split_whitespace().any(|o| o == w))
}

fn read_slot(words: &str) -> Option<Slot> {
    let mut slot = Slot::default();
    for word in words.split_whitespace() {
        let mut rest = word;
        while !rest.is_empty() {
            let is_number = rest.chars().all(|c| c.is_ascii_digit());
            // One word after the other where there are no spaces between them, and otherwise the whole word.
            let begin = |list: &'static str| {
                let fits =
                    |w: &&str| rest == *w || (w.chars().all(is_dense) && rest.starts_with(*w));
                list.split_whitespace().filter(fits).map(str::len).max()
            };
            let lists = [OTHERS, FAMILIES, BEINGS, SMALL].map(begin);
            let longest = lists.iter().flatten().max();
            let length = longest.copied().or(is_number.then_some(rest.len()))?;
            let is = |list: Option<usize>| list == Some(length);
            slot.others |= is(lists[0]);
            slot.families |= is(lists[1]);
            slot.beings |= is(lists[2]);
            rest = &rest[length..];
        }
    }
    Some(slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    fn about(words: &str) -> Option<Vec<About>> {
        read(words).map(|a| a.about)
    }

    #[test]
    fn the_usual_questions_about_him_are_known() {
        use About::*;
        for (words, wanted) in [
            ("Who are you?", vec![Who]),
            ("hey, who are you exactly", vec![Who]),
            ("What's your name?", vec![Who]),
            ("so can you tell me who you are", vec![Who]),
            ("are you Tip?", vec![Who]),
            ("Are you Claude?", vec![Other]),
            ("are you claude or chatgpt or what", vec![Other]),
            ("Are you Claude, or ChatGPT, or what?", vec![Other]),
            ("aren’t you Siri", vec![Other]),
            ("are you really Chat GPT 5", vec![Other]),
            ("wait, you're Gemini, right?", vec![Other]),
            ("are you Alexa", vec![Other]),
            ("are you Qwen?", vec![Model]),
            ("what model are you", vec![Model]),
            ("Who made you?", vec![Maker]),
            ("did OpenAI make you?", vec![Maker]),
            ("were you made by Anthropic or Google", vec![Maker]),
            ("hey, who made you, what model are you", vec![Maker, Model]),
            ("are you an AI?", vec![Being]),
            ("are you a real person or a robot", vec![Being]),
            ("do you listen all the time?", vec![Listening]),
            ("Does what I say leave this Mac?", vec![Privacy]),
            ("What can you do?", vec![Skills]),
            ("who are you and what can you do", vec![Who, Skills]),
            ("¿Quién eres?", vec![Who]),
            ("¿Eres Claude o ChatGPT?", vec![Other]),
            ("Qui es-tu ?", vec![Who]),
            ("Comment t’appelles-tu ?", vec![Who]),
            ("Qui t’a créé ?", vec![Maker]),
            ("Wer bist du?", vec![Who]),
            ("Wie heißt du eigentlich?", vec![Who]),
            ("Bist du Claude oder ein Mensch?", vec![Other]),
            ("Wer sind Sie?", vec![Who]),
            ("am I talking to Claude?", vec![Other]),
            ("Am I talking to a real person?", vec![Being]),
            ("Hörst du mir die ganze Zeit zu?", vec![Listening]),
            ("Verlässt das, was ich sage, diesen Mac?", vec![Privacy]),
            ("Você é o ChatGPT?", vec![Other]),
            ("O que você pode fazer?", vec![Skills]),
            ("Chi sei?", vec![Who]),
            ("Sei una persona vera?", vec![Being]),
            ("あなたは誰ですか？", vec![Who]),
            ("あなたはクロードですか", vec![Other]),
            ("あなたは人間ですか", vec![Being]),
            ("何ができますか？", vec![Skills]),
            ("你是谁？", vec![Who]),
            ("你是ChatGPT吗？", vec![Other]),
            ("你是真人还是机器人", vec![Being]),
            ("من أنتَ؟", vec![Who]),
            ("هل تستمع دائمًا؟", vec![Listening]),
            ("هل أنت ChatGPT أو كلود؟", vec![Other]),
            ("מי אתה?", vec![Who]),
            ("תגיד, איך קוראים לך?", vec![Who]),
            ("אתה קלוד או צ'אט GPT?", vec![Other]),
            ("אתה בן אדם?", vec![Being]),
            ("מי יצר אותך ואיזה מודל אתה?", vec![Maker, Model]),
            ("אתה מקשיב לי כל הזמן?", vec![Listening]),
            ("מה שאני אומר יוצא מה-Mac הזה?", vec![Privacy]),
            ("מה אתה יכול לעשות בשבילי?", vec![Skills]),
        ] {
            assert_eq!(about(words), Some(wanted), "{words}");
        }
    }

    #[test]
    fn a_greeting_is_answered_in_its_language_and_not_always_the_same() {
        for (words, language) in [
            ("Hello", "en"),
            ("hi!", "en"),
            ("Hey Tip", "en"),
            ("hey, Tip!", "en"),
            ("Hi there, Tip.", "en"),
            ("Good morning, Tip", "en"),
            ("Shalom", "en"),
            ("hello hello", "en"),
            ("¡Hola!", "es"),
            ("Buenos días, Tip", "es"),
            ("Bonjour", "fr"),
            ("Guten Morgen, Tip!", "de"),
            ("Grüß dich", "de"),
            ("Olá", "pt"),
            ("Ciao Tip", "it"),
            ("こんにちは、ティップ", "ja"),
            ("你好！", "zh"),
            ("مرحبا", "ar"),
            ("שלום", "he"),
            ("היי טיפ!", "he"),
            ("בוקר טוב", "he"),
        ] {
            let asked = read(words).unwrap_or_else(|| panic!("{words}"));
            assert!(asked.is_hello() && asked.language == language, "{words}");
        }
        let hello = read("hello").unwrap();
        assert_ne!(hello.answer(), hello.answer());
        assert!(read("שלום").unwrap().answer().contains(['ש', 'ה']));
        for words in [
            "Tip",
            "hello world",
            "hello, open Notes",
            "write hello in the note",
            "say hi to Dana",
            "hey Siri",
            "there",
            "again",
            "good",
            "hi, who are you",
        ] {
            assert!(!read(words).is_some_and(|a| a.is_hello()), "{words}");
        }
        assert_eq!(about("Hello, who are you?"), Some(vec![About::Who]));
    }

    #[test]
    fn nothing_else_is_taken_for_one() {
        for words in [
            "ask Claude who made it",
            "open ChatGPT",
            "write to Claude that I am late",
            "tell Claude who you are",
            "search who made Siri",
            "who made Siri",
            "who are you, write that in the note",
            "write who are you in the note",
            "type who are you",
            "who are you meeting on Friday",
            "who are you and where is my invoice",
            "are you Claude's friend",
            "are you there",
            "are you done",
            "Claude",
            "hey Claude",
            "is Claude coming",
            "is that Claude",
            "what is your name in the contacts",
            "what can you do with this file",
            "what model is my Mac",
            "who made this",
            "does this mail leave today",
            "are you listening",
            "stop listening",
            "you are great",
            "what is Claude",
            "tip",
            "",
            "schreib Claude, wer du bist",
            "wer ist Claude",
            "wer sind sie",
            "Sind sie echt?",
            "¿Es real?",
            "¿Es Google?",
            "¿Qué modelo es?",
            "את גוגל",
            "öffne ChatGPT",
            "תכתוב לקלוד שאני מאחר",
            "תשאל את קלוד מי יצר אותו",
            "מי זה קלוד",
            "ChatGPTを開いて",
            "打开ChatGPT",
            "你是谁写在备忘录里",
        ] {
            assert_eq!(about(words), None, "{words}");
        }
    }

    #[test]
    fn every_language_has_every_question_and_no_phrase_has_two_meanings() {
        let mut seen: HashMap<&str, About> = HashMap::new();
        for s in SPEECHES {
            for (about, all) in s.phrases {
                for p in all.split('|') {
                    assert_eq!(folded(p), p, "{p} is not written the way it is compared");
                    let before = seen.insert(p, *about);
                    assert!(before.is_none_or(|old| old == *about), "{p}");
                    assert!(crate::fastpath::control(p).is_none(), "{p}");
                }
            }
            let known: HashSet<About> = s.phrases.iter().map(|(a, _)| *a).collect();
            assert_eq!(known.len(), 6, "{}", s.code);
            for frame in [s.are, s.made].iter().flat_map(|f| f.split('|')) {
                assert_eq!(frame.matches("{}").count(), 1, "{frame}");
                let plain = frame.replace("{}", "x");
                assert_eq!(folded(&plain), plain, "{frame}");
            }
            let tongue = crate::tongues::TONGUES.iter().any(|t| t.code == s.code);
            assert!(tongue || s.code == "en", "{}", s.code);
        }
        assert_eq!(SPEECHES.len(), crate::tongues::TONGUES.len() + 1);
        for phrase in HELLOS.iter().flat_map(|(_, all)| all.split('|')) {
            assert_eq!(folded(phrase), phrase);
            assert!(!seen.contains_key(phrase), "{phrase}");
        }
        for word in [OTHERS, FAMILIES, BEINGS, SMALL]
            .concat()
            .split_whitespace()
        {
            assert_eq!(folded(word), word);
        }
    }

    #[test]
    fn he_answers_in_the_language_of_the_question_and_says_each_thing_once() {
        let answer = |words: &str| read(words).unwrap().answer();
        assert!(answer("are you Claude?").starts_with("No, I’m Tip."));
        assert_eq!(
            answer("who made you, and what model are you?")
                .matches("“About Tippamitt”")
                .count(),
            1
        );
        assert_eq!(
            answer("who are you? are you ChatGPT?")
                .matches("Tip")
                .count(),
            1
        );
        for words in [
            "מי אתה?",
            "אתה קלוד?",
            "אתה רובוט?",
            "איזה מודל אתה?",
            "מי יצר אותך?",
            "אתה מקשיב כל הזמן?",
            "מה שאני אומר נשאר במחשב?",
            "מה אתה יכול לעשות?",
        ] {
            let said = answer(words);
            assert!(said.chars().any(|c| ('א'..='ת').contains(&c)), "{said}");
        }
    }
}
