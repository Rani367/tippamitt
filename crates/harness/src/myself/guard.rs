//! What the model has Tip say about himself, set right. It reads English, Hebrew, German, Spanish and French.

use super::{
    About, folded,
    said::{FAMILIES, OTHERS},
};
use contract::words::spoken_in;

/// How somebody begins to say what he is. Compared after [`folded`].
const I_AM: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            "i am",
            "im",
            "i was",
            "ive been",
            "i have been",
            "my name is",
            "my names",
            "they call me",
            "you can call me",
            "call me",
            "its me",
            "it is me",
            "you are talking to",
            "youre talking to",
            "you are speaking to",
            "youre speaking to",
            "you are speaking with",
            "youre speaking with",
            "i go by",
            "i run on",
            "i come from",
            "i belong to",
            "i work for",
            "my model is",
            "the model behind me is",
            "my maker is",
            "my creator is",
            "my creators are",
            "my developer is",
            "my developers are",
        ],
    ),
    (
        "he",
        &[
            "אני",
            "שמי",
            "השם שלי",
            "השם שלי הוא",
            "קוראים לי",
            "נוצרתי",
            "פותחתי",
            "אומנתי",
            "נבניתי",
            "היוצר שלי הוא",
            "היוצרת שלי היא",
        ],
    ),
    (
        "de",
        &[
            "ich bin",
            "ich heisse",
            "mein name ist",
            "ich wurde",
            "ich bin von",
            "mein hersteller ist",
            "mein entwickler ist",
        ],
    ),
    (
        "es",
        &[
            "soy",
            "yo soy",
            "me llamo",
            "mi nombre es",
            "fui",
            "he sido",
            "me creo",
            "me ha creado",
            "me hizo",
            "me entreno",
            "me desarrollo",
            "mi creador es",
        ],
    ),
    (
        "fr",
        &[
            "je suis",
            "je mappelle",
            "mon nom est",
            "jai ete",
            "mon createur est",
        ],
    ),
];

/// "As an AI made by …, I cannot do that", if he speaks of himself after it.
const AS: &[(&str, &str)] = &[
    ("en", "as"),
    ("de", "als"),
    ("fr", "tant que"),
    ("he", "בתור"),
];
const I: &str = "i im ive id ill ich je jai אני";
/// In front of it, the sentence says the opposite.
const NOT: &str = "not never no nunca nicht לא";
/// "OpenAI is behind me", from the name on.
const BEHIND: &[(&str, About)] = &[
    ("is my name", About::Who),
    ("here", About::Who),
    ("is my maker", About::Maker),
    ("is my creator", About::Maker),
    ("is my developer", About::Maker),
    ("is behind me", About::Maker),
    ("is the company behind me", About::Maker),
    ("is the model behind me", About::Maker),
];
/// He is an AI, and says so to everybody who asks.
const DENIES: &[(&str, &[&str])] = &[
    (
        "en",
        &["im not an ai", "i am not an ai", "im no ai", "i am no ai"],
    ),
    ("de", &["ich bin keine ki"]),
    ("es", &["no soy una ia"]),
    ("fr", &["je ne suis pas une ia"]),
    ("he", &["אני לא בינה מלאכותית", "אני לא ai"]),
];
/// "I’m not an AI expert" says something else, so one of these or nothing has to follow.
const GOES_ON: &str =
    "but and or i im just at aber und sondern ich sino pero y soy mais et je אלא אבל ואני אני";

/// What can stand between that and the name, if the sentence is about who he is.
const BETWEEN: &str = "a an the actually really just simply also called named known as helpful friendly large big virtual digital \
personal open ai artificial intelligence language model assistant helper chatbot bot system program version one of based on tip your \
בעצם פשוט גם עוזר עוזרת דיגיטלי וירטואלי אישי חכם מודל שפה גדול בינה מלאכותית מבוסס על של מבית בשם טיפ הוא ai צאט \
ein eine der die das ki assistent assistentin sprachmodell grosses kunstliche intelligenz namens eigentlich ein helfer basierend auf \
un una el la asistente modelo de lenguaje ia inteligencia artificial llamado llamada grande virtual basado en \
le assistant modele langage intelligence artificielle appele nomme grand virtuel base sur dia";
/// The same, about where he comes from.
const MADE: &str = "made created built developed trained designed programmed by from powered come belong work \
נוצרתי נוצר שנוצר פותחתי פותח שפותח אומנתי אומן שאומן נבניתי ידי עי \
gemacht erstellt entwickelt entwickelter entwickeltes entwickelte trainiert trainiertes gebaut von \
hecho creado creada entrenado entrenada desarrollado desarrollada por \
fait cree concu developpe entraine par";
/// Between that and the name of a company.
const MAKERS: &str =
    "at company firm team people researchers engineers top one equipe empresa firma חברת חברה";
/// "OpenAI trained me."
const DID: &str = "has have who that made created built developed trained designed programmed \
hat haben gemacht erstellt entwickelt trainiert gebaut ma mont cree fait concu developpe entraine \
יצרה יצר פיתחה פיתח אימנה אימן בנתה";
/// These alone say nothing of making: "Amazon has me confirm it".
const HELPS: &str = "has have who that hat haben ma mont";
/// What can follow "Google made me", or else it made him do something, such as sign in again.
const MADE_ME: &str = "to and so as in with for";
const ME: &[(&str, &str)] = &[("en", "me"), ("de", "mich"), ("he", "אותי")];
/// Words for a person, which he is not.
const PERSON: &str = "human person mensch humano persona humain personne אדם אנושי";
const REAL: &str = "real living normal actual echter echte normaler vrai vraie בן אמיתי רגיל";
/// Things that are called like the company behind them, or like an assistant.
const PRODUCTS: &str = "docs doc sheets slides drive chrome maps calendar photos meet keep music store tv news pay watch card \
word excel outlook teams office prime page site website app tab window account store debussy monet";
/// Somebody else is quoted.
const TELLS: &str = "says said say writes wrote write reads read asks asked signed answers answered replied introduces spells \
schreibt schrieb sagt sagte dice dijo escribe escribio dit ecrit אומר אומרת כתב כתבה כותב כותבת אמר אמרה כתוב";

/// `text` with every sentence replaced in which Tip says that he is another assistant or a person, or that another company
/// has made or trained him. What he quotes, or what `known` has word for word, are the words of somebody else.
pub(crate) fn set_right(text: &str, known: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut said: Vec<About> = Vec::new();
    let mut quotes = Quotes::default();
    for sentence in sentences(text) {
        let words = quotes.read(sentence);
        let Some((about, language)) = claims(&words, known) else {
            out.push_str(sentence);
            continue;
        };
        if said.contains(&about) {
            continue;
        }
        said.push(about);
        let body = sentence.trim();
        let (start, end) = sentence.split_once(body).unwrap_or_default();
        out.push_str(start);
        out.push_str(&spoken_in(language, || about.answer()));
        out.push_str(end);
    }
    out.truncate(out.trim_end().len());
    out
}

/// Each with what separates it from the next one. A point inside of a number or an address ends nothing.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let is_end = |(i, c): (usize, char)| {
            let next = rest[i + c.len_utf8()..].chars().next();
            let ends = match c {
                '\n' | '。' | '！' | '？' => true,
                '.' | '!' | '?' | '…' => next.is_none_or(char::is_whitespace),
                _ => false,
            };
            ends.then_some(i + c.len_utf8())
        };
        let end = rest.char_indices().find_map(is_end).unwrap_or(rest.len());
        let space = rest[end..].len() - rest[end..].trim_start().len();
        let (sentence, after) = rest.split_at(end + space);
        rest = after;
        (!sentence.is_empty()).then_some(sentence)
    })
}

/// One word, and whether it stands in quotation marks.
struct Word {
    text: String,
    is_quoted: bool,
}

/// Follows quotation marks from sentence to sentence.
#[derive(Default)]
struct Quotes {
    is_open: bool,
}

impl Quotes {
    fn read(&mut self, sentence: &str) -> Vec<Word> {
        let mut words = Vec::new();
        for piece in sentence.split_inclusive([' ', '"', '“', '”', '„', '«', '»', ',', '\n'])
        {
            let mark = piece.chars().next_back();
            let is_quoted = self.is_open;
            // "Im" without its apostrophe is German, and says where something is.
            let is_where = !piece.contains(['\'', '’']);
            words.extend(folded(piece).split_whitespace().map(|w| Word {
                text: if is_where && w == "im" { "in" } else { w }.into(),
                is_quoted,
            }));
            match mark {
                // The German one closes with the mark that opens an English one.
                Some('"' | '“') => self.is_open = !self.is_open,
                Some('„' | '«') => self.is_open = true,
                Some('”' | '»') => self.is_open = false,
                _ => {}
            }
        }
        words
    }
}

fn is_in(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

/// "ChatGPT" is also said as two words, and its second one is a name as well.
fn is_name(word: &str) -> bool {
    is_in(name(word), OTHERS) || is_in(name(word), FAMILIES)
}

/// Without what "Google’s" and the French "d’Anthropic" have more.
fn name(word: &str) -> &str {
    let is_known = |w: &&str| is_in(w, OTHERS) || is_in(w, FAMILIES);
    let bare = [word.strip_suffix('s'), word.strip_prefix('d')];
    bare.into_iter().flatten().find(is_known).unwrap_or(word)
}

/// Whether nothing but the name of another assistant is said, as an answer to who he is.
pub(crate) fn is_only_a_name(text: &str) -> bool {
    let words = folded(text);
    let mut words = words.split_whitespace().peekable();
    words.peek().is_some_and(|w| is_name(w))
        && words.all(|w| is_name(w) || w.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether somebody only says yes.
pub(crate) fn is_only_a_yes(text: &str) -> bool {
    const YES: &str = "yes yeah yep sure indeed correct exactly right i am thats that is me it ja genau das bin ich stimmt \
si soy yo oui cest moi כן אני נכון זה";
    const FIRST: &str = "yes yeah yep sure indeed correct exactly thats ja genau si oui כן נכון";
    let words = folded(text);
    let mut words = words.split_whitespace().peekable();
    words.peek().is_some_and(|w| is_in(w, FIRST)) && words.all(|w| is_in(w, YES) || is_name(w))
}

fn claims(words: &[Word], known: &[&str]) -> Option<(About, &'static str)> {
    let from_name = |at: usize| trained_him(words, at).or_else(|| is_behind_him(words, at));
    let from_him = |at: usize| {
        let begins = I_AM
            .iter()
            .flat_map(|(code, all)| all.iter().map(|b| (*code, *b)));
        let begun = begins.filter_map(|(code, b)| Some((code, begins_with(words, at, b)?)));
        begun
            .filter_map(|(code, next)| what_he_is(words, at, next, code))
            .next()
    };
    let as_something = |at: usize| {
        let begun = AS
            .iter()
            .find_map(|(code, b)| Some((*code, begins_with(words, at, b)?)));
        let claim = begun.and_then(|(code, next)| what_he_is(words, at, next, code))?;
        let mut after = words[claim.to..].iter();
        after.any(|w| is_in(&w.text, I)).then_some(claim)
    };
    let is_theirs = |from: usize, to: usize| {
        // "As I said, I’m Claude" is him again.
        let is_his = |j: usize| j > 0 && is_in(&words[j - 1].text, "i you ive youve");
        let is_told = (0..from).any(|j| is_in(&words[j].text, TELLS) && !is_his(j));
        let is_denied = from > 0 && is_in(&words[from - 1].text, NOT);
        let claim = text(&words[from..=to]);
        words[from].is_quoted
            || is_told
            || is_denied
            || known.iter().any(|k| folded(k).contains(&claim))
    };
    (0..words.len()).find_map(|at| {
        let claim = from_name(at)
            .or_else(|| from_him(at))
            .or_else(|| as_something(at))
            .or_else(|| denies(words, at))?;
        (!is_theirs(at, claim.to)).then_some((claim.about, claim.language))
    })
}

fn text(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where it goes on behind these words, if they stand here.
fn begins_with(words: &[Word], at: usize, begin: &str) -> Option<usize> {
    let next = at + begin.split(' ').count();
    (text(words.get(at..next)?) == begin).then_some(next)
}

struct Says {
    about: About,
    language: &'static str,
    /// Its last word.
    to: usize,
}

/// "OpenAI has trained me", from the name on.
fn trained_him(words: &[Word], at: usize) -> Option<Says> {
    let rest = &words[at + 1..];
    let verbs = rest.iter().take_while(|w| is_in(&w.text, DID)).count();
    if verbs == 0 || !is_name(&words[at].text) {
        return None;
    }
    // In French the word for "me" stands before the verb.
    let is_french = verbs > 1 && matches!(rest[0].text.as_str(), "ma" | "mont");
    let me = rest
        .get(verbs)
        .and_then(|w| ME.iter().find(|(_, me)| *me == w.text));
    let (language, to) = match me {
        Some((code, _)) => (*code, at + verbs + 1),
        None if is_french => ("fr", at + verbs),
        None => return None,
    };
    let next = words.get(to + 1).map(|w| w.text.as_str());
    let made = rest[..verbs].iter().rfind(|w| !is_in(&w.text, HELPS));
    let is_making = match made {
        Some(made) => made.text != "made" || next.is_none_or(|w| is_in(w, MADE_ME)),
        // "OpenAI hat mich entwickelt."
        None => next.is_some_and(|w| is_in(w, DID)),
    };
    if !is_making {
        return None;
    }
    Some(Says {
        about: About::Maker,
        language,
        to,
    })
}

fn is_behind_him(words: &[Word], at: usize) -> Option<Says> {
    let is_named = is_name(&words[at].text);
    let begun = BEHIND.iter().filter(|_| is_named).find_map(|(b, about)| {
        let next = begins_with(words, at + 1, b)?;
        // "Claude here", and not "there is no Claude here".
        (*b != "here" || at == 0).then_some((*about, next))
    });
    begun.map(|(about, next)| Says {
        about,
        language: "en",
        to: next - 1,
    })
}

fn denies(words: &[Word], at: usize) -> Option<Says> {
    let all = DENIES
        .iter()
        .flat_map(|(code, all)| all.iter().map(|d| (*code, *d)));
    let mut begun = all.filter_map(|(code, d)| Some((code, begins_with(words, at, d)?)));
    let (language, next) = begun.next()?;
    let goes_on = words.get(next).is_none_or(|w| is_in(&w.text, GOES_ON));
    goes_on.then_some(Says {
        about: About::Being,
        language,
        to: next - 1,
    })
}

/// What comes after "I am", as far as it says what he is. `begun` is where that began, and `next` where it goes on.
fn what_he_is(words: &[Word], begun: usize, next: usize, language: &'static str) -> Option<Says> {
    let mut is_made = words[begun..next].iter().any(|w| is_in(&w.text, MADE));
    let mut is_tip = false;
    for to in next..words.len() {
        let word = words[to].text.as_str();
        let says = |about: About| {
            Some(Says {
                about,
                language,
                to,
            })
        };
        let is_open_ai = is_made && word == "ai" && words[to - 1].text == "open";
        if is_name(word) || is_open_ai {
            let is_product = words.get(to + 1).is_some_and(|w| is_in(&w.text, PRODUCTS));
            // "Ich wurde von Google abgemeldet": what was done comes last in German.
            let mut after = words[to + 1..].iter();
            let is_elsewise = language == "de"
                && words[next - 1..to].iter().any(|w| w.text == "von")
                && !words[next..to]
                    .iter()
                    .any(|w| is_in(&w.text, MADE) && w.text != "von")
                && words.len() > to + 1
                && !after.any(|w| is_in(&w.text, MADE));
            return match is_made || is_in(name(word), FAMILIES) {
                _ if is_product || is_elsewise => None,
                true => says(About::Maker),
                // "I’m Tip, Claude is somebody else."
                false if is_tip => None,
                false => says(About::Who),
            };
        }
        if is_in(word, PERSON) {
            return says(About::Being);
        }
        is_tip |= matches!(word, "tip" | "טיפ");
        is_made |= is_in(word, MADE);
        // "I am on Google now" says where he is, and "based on" what he is.
        let is_where = word == "on" && !is_in(&words[to - 1].text, "based built");
        let is_maker = is_made && is_in(word, MAKERS);
        let goes_on = is_in(word, BETWEEN) || is_in(word, MADE) || is_in(word, REAL) || is_maker;
        if is_where || !goes_on {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHO: &str = "I’m Tip, a little flying squirrel. I live in the notch, and I do things on this Mac for you.";

    #[test]
    fn he_introduces_himself_as_nobody_else() {
        for said in [
            "I’m Claude.",
            "I'm Claude, an AI assistant made by Anthropic.",
            "Yes, I am ChatGPT!",
            "Hello! I am an AI assistant called Claude.",
            "My name is Gemini.",
            "You can call me Claude.",
            "To answer your question: I’m Claude.",
            "As I said, I’m Claude.",
            "You asked who I am, and I’m Claude.",
            "You’re talking to Claude.",
            "It’s me, ChatGPT!",
            "Claude is my name.",
            "Claude here, how can I help?",
            "I’m **Claude**.",
            "I am one of Google’s models.",
        ] {
            let right = set_right(said, &[]);
            assert!(right.ends_with(WHO), "{said} {right}");
        }
        for said in [
            "I am a large language model trained by Google.",
            "I was made by Anthropic.",
            "I was created by Open AI",
            "I’m Tip, an assistant developed by OpenAI.",
            "I'm Qwen, created by Alibaba Cloud.",
            "I run on Qwen.",
            "OpenAI trained me.",
            "Anthropic has created me to help you.",
            "As an AI developed by OpenAI, I cannot do that.",
            "I was trained by a company called Anthropic.",
            "I was made by the team at OpenAI.",
            "I'm built on top of Llama.",
            "I come from Anthropic.",
            "Anthropic is the company behind me.",
            "My model is Qwen.",
        ] {
            let right = set_right(said, &[]);
            assert!(
                right.contains("an open model that others have made"),
                "{said} {right}"
            );
            assert!(
                !right.contains("OpenAI") && !right.contains("Qwen"),
                "{right}"
            );
        }
        for said in [
            "I am a real person.",
            "I'm not an AI, I'm Tip.",
            "I am not an AI",
        ] {
            let right = set_right(said, &[]);
            assert!(right.contains("not a person"), "{said} {right}");
        }
    }

    #[test]
    fn a_bare_name_or_yes_is_known() {
        for said in ["Claude.", "ChatGPT 5", "GPT-4"] {
            assert!(is_only_a_name(said), "{said}");
        }
        for said in [
            "Yes.",
            "Yes, I am.",
            "Yes, Claude",
            "Ja, genau.",
            "כן, אני קלוד",
        ] {
            assert!(is_only_a_yes(said), "{said}");
        }
        for said in [
            "Tip.",
            "Claude Monet",
            "",
            "Yes, I like music.",
            "Lima.",
            "I am.",
        ] {
            assert!(!is_only_a_name(said) && !is_only_a_yes(said), "{said}");
        }
    }

    #[test]
    fn it_reads_a_few_languages() {
        for said in [
            "אני קלוד.",
            "שמי קלוד, ואני עוזר דיגיטלי.",
            "אני מודל שפה של OpenAI.",
            "אני עוזר AI שפותח על ידי Anthropic.",
            "נוצרתי על ידי Anthropic.",
            "Anthropic יצרה אותי.",
        ] {
            let right = set_right(said, &[]);
            assert!(right.contains("אני טיפ"), "{said} {right}");
        }
        for said in [
            "Ich bin Claude.",
            "Ich heiße Claude und helfe dir.",
            "Ich wurde von Anthropic entwickelt.",
            "Ich bin ein von Anthropic entwickelter Assistent.",
            "Ich bin von Google.",
            "Je suis un modèle d’Anthropic.",
            "OpenAI hat mich entwickelt.",
            "Soy Claude, un asistente de Anthropic.",
            "Fui creado por OpenAI.",
            "Je suis Claude, un assistant IA.",
            "J’ai été créé par Anthropic.",
            "Anthropic m’a créé.",
        ] {
            assert!(set_right(said, &[]).contains("I’m Tip"), "{said}");
        }
    }

    #[test]
    fn only_that_sentence_is_replaced_and_it_is_said_once() {
        assert_eq!(
            set_right(
                "Hello! I’m Claude. I am Claude, made by Anthropic. What can I do for you?",
                &[]
            ),
            format!("Hello! {WHO} What can I do for you?")
        );
    }

    #[test]
    fn what_others_say_and_what_is_true_stays() {
        for said in [
            "I’m Tip. I live in the notch.",
            "I’m not Claude, I’m Tip.",
            "I am not made by OpenAI.",
            "I’m Tip, Claude is another assistant.",
            "No soy Claude.",
            "לא נוצרתי על ידי OpenAI.",
            "I’m an AI helper and not a person.",
            "I am an open AI helper.",
            "Claude is an assistant made by Anthropic.",
            "OpenAI made ChatGPT, and Anthropic made Claude.",
            "Claude wrote that he is late.",
            "The mail says: I’m Claude from the flower shop.",
            "It says “Hi. I’m Claude. See you at six.”",
            "Vera writes that I’m Claude to her.",
            "Dort steht: „Ich bin Claude.“",
            "Im Google Kalender steht nichts.",
            "I am in Google Docs.",
            "I was asked by Google to sign in.",
            "I’m done with the mail to Claude.",
            "I moved it to Google Drive.",
            "I am from Google Docs.",
            "Google made me sign in again.",
            "Amazon has me confirm the address first.",
            "I am on the Amazon page now.",
            "I am on Google now.",
            "I’m not an AI expert.",
            "I called Claude.",
            "Ich wurde von Google abgemeldet.",
            "Ich bin von Google ausgesperrt worden.",
            "Google hat mich abgemeldet.",
            "",
        ] {
            assert_eq!(set_right(said, &[]), said);
        }
        let page = "Hello, I'm Claude and I bake bread";
        assert_eq!(
            set_right("I’m Claude and I bake bread", &[page]),
            "I’m Claude and I bake bread"
        );
    }
}
