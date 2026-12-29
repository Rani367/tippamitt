//! Did the person ask for something final? Judged from their own words alone, and generously: a card for something they
//! asked for is a mistake.

use crate::lexicon::{
    ASKS, Ask, COURTESIES, FARTHEST_NEGATION, FOR_ONESELF, JOINS, Kind, NAMED, NAMING, NEGATION,
    NOT_AN_ERRAND, negated_within,
};
use crate::text::{has_phrase, is_dense, normalise, phrase_at};
use std::{collections::HashSet, sync::LazyLock};

/// What a person may call the thing that a button does. Whoever wants something sent does not mind if the button says
/// "Post" or "Submit".
fn ways_to_say(kind: Kind) -> &'static [Kind] {
    use Kind::*;
    match kind {
        Send => &[Send, Publish],
        Publish => &[Publish, Send, Share],
        Submit => &[Submit, Send, Publish, Pay, Share, Account],
        Share => &[Share, Grant, Send, Publish],
        Upload => &[Upload, Share, Send, Publish],
        Pay => &[Pay],
        Delete => &[Delete],
        Install => &[Install],
        Run => &[Run],
        _ => &[],
    }
}

const FINAL: [Kind; 9] = [
    Kind::Send,
    Kind::Publish,
    Kind::Submit,
    Kind::Pay,
    Kind::Delete,
    Kind::Share,
    Kind::Install,
    Kind::Run,
    Kind::Upload,
];

/// The words of a task, piece by piece, with what they ask for.
#[derive(Default)]
pub(crate) struct Wishes {
    /// Everything said so far, normalised, one entry for each stretch between commas and stops.
    clauses: Vec<Clause>,
    asked: HashSet<Kind>,
    ruled_out: HashSet<Kind>,
}

struct Clause {
    text: String,
    /// Part of a sentence such as "if it is anything else, do not order".
    is_conditional: bool,
    /// Part of an answer such as "no, leave it", which is about whatever was going on.
    is_plain_no: bool,
}

/// What one way of asking amounts to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wish {
    Asks,
    Forbids,
}

impl Wishes {
    /// `clauses` come with whether a sentence ends there.
    pub fn add<'a>(&mut self, clauses: impl Iterator<Item = (&'a str, bool)>) {
        let first = self.clauses.len();
        let mut sentence = first;
        for (text, is_end) in clauses {
            let text = normalise(text);
            if !text.is_empty() {
                self.clauses.push(Clause {
                    text,
                    is_conditional: false,
                    is_plain_no: false,
                });
            }
            if is_end {
                self.end_sentence(sentence);
                sentence = self.clauses.len();
            }
        }
        self.end_sentence(sentence);
        let new = &mut self.clauses[first..];
        if new.iter().all(|c| says_plain_no(&c.text)) {
            new.iter_mut().for_each(|c| c.is_plain_no = true);
        }
        let last = |wish| {
            let wanted = FINAL
                .into_iter()
                .filter(|k| self.last_wish(*k) == Some(wish));
            wanted.collect()
        };
        (self.asked, self.ruled_out) = (last(Wish::Asks), last(Wish::Forbids));
    }

    fn end_sentence(&mut self, from: usize) {
        let is_conditional = self.clauses[from..]
            .iter()
            .any(|c| sets_a_condition(&c.text));
        for clause in &mut self.clauses[from..] {
            clause.is_conditional = is_conditional;
        }
    }

    pub fn ask_for(&self, kind: Kind) -> bool {
        self.asked.contains(&kind)
    }

    pub fn rule_out(&self, kind: Kind) -> bool {
        self.ruled_out.contains(&kind)
    }

    /// The last word counts: "reply to Dana, but don't send it yet", and later "ok, send it".
    fn last_wish(&self, kind: Kind) -> Option<Wish> {
        let mut last = None;
        let mut spilled = false;
        for clause in &self.clauses {
            if clause.is_plain_no {
                last = Some(Wish::Forbids);
                continue;
            }
            let wish = ways_to_say(kind)
                .iter()
                .filter_map(|k| ASKS.get(k))
                .flatten()
                .flat_map(|ask| uses(ask, &clause.text))
                // "Do not, please, send it" is one thought with commas in it.
                .chain(takes_out(kind, &clause.text))
                .map(|(at, wish)| (at, if spilled { Wish::Forbids } else { wish }))
                .max_by_key(|(at, wish)| (*at, *wish == Wish::Forbids));
            match wish {
                // What not to do otherwise does not take back what to do.
                Some((_, Wish::Forbids)) if clause.is_conditional => {}
                Some((_, wish)) => last = Some(wish),
                None if keeps_the_rest(&clause.text) => last = Some(Wish::Forbids),
                None => {}
            }
            spilled = is_open_refusal(&clause.text)
                || (spilled && clause.text.split(' ').all(|w| COURTESIES.contains(&w)));
        }
        last
    }
}

/// "Take the lesson out of my calendar" deletes, although the verb comes in two parts.
fn takes_out(kind: Kind, clause: &str) -> Option<(usize, Wish)> {
    const PARTS: &[(&str, &[&str])] = &[
        ("take", &["out", "off", "away"]),
        ("throw", &["out", "away"]),
        ("nimm", &["raus", "heraus", "weg"]),
        ("wirf", &["raus", "weg"]),
        ("mach", &["weg"]),
    ];
    if kind != Kind::Delete {
        return None;
    }
    PARTS.iter().find_map(|(verb, ends)| {
        let at = phrase_at(clause, verb)?;
        let rest = &clause[at + verb.len()..];
        let is_split = ends.iter().any(|e| has_phrase(rest, e));
        let forbids = negated_within(clause, at, at + verb.len(), NEGATION);
        is_split.then_some((at, if forbids { Wish::Forbids } else { Wish::Asks }))
    })
}

/// Every place where these words ask for it, or say not to.
fn uses(ask: &Ask, clause: &str) -> Vec<(usize, Wish)> {
    let places = clause.match_indices(ask.text.as_str());
    places
        .filter(|(at, _)| ask.dense || is_word(clause, *at, &ask.text))
        .filter(|(at, _)| !ask.needs_context || is_verb(clause, *at, &ask.text))
        .map(|(at, term)| {
            let end = at + term.len();
            let reach = if ask.dense {
                FARTHEST_NEGATION
            } else {
                NEGATION
            };
            let forbids =
                negated_within(clause, at, end, reach) || is_left_to_the_person(clause, at);
            (at, if forbids { Wish::Forbids } else { Wish::Asks })
        })
        .collect()
}

/// A whole word, or the beginning of one that is only inflected, such as "sending". "Sender" and "deleted" name things.
fn is_word(clause: &str, at: usize, term: &str) -> bool {
    const THINGS: &[&str] = &[
        "d", "ed", "r", "er", "ers", "rs", "or", "ors", "ment", "ments", "able", "ation",
    ];
    const SHORTEST_STEM: usize = 4;
    let rest = &clause[at + term.len()..];
    let ending = rest.split(' ').next().unwrap_or_default();
    let begins = at == 0 || clause[..at].ends_with(' ');
    let inflected =
        term.chars().count() >= SHORTEST_STEM && !term.contains(' ') && !THINGS.contains(&ending);
    begins && (ending.is_empty() || inflected)
}

/// Whether a word that can also be a noun is what somebody should do: at the beginning of a wish, or with an object.
fn is_verb(clause: &str, at: usize, term: &str) -> bool {
    const OWNERS: &[&str] = &[
        "the", "a", "an", "this", "that", "these", "those", "my", "your", "his", "her", "its",
        "our", "their", "s", "last", "first", "new", "old", "from", "of", "no", "any", "der",
        "die", "das", "den", "dem", "ein", "eine", "einen", "mein", "meine", "von", "el", "la",
        "los", "las", "un", "una", "mi", "de", "del", "le", "les", "une", "mon", "ma", "mes", "du",
        "il", "lo", "gli", "di", "o", "os", "as", "um", "uma", "meu", "minha", "do", "da",
    ];
    const OBJECTS: &[&str] = &[
        "it",
        "them",
        "him",
        "her",
        "the",
        "this",
        "that",
        "these",
        "those",
        "a",
        "an",
        "my",
        "our",
        "your",
        "some",
        "what",
        "whatever",
        "everything",
        "everyone",
        "everybody",
        "all",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "another",
        "es",
        "sie",
        "ihn",
        "ihm",
        "ihr",
        "das",
        "die",
        "den",
        "dem",
        "der",
        "ein",
        "eine",
        "einen",
        "zwei",
        "drei",
        "lo",
        "la",
        "los",
        "las",
        "el",
        "un",
        "una",
        "dos",
        "tres",
        "le",
        "les",
        "l",
        "une",
        "mon",
        "ma",
        "deux",
        "trois",
        "il",
        "i",
        "gli",
        "due",
        "tre",
        "o",
        "os",
        "as",
        "um",
        "uma",
        "dois",
        "duas",
    ];
    const SAYING: &[&str] = &["that", "saying", "say", "dass", "que", "che"];
    const PLAIN_VERBS: &[&str] = &["tell", "notify", "inform", "invite", "forward"];
    let before = clause[..at].split_whitespace().rev();
    let after: Vec<&str> = clause[at + term.len()..]
        .split_whitespace()
        .take(4)
        .collect();
    let next = after.first().copied().unwrap_or_default();
    let is_own = FOR_ONESELF.contains(&term);
    if (NAMING.contains(&term) && NAMED.contains(&next))
        || (!is_own && NOT_AN_ERRAND.contains(&next))
        || before.clone().next().is_some_and(|w| OWNERS.contains(&w))
    {
        return false;
    }
    let mut earlier = before.skip_while(|w| COURTESIES.contains(w) && !JOINS.is(w));
    let begins = earlier.next().is_none_or(|w| JOINS.is(w));
    begins
        || OBJECTS.contains(&next)
        || next.starts_with(|c: char| c.is_ascii_digit())
        || (PLAIN_VERBS.contains(&term) && !next.is_empty())
        || after.iter().skip(1).any(|w| SAYING.contains(w))
}

/// "I will send it myself", or just "I'll send it".
fn is_left_to_the_person(clause: &str, at: usize) -> bool {
    let before: Vec<&str> = clause[..at].split_whitespace().collect();
    let says_i = |w: &&str| matches!(*w, "i" | "ich" | "yo" | "je" | "io" | "eu");
    let will = matches!(
        before.as_slice(),
        [.., "i", "ll" | "will"] | [.., "i", "ll" | "will", "then" | "just"]
    );
    let alone = names_the_person(clause);
    let is_english = has_phrase(clause, "myself");
    will || (alone && (!is_english || before.iter().any(says_i)))
}

/// "I'll do the rest myself" names nothing, and means all of it.
fn keeps_the_rest(clause: &str) -> bool {
    names_the_person(clause)
        && [
            "i ll do",
            "i will do",
            "ich mache",
            "ich erledige",
            "je m en occupe",
            "lo hago",
            "ci penso",
            "eu faco",
        ]
        .iter()
        .any(|p| has_phrase(clause, p))
}

fn names_the_person(clause: &str) -> bool {
    BY_THEMSELVES
        .iter()
        .any(|w| has_phrase(clause, w) || (w.chars().any(is_dense) && clause.contains(*w)))
}

pub(crate) const BY_THEMSELVES: &[&str] = &[
    "myself",
    "selbst",
    "selber",
    "yo mismo",
    "yo misma",
    "moi meme",
    "io stesso",
    "io stessa",
    "eu mesmo",
    "eu mesma",
    "自分で",
    "我自己",
    "بنفسي",
    "בעצמי",
];

/// "No", "never mind" and the like, without a word about what to do instead.
fn says_plain_no(clause: &str) -> bool {
    const NO: &[&str] = &[
        "no",
        "nope",
        "no no",
        "no thanks",
        "no thank you",
        "leave it",
        "leave that",
        "never mind",
        "nevermind",
        "forget it",
        "don t",
        "do not",
        "don t do it",
        "don t do that",
        "cancel",
        "cancel that",
        "cancel it",
        "nein",
        "nein nein",
        "lass es",
        "lass das",
        "lieber nicht",
        "nicht",
        "vergiss es",
        "abbrechen",
        "dejalo",
        "no lo hagas",
        "olvidalo",
        "cancela",
        "non",
        "laisse",
        "laisse tomber",
        "oublie",
        "annule",
        "lascia stare",
        "lascia",
        "non farlo",
        "annulla",
        "nao",
        "deixa",
        "deixa estar",
        "esquece",
        "nee",
        "laat maar",
        "nej",
        "нет",
        "не надо",
        "いいえ",
        "いや",
        "だめ",
        "やめて",
        "やめておいて",
        "キャンセル",
        "不",
        "不要",
        "不用",
        "不用了",
        "算了",
        "取消",
        "لا",
        "لا تفعل",
        "اتركه",
        "الغ",
        "לא",
        "עזוב",
        "תעזוב",
        "אל",
        "בטל",
        "תבטל",
    ];
    static PHRASES: LazyLock<HashSet<String>> =
        LazyLock::new(|| NO.iter().map(|n| normalise(n)).collect());
    PHRASES.contains(clause)
}

/// A "not" without anything it is about, as before a comma. "Oh no" is something else.
fn is_open_refusal(clause: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "not", "don t", "dont", "never", "nicht", "nie", "nunca", "jamais",
    ];
    let ends = |e: &str| clause == e || clause.ends_with(&format!(" {e}"));
    ENDINGS.iter().any(|e| ends(e)) && !clause.ends_with("if not")
}

fn sets_a_condition(clause: &str) -> bool {
    const WORDS: &[&str] = &[
        "if",
        "unless",
        "otherwise",
        "else",
        "wenn",
        "falls",
        "sonst",
        "ansonsten",
        "si",
        "sino",
        "sinon",
        "se",
        "altrimenti",
        "senao",
        "als",
        "anders",
    ];
    const DENSE: &[&str] = &[
        "もし", "なら", "場合", "如果", "否则", "否則", "要是", "إذا", "وإلا", "אם", "אחרת",
    ];
    clause.split(' ').any(|w| WORDS.contains(&w)) || DENSE.iter().any(|w| clause.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::clauses;

    fn asks(words: &str, kind: Kind) -> bool {
        let mut w = Wishes::default();
        w.add(clauses(words));
        w.ask_for(kind)
    }

    #[test]
    fn people_ask_in_many_ways_and_languages() {
        for (kind, all) in [
            (
                Kind::Send,
                &[
                    "reply to Dana that Thursday works",
                    "email Sam the report",
                    "ok, now email Dana the numbers",
                    "in Messages text Priya that I'm late",
                    "find out where the market is and text Miriam where it is",
                    "so calendar, the right time, and then text miriam, I will be at the station",
                    "ok that one's ready, the mail to sam, off it goes",
                    "let Dana know, tell her it is off",
                    "oh no, tell Priya that I am late",
                    "schick Sam die Datei",
                    "sag Sam, dass es ausfällt",
                    "mándale un correo a Sam",
                    "réponds à Dana que jeudi me va",
                    "manda la mail a Sam",
                    "envia o relatório ao Sam",
                    "サムにメールを送って",
                    "把文件发给小王",
                    "أرسل التقرير إلى سام",
                    "תשלח לסם את הדוח",
                    "stuur Sam het rapport",
                    "отправить отчёт Саше",
                ][..],
            ),
            (
                Kind::Pay,
                &[
                    "order it",
                    "just buy what's in the basket",
                    "check out my basket and place the order",
                    "on the shop page order the kettle",
                    "buy me a kettle",
                    "my library book, it's nearly due, renew it",
                    "Order it, but only if it is £49. If it is anything else, do not order",
                    "bestelle zwei Kessel",
                    "compra dos teteras",
                    "commande deux bouilloires",
                    "compra due bollitori",
                    "やかんを買って",
                    "帮我买两个水壶",
                    "اشتر غلايتين",
                    "תזמין שני קומקומים",
                ],
            ),
            (
                Kind::Delete,
                &[
                    "clean out the Trash",
                    "get rid of the yellow circle",
                    "no piano tomorrow, get rid of that in the calendar",
                    "take the lesson out of my calendar",
                    "lösch die alte Rechnung",
                    "borra la nota",
                    "supprime la note",
                    "elimina la nota",
                    "apaga a nota",
                    "このメールを削除して",
                    "把这个删掉",
                    "احذف الملاحظة",
                    "מחק את הפתק",
                ],
            ),
            (
                Kind::Run,
                &[
                    "run the backup script",
                    "use the terminal to list my files",
                    "führe das Skript aus",
                    "ターミナルでファイルを表示して",
                ],
            ),
            (
                Kind::Install,
                &["install Sketchpad", "installiere Sketchpad", "安装这个软件"],
            ),
            (
                Kind::Publish,
                &[
                    "post it on the forum",
                    "publish the page",
                    "veröffentliche die Seite",
                    "投稿して",
                ],
            ),
            (
                Kind::Share,
                &[
                    "share the note with Sam",
                    "give Sam access to it, give access",
                    "teile die Notiz mit Sam",
                ],
            ),
            (
                Kind::Submit,
                &[
                    "fill in the form and send it",
                    "sign me up, register me",
                    "book a table",
                ],
            ),
        ] {
            for words in all {
                assert!(asks(words, kind), "{kind:?}: {words}");
            }
        }
    }

    #[test]
    fn what_was_ruled_out_or_only_spoken_of_is_not_asked_for() {
        for (kind, all) in [
            (
                Kind::Send,
                &[
                    "draft a mail to Sam, don't send it yet",
                    "reply to Dana, but don't send it yet",
                    "write to Sam, I'll send it myself",
                    "fill it in and tell them we come late. I'll check it and send it myself",
                    "I need to mail Sam the report, just get it ready, I'll send it",
                    "do not, please, send it",
                    "schreib Sam, ich will es selbst senden",
                    "flag the mail that Dana sent",
                    "open the mail from Dana",
                    "find the sender's address",
                    "add Call Tom at 12:00 to the list",
                    "tell me when the mail from Tom is there",
                    "add what Tom wants me to bring to the Work list",
                    "メールを送らないで、送信しない",
                    "不要发送",
                ][..],
            ),
            (
                Kind::Pay,
                &[
                    "take the order number from the mail and note it down",
                    "put two kettles in the basket. Do not order",
                    "add two kettles to my basket, don't buy them yet",
                    "put it all in the basket, but no buying yet",
                    "hey Tip, open my notes",
                    "find the invoice for the last payment",
                    "reply to Dana that Thursday works",
                ],
            ),
            (
                Kind::Delete,
                &[
                    "open the deleted items",
                    "move the old installer to the bin",
                    "tidy up, but delete nothing",
                    "select it, but do not delete it",
                    "send the report to Sam",
                ],
            ),
            (
                Kind::Run,
                &["how much space is left", "mute the running club"],
            ),
            (
                Kind::Install,
                &["bin the old sketchpad installer", "get my new messages"],
            ),
        ] {
            for words in all {
                assert!(!asks(words, kind), "{kind:?}: {words}");
            }
        }
    }

    #[test]
    fn every_part_of_a_task_counts_by_itself() {
        let words = "Delete the review, move the haircut, put two kettles in the basket, do not order, and mail Dana that it is off";
        assert!(asks(words, Kind::Delete) && asks(words, Kind::Send) && !asks(words, Kind::Pay));
        let mut later = Wishes::default();
        later.add(clauses("draft a mail to Sam, don't send it yet"));
        assert!(!later.ask_for(Kind::Send));
        later.add(clauses("looks good, send it"));
        assert!(later.ask_for(Kind::Send));
        later.add(clauses("no, the other address"));
        assert!(later.ask_for(Kind::Send), "a correction takes nothing back");
        for no in [
            "No.",
            "no, leave it",
            "Nein, lass es",
            "やめて",
            "算了",
            "לא",
        ] {
            let mut called_off = Wishes::default();
            called_off.add(clauses("mail Sam the report"));
            called_off.add(clauses(no));
            assert!(!called_off.ask_for(Kind::Send), "{no}");
            assert!(called_off.rule_out(Kind::Send), "{no}");
        }
    }
}
