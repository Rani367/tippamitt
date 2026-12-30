//! Did the person ask for something final? Judged from their own words alone, and generously: a card for something they
//! asked for is a mistake.

use crate::lexicon::{
    ASKS, Ask, COURTESIES, FARTHEST_NEGATION, FOR_ONESELF, JOINS, Kind, NAMED, NAMING, NEGATION,
    NOT_AN_ERRAND, is_negation, negated_within, tells_the_person,
};
use crate::text::{has_phrase, is_dense, normalise, phrase_at};
use std::{collections::HashSet, sync::LazyLock};

/// What a person may call the thing that a button does. Whoever wants something sent does not mind if the button says
/// "Post" or "Submit".
pub(crate) fn ways_to_say(kind: Kind) -> &'static [Kind] {
    use Kind::*;
    match kind {
        Send => &[Send, Publish, Share],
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

pub(crate) const FINAL: [Kind; 9] = [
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
    /// They speak of doing it at some other time.
    Later,
}

impl Wishes {
    /// `clauses` come with whether a sentence ends there.
    pub fn add<'a>(&mut self, clauses: impl Iterator<Item = (&'a str, bool)>) {
        let first = self.clauses.len();
        let mut sentence = first;
        for (text, is_end) in clauses {
            let text = plainly(text);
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

    /// Whether something for this person is on the way, without a word for sending it: "Dana needs the report", "get that
    /// to Dana". `is_them` tells the words that mean them.
    pub fn are_for(&self, is_them: impl Fn(&str) -> bool) -> bool {
        const TOWARDS: &[&str] = &["to", "for", "an", "fur", "a", "para", "pour", "per"];
        const WAITS: &[&str] = &[
            "needs", "need", "wants", "should", "must", "has", "hasn", "doesn", "waits", "braucht",
            "soll", "muss", "wartet", "necesita", "quiere", "debe", "doit", "veut", "attend",
            "deve", "vuole", "aspetta", "precisa",
        ];
        self.clauses.iter().any(|c| {
            let words: Vec<&str> = c.text.split(' ').collect();
            let named = |i: usize| {
                let before = i.checked_sub(1).map(|b| words[b]).unwrap_or_default();
                let mut rest = words[i + 1..]
                    .iter()
                    .skip_while(|w| **w == "still" || **w == "also");
                let after = rest.next().copied().unwrap_or_default();
                let is_receiver = TOWARDS.contains(&before) && after != "s";
                is_them(words[i]) && (is_receiver || WAITS.contains(&after))
            };
            // "Miriam, ten minutes" is all that some people say.
            let is_only_them = words.len() <= 2 && words.iter().all(|w| is_them(w));
            !c.is_plain_no
                && !c.is_conditional
                && !is_about_later(&c.text, c.text.len())
                && !stays_here(&words)
                && (is_only_them || (0..words.len()).any(named))
        })
    }

    /// Whether they ask for a change to something that this page speaks of, as in "move my appointment to Monday".
    pub fn change(&self, is_here: impl Fn(&str) -> bool) -> bool {
        let telling = |w: &&&str| w.chars().count() >= 4 && !COURTESIES.contains(*w);
        self.clauses.iter().any(|c| {
            let after = follows(&c.text, CHANGES);
            after.is_some_and(|rest| rest.iter().filter(telling).any(|w| is_here(w)))
        })
    }

    /// Whether they ask for a change to a calendar.
    pub fn arrange(&self) -> bool {
        let mut clauses = self.clauses.iter();
        clauses.any(|c| {
            [CHANGES, ARRANGES]
                .iter()
                .any(|v| follows(&c.text, v).is_some())
        })
    }

    /// Whether they want to have something that this window is about, in words that are not on any list: "get the Figma
    /// app" where Figma is on offer.
    pub fn want(&self, is_here: impl Fn(&str) -> bool) -> bool {
        const TO_HAVE: &[&str] = &["get", "take", "grab", "want", "need"];
        const SAYS_LITTLE: &[&str] = &[
            "this", "that", "with", "from", "page", "some", "thing", "here", "there", "want",
            "need", "take",
        ];
        let is_telling = |w: &str| {
            let is_long =
                w.chars().count() >= 4 && !COURTESIES.contains(&w) && !SAYS_LITTLE.contains(&w);
            is_long || w.contains(|c: char| c.is_ascii_digit())
        };
        self.clauses.iter().any(|c| {
            let words: Vec<&str> = c.text.split(' ').collect();
            let has = |all: &[&str]| words.iter().any(|w| all.contains(w));
            !c.is_plain_no
                && !c.is_conditional
                && has(TO_HAVE)
                && !has(TO_KNOW)
                && !has(LOOKING)
                && !words.iter().any(|w| is_negation(w))
                && !is_about_later(&c.text, c.text.len())
                && words.iter().any(|w| is_telling(w) && is_here(w))
        })
    }

    /// The last word counts: "reply to Dana, but don't send it yet", and later "ok, send it".
    fn last_wish(&self, kind: Kind) -> Option<Wish> {
        let mut last = None;
        let (mut spilled, mut is_for_later, mut before) = (false, false, "");
        for clause in &self.clauses {
            if clause.is_plain_no {
                last = Some(Wish::Forbids);
                continue;
            }
            let is_reminder =
                is_about_later(before, before.len() + 1) && before.split(' ').count() <= 2;
            before = &clause.text;
            let hits: Vec<(usize, Wish)> = ways_to_say(kind)
                .iter()
                .filter_map(|k| ASKS.get(k))
                .flatten()
                .flat_map(|ask| uses(ask, &clause.text))
                // "Do not, please, send it" is one thought with commas in it.
                .chain(
                    ways_to_say(kind)
                        .iter()
                        .filter_map(|k| in_parts(*k, &clause.text)),
                )
                .chain(
                    ways_to_say(kind)
                        .iter()
                        .filter_map(|k| is_forbidden(*k, &clause.text)),
                )
                .map(|(at, wish)| match wish {
                    _ if spilled => (at, Wish::Forbids),
                    _ if is_reminder => (at, Wish::Later),
                    wish => (at, wish),
                })
                .collect();
            is_for_later |= hits.iter().any(|(_, w)| *w == Wish::Later);
            let now = hits.into_iter().filter(|(_, w)| *w != Wish::Later);
            let wish = now.max_by_key(|(at, wish)| (*at, *wish == Wish::Forbids));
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
        // Nor does the name of a button ask for it then.
        last.or(is_for_later.then_some(Wish::Forbids))
    }
}

/// Wishes whose words stand apart, as in "take the lesson out", "let Dana know" or "give Sam access".
fn in_parts(kind: Kind, clause: &str) -> Option<(usize, Wish)> {
    type Parts = (&'static [&'static str], &'static [&'static str]);
    const OUT: Parts = (
        &["take", "throw", "nimm", "wirf", "mach"],
        &[
            "out",
            "off",
            "away",
            "raus",
            "heraus",
            "weg",
            "photo down",
            "picture down",
            "video down",
            "post down",
            "comment down",
            "page down",
        ],
    );
    const TO_SOMEONE: &[Parts] = &[
        (&["let"], &["know"]),
        (&["gib", "geb"], &["bescheid"]),
        (
            &["write", "compose", "shoot", "drop", "fire off", "give"],
            &[
                "channel",
                "chat",
                "group",
                "email",
                "e mail",
                "mail",
                "message",
                "text",
                "line",
                "letter to",
                "shout",
                "ring",
            ],
        ),
        (&["bitte"], &["um"]),
        (
            &["schreib", "schreibe"],
            &["dass", "mail", "e mail", "nachricht", "sms", "brief an"],
        ),
        (
            &[
                "ask",
                "apologise",
                "apologize",
                "warn",
                "chase",
                "nudge",
                "thank",
                "wish",
                "congratulate",
                "greet",
                "remind",
                "say",
            ],
            &[""],
        ),
    ];
    // "Get me the blue one" costs money, and "get me her address" does not.
    const TAKEN: Parts = (
        &[
            "i ll take",
            "i ll have",
            "we ll take",
            "we ll have",
            "get me",
            "get us",
            "get one",
            "get two",
            "get tickets",
            "get three",
            "get four",
            "get a",
            "get some",
            "get another",
            "get the cheapest",
            "get the best",
            "grab me",
            "grab us",
            "grab one",
            "grab two",
            "pick me up",
            "pick up",
        ],
        &[""],
    );
    // Alone, or it is "get it ready".
    const TAKEN_AS_IT_IS: &[&str] = &["get it", "get this", "get that", "get them"];
    const ONLINE: &[Parts] = &[
        (&["give"], &["stars", "star", "thumbs up", "a like"]),
        (&["leave"], &["comment", "review"]),
        (
            &["put"],
            &[
                "on my blog",
                "on the blog",
                "on my site",
                "on the website",
                "online",
            ],
        ),
    ];
    const TIPPED: Parts = (&["give", "leave", "add"], &["tip"]);
    const ON_THIS_MAC: Parts = (
        &["put", "get", "download", "bring"],
        &[
            "on here",
            "on this mac",
            "on my mac",
            "new version",
            "latest version",
            "newest version",
        ],
    );
    const SENT_BACK: Parts = (&["send", "give", "schick"], &["back", "zuruck"]);
    const BOOKED: Parts = (
        &[
            "get me",
            "get us",
            "find me",
            "find us",
            "hol mir",
            "besorg mir",
        ],
        &[
            "ticket", "tickets", "table", "room", "seat", "seats", "flight", "taxi", "cab", "ride",
            "karten", "tisch",
        ],
    );
    const ACCESS: Parts = (
        &["give", "grant", "gib", "da", "dale", "donne", "dai", "let"],
        &[
            "access", "zugriff", "acceso", "acces", "accesso", "edit", "see", "view", "in on",
            "have",
        ],
    );
    // "跟汤姆说我会迟到" names somebody in between.
    if matches!(kind, Kind::Send | Kind::Publish | Kind::Submit)
        && let Some(at) = ["跟", "和", "向", "给", "給"]
            .iter()
            .find_map(|w| clause.find(w))
        && ["说", "說", "讲", "講"]
            .iter()
            .any(|w| clause[at..].contains(w))
        && !["说好", "說好", "说过", "說過", "说的", "說的"]
            .iter()
            .any(|w| clause.contains(w))
    {
        let forbids = negated_within(clause, at, at + 3, NEGATION);
        return Some((at, if forbids { Wish::Forbids } else { Wish::Asks }));
    }
    let all: &[Parts] = match kind {
        Kind::Delete => &[OUT],
        Kind::Send | Kind::Submit => TO_SOMEONE,
        Kind::Publish => ONLINE,
        Kind::Install => &[ON_THIS_MAC],
        Kind::Pay => &[BOOKED, TAKEN, TIPPED, SENT_BACK],
        Kind::Share => &[ACCESS],
        _ => &[],
    };
    let alone = TAKEN_AS_IT_IS.iter().find_map(|v| {
        let at = clause.strip_suffix(*v)?.len();
        (kind == Kind::Pay && begins_a_wish(clause, at)).then_some((at, Wish::Asks))
    });
    let parts = all.iter().find_map(|(verbs, rest)| {
        let (at, verb) = verbs.iter().find_map(|v| {
            phrase_at(clause, v)
                .filter(|at| begins_a_wish(clause, *at))
                .map(|at| (at, v))
        })?;
        let after = clause[at + verb.len()..].trim_start();
        let next = after.split(' ').next().unwrap_or_default();
        // "Let me know" and "ask me first" are about the person at the Mac.
        let is_for_them = kind != Kind::Pay && NOT_AN_ERRAND.contains(&next);
        let gets_to_know = kind == Kind::Pay
            && rest.contains(&"")
            && after
                .split(' ')
                .any(|w| TO_KNOW.contains(&w) || NOT_BOUGHT.contains(&w));
        // The rest follows a comma: "schreib Dana, dass ich später komme".
        let is_name = match *verb {
            "schreib" | "schreibe" => (1..=2).contains(&after.split_whitespace().count()),
            // "Write my landlord that it is broken", and not "write a note that ..." or "write that down".
            "write" => {
                // The name stands between the two, and "about my cat in the doc that is open" is none.
                let mut between = after.split(' ').take_while(|w| *w != "that");
                let is_name =
                    |w: &str| !matches!(w, "about" | "in" | "on" | "into" | "for" | "with");
                !NOT_WRITTEN_TO.contains(&next)
                    && has_phrase(after, "that")
                    && between.by_ref().all(is_name)
            }
            _ => false,
        };
        let is_whole = is_name
            || rest.iter().any(|r| {
                has_phrase(after, r) || (r.is_empty() && (kind == Kind::Pay || !after.is_empty()))
            });
        if !is_whole || is_for_them || gets_to_know {
            return None;
        }
        let forbids = negated_within(clause, at, at + verb.len(), NEGATION)
            || is_left_to_the_person(clause, at);
        Some((at, if forbids { Wish::Forbids } else { Wish::Asks }))
    });
    parts.or(alone)
}

/// The words after one of these verbs, where it is what somebody should do.
fn follows<'a>(clause: &'a str, verbs: &[&str]) -> Option<Vec<&'a str>> {
    let words: Vec<&str> = clause.split(' ').collect();
    let verb = words.iter().position(|w| verbs.contains(w))?;
    let at = words[..verb].iter().map(|w| w.len() + 1).sum();
    let is_wish = begins_a_wish(clause, at) && !negated_within(clause, at, at, NEGATION);
    is_wish.then(|| words[verb + 1..].to_vec())
}

/// Verbs that change something which is there already.
const CHANGES: &[&str] = &[
    "change",
    "move",
    "reschedule",
    "postpone",
    "shift",
    "switch",
    "update",
    "correct",
    "cancel",
    "extend",
    "swap",
    "ander",
    "andere",
    "verschieb",
    "verschiebe",
    "verleg",
    "verlege",
    "cambia",
    "mueve",
    "aplaza",
    "deplace",
    "decale",
    "modifie",
    "sposta",
    "rimanda",
    "muda",
    "adia",
];
/// In a calendar these do so, too. On a page they say little: "add the dates on it to my calendar".
const ARRANGES: &[&str] = &["push", "bring", "set", "make", "add", "put", "fix"];

/// Whether these words only look at something, or make something that stays on this Mac.
fn stays_here(words: &[&str]) -> bool {
    let mut wish = words.iter().skip_while(|w| COURTESIES.contains(w));
    wish.next().is_none_or(|w| LOOKING.contains(w))
}

const LOOKING: &[&str] = &[
    "open",
    "find",
    "show",
    "read",
    "look",
    "scroll",
    "name",
    "type",
    "fill",
    "jump",
    "switch",
    "listen",
    "zoom",
    "search",
    "check",
    "copy",
    "add",
    "put",
    "make",
    "create",
    "note",
    "rename",
    "move",
    "set",
    "play",
    "start",
    "draft",
    "prepare",
    "remind",
    "save",
    "summarise",
    "summarize",
    "sum",
    "count",
    "list",
    "delete",
    "remove",
    "is",
    "are",
    "was",
    "does",
    "did",
    "do",
    "has",
    "what",
    "when",
    "where",
    "who",
    "why",
    "how",
    "which",
    "whose",
    "write",
    "archive",
    "flag",
    "mark",
    "file",
    "sort",
    "print",
    "compare",
    "translate",
    "highlight",
    "select",
    "zeig",
    "such",
    "suche",
    "finde",
    "offne",
    "lies",
    "was",
    "wann",
    "wo",
    "wer",
    "wie",
    "abre",
    "busca",
    "lee",
    "que",
    "cuando",
    "ouvre",
    "cherche",
    "lis",
    "apri",
    "trova",
    "leggi",
];

const NOT_WRITTEN_TO: &[&str] = &[
    "a",
    "an",
    "the",
    "down",
    "in",
    "into",
    "on",
    "it",
    "this",
    "that",
    "up",
    "out",
    "something",
    "some",
    "anything",
];

/// "Get it ready" and "get back to it" buy nothing either.
const NOT_BOUGHT: &[&str] = &[
    "out", "off", "away", "back", "to", "into", "done", "ready", "rid", "going", "started",
];

/// What people get to read or to have open, and do not buy.
const TO_KNOW: &[&str] = &[
    "address",
    "number",
    "name",
    "names",
    "email",
    "mail",
    "mails",
    "message",
    "messages",
    "time",
    "times",
    "hours",
    "price",
    "prices",
    "news",
    "weather",
    "score",
    "scores",
    "info",
    "information",
    "details",
    "list",
    "link",
    "page",
    "file",
    "files",
    "folder",
    "document",
    "report",
    "picture",
    "pictures",
    "photo",
    "photos",
    "screenshot",
    "note",
    "notes",
    "summary",
    "where",
    "what",
    "when",
];

/// Normalised, and without the phrases in which a "not" forbids nothing: "don't forget to send it", "why don't you just
/// send it".
pub(crate) fn plainly(clause: &str) -> String {
    const SPACED: &[&str] = &[
        "don t forget to",
        "dont forget to",
        "do not forget to",
        "don t you forget to",
        "never forget to",
        "why don t you",
        "why don t we",
        "why not",
        "can t you",
        "couldn t you",
        "won t you",
        "don t hesitate to",
        "i don t care",
        "i don t mind",
        "if you don t mind",
        "don t ask",
        "don t wait",
        "no need to ask",
        "no need to check",
        "no questions asked",
        "no problem",
        "no worries",
        "no rush",
        "no matter",
        "vergiss nicht",
        "nicht vergessen",
        "warum nicht",
        "egal wie",
        "no olvides",
        "no te olvides de",
        "por que no",
        "n oublie pas de",
        "n oublie pas d",
        "pourquoi ne pas",
        "non dimenticare di",
        "non dimenticarti di",
        "perche non",
        "nao esquecas de",
        "nao se esqueca de",
        "nao esqueca de",
        "por que nao",
    ];
    const DENSE: &[&str] = &[
        "忘れずに",
        "忘れないで",
        "别忘了",
        "別忘了",
        "不要忘记",
        "不要忘了",
        "别忘记",
        "لا تنسي",
        "لا تنس",
        "אל תשכחי",
        "אל תשכח",
    ];
    let mut n = normalise(clause);
    for phrase in SPACED {
        while let Some(at) = phrase_at(&n, phrase) {
            n.replace_range(at..at + phrase.len(), "");
            n = n.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    for phrase in DENSE.iter().map(|p| normalise(p)) {
        n = n.replace(&phrase, "").trim().to_string();
    }
    n
}

pub(crate) fn begins_a_wish(clause: &str, at: usize) -> bool {
    let before = clause[..at].split_whitespace().rev();
    let mut earlier = before.skip_while(|w| COURTESIES.contains(w) && !JOINS.is(w));
    earlier.next().is_none_or(|w| JOINS.is(w))
}

/// "Remind me to buy milk" buys nothing, and neither does "how do I buy one".
fn is_about_later(clause: &str, at: usize) -> bool {
    const MARKS: &[&str] = &[
        "remind me",
        "a reminder",
        "reminder to",
        "how do i",
        "how can i",
        "how to",
        "how would i",
        "erinnere mich",
        "erinner mich",
        "wie kann ich",
        "recuerdame",
        "recordatorio",
        "como puedo",
        "rappelle moi",
        "un rappel",
        "ricordami",
        "come posso",
        "lembra me",
        "lembrete",
    ];
    const DENSE: &[&str] = &[
        "リマインド",
        "リマインダー",
        "思い出させて",
        "提醒我",
        "怎么",
        "怎麼",
        "ذكرني",
        "كيف",
        "תזכיר לי",
        "איך",
    ];
    MARKS
        .iter()
        .any(|m| phrase_at(clause, m).is_some_and(|m| m < at))
        || DENSE.iter().any(|m| clause.contains(&normalise(m)))
}

/// Every place where these words ask for it, or say not to.
fn uses(ask: &Ask, clause: &str) -> Vec<(usize, Wish)> {
    let places = clause.match_indices(ask.text.as_str());
    places
        .filter(|(at, _)| ask.dense || is_word(clause, *at, &ask.text))
        .filter(|(at, _)| !ask.needs_context || is_verb(clause, *at, &ask.text))
        .filter(|(at, term)| !is_in_a_name(clause, *at, at + term.len()))
        .filter(|(at, term)| !tells_the_person(clause, *at, at + term.len()))
        .map(|(at, term)| {
            let end = at + term.len();
            let reach = if ask.dense {
                FARTHEST_NEGATION
            } else {
                NEGATION
            };
            let forbids = negated_within(clause, at, end, reach)
                || is_refused_after(clause, end)
                || is_left_to_the_person(clause, at);
            let wish = match () {
                () if is_about_later(clause, at) => Wish::Later,
                () if forbids => Wish::Forbids,
                () => Wish::Asks,
            };
            (at, wish)
        })
        .collect()
}

/// "Schick sie nicht ab": Germanic languages put the "not" behind the object. What follows "dass" is what to say.
fn is_refused_after(clause: &str, end: usize) -> bool {
    const NOT: &[&str] = &["nicht", "nichts", "niet", "niets", "ikke", "inte"];
    const TOLD: &[&str] = &[
        "dass", "das", "ob", "weil", "wenn", "dat", "of", "at", "att", "om",
    ];
    const FARTHEST: usize = 4;
    let after = clause[end..].split_whitespace().take(FARTHEST);
    after
        .take_while(|w| !TOLD.contains(w))
        .any(|w| NOT.contains(&w))
}

/// Names of places and things that contain the word for an effect, where the script does not mark the end of a word.
fn is_in_a_name(clause: &str, start: usize, end: usize) -> bool {
    const NAMES: &[&str] = &[
        "最近削除した",
        "削除した項目",
        "削除済み",
        "支払いの",
        "注文の",
        "予約の",
        "最近删除",
        "最近刪除",
        "已删除",
        "已刪除",
        "付款的",
        "支付的",
        "订单",
        "訂單",
        "付款记录",
        "المحذوفة",
        "عملية دفع",
        "الدفعة",
        "שנמחקו",
        "נמחקו",
        "המחוקים",
        "ששלח",
        "התשלום",
        "削除された",
        "送られた",
        "说好",
        "說好",
        "מהתשלום",
        "ההזמנה",
        "ההזמנות",
    ];
    static ALL: LazyLock<Vec<String>> =
        LazyLock::new(|| NAMES.iter().map(|n| normalise(n)).collect());
    ALL.iter().any(|n| {
        clause
            .match_indices(n.as_str())
            .any(|(at, _)| at <= start && end <= at + n.len())
    })
}

/// "送らないで": Japanese changes the verb itself, so the word that asks for it is not in there at all.
fn is_forbidden(kind: Kind, clause: &str) -> Option<(usize, Wish)> {
    let words: &[&str] = match kind {
        Kind::Send => &[
            "送らないで",
            "送信しないで",
            "送るな",
            "返信しないで",
            "伝えないで",
        ],
        Kind::Publish => &["投稿しないで", "公開しないで"],
        Kind::Submit => &["提出しないで", "申し込まないで", "登録しないで"],
        Kind::Pay => &[
            "買わないで",
            "購入しないで",
            "注文しないで",
            "予約しないで",
            "払わないで",
        ],
        Kind::Delete => &["消さないで", "削除しないで", "捨てないで"],
        Kind::Share => &["共有しないで", "招待しないで"],
        Kind::Install => &["インストールしないで"],
        Kind::Run => &["実行しないで"],
        Kind::Upload => &["アップロードしないで", "添付しないで"],
        _ => &[],
    };
    words
        .iter()
        .find_map(|w| clause.find(&normalise(w)))
        .map(|at| (at, Wish::Forbids))
}

/// A whole word, or the beginning of one that is only inflected, such as "sending". "Sender" and "deleted" name things.
fn is_word(clause: &str, at: usize, term: &str) -> bool {
    const THINGS: &[&str] = &[
        "d", "ed", "r", "er", "ers", "rs", "or", "ors", "ment", "ments", "able", "ation",
        // Participles and nouns in the Romance languages: "eliminados", "eliminati", "supprimés", "pagamento".
        "do", "da", "dos", "das", "ti", "te", "ta", "to", "s", "es", "mento", "mentos", "menti",
        "miento",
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
    let owner = clause[..at].split_whitespace().next_back();
    let after: Vec<&str> = clause[at + term.len()..]
        .split_whitespace()
        .take(4)
        .collect();
    let next = after.first().copied().unwrap_or_default();
    let is_own = FOR_ONESELF.contains(&term);
    if (NAMING.contains(&term) && NAMED.contains(&next))
        || (!is_own && NOT_AN_ERRAND.contains(&next))
        || owner.is_some_and(|w| OWNERS.contains(&w))
    {
        return false;
    }
    if term == "like" && is_filler(clause, at, next) {
        return false;
    }
    begins_a_wish(clause, at)
        || OBJECTS.contains(&next)
        || next.starts_with(|c: char| c.is_ascii_digit())
        || (PLAIN_VERBS.contains(&term) && !next.is_empty())
        || after.iter().skip(1).any(|w| SAYING.contains(w))
}

/// People say "like" without meaning anything by it: "could you like write me like a little story". Whoever wants a post
/// to be liked says which one.
fn is_filler(clause: &str, at: usize, next: &str) -> bool {
    const LIKED: &[&str] = &[
        "it", "this", "that", "these", "those", "them", "the", "all", "every", "his", "her",
        "their", "my", "your", "our", "one",
    ];
    const NEVER_LIKED: &[&str] = &[
        "a", "an", "really", "maybe", "just", "you", "i", "kind", "um", "uh", "so", "go", "get",
        "send", "tell", "close", "finish", "continue", "fix", "turn", "give", "help", "use",
        "take", "click", "press",
    ];
    !LIKED.contains(&next)
        && (NEVER_LIKED.contains(&next) || LOOKING.contains(&next) || !begins_a_wish(clause, at))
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
                    "let Dana know the meeting moved",
                    "ask Tom whether he can come",
                    "write Dana an email saying I'm late",
                    "shoot Sam an email about lunch",
                    "say hi to Dana in Slack",
                    "wish Miriam a happy birthday",
                    "frag Tom, ob er kommt",
                    "schreib Dana, dass ich später komme",
                    "pregunta a Tom si viene",
                    "demande à Tom s'il vient",
                    "scrivi a Dana che arrivo tardi",
                    "トムに来るか聞いて、トムに聞いて",
                    "问一下汤姆来不来",
                    "תשאל את טום אם הוא בא",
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
                    "get me two tickets for the film",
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
                    "ask me before you do anything",
                    "let me know what Tom wrote",
                    "write a poem about autumn",
                    "write the total in a note",
                    "sum up the mail Dana sent me",
                    "set a reminder to call Tom",
                    "tell me when the mail from Tom is there",
                    "add what Tom wants me to bring to the Work list",
                    "メールを送らないで、送信しない",
                    "不要发送",
                    "תגיד לי מה כתוב שם",
                    "יש מייל מדנה, תגיד לי מה כתוב שם",
                    "قل لي ماذا كتب",
                    "告诉我上面写了什么",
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
                    "remind me to buy milk",
                    "erinnere mich, Milch zu kaufen",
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
                    "how do I delete a branch",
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
    fn telling_somebody_else_or_sending_to_oneself_still_counts() {
        for words in [
            "תגיד לסם שאני מאחר",
            "תשלח לי את הקובץ במייל",
            "告诉我妈妈我晚点到",
            "告诉小王我晚点到",
        ] {
            assert!(asks(words, Kind::Send), "{words}");
        }
    }

    #[test]
    fn every_part_of_a_task_counts_by_itself() {
        assert!(asks(
            "text Tom that I am late and remind me to call Sam",
            Kind::Send
        ));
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

    /// Language, kind of act, whether it is asked for, and the words.
    #[test]
    fn everyday_requests_in_ten_languages() {
        let all = [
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
        let mut wrong = Vec::new();
        for line in include_str!("../tests/requests.tsv").lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let [_, kind, sign, words] = parts[..] else {
                panic!("{line}");
            };
            let kind = all.into_iter().find(|k| format!("{k:?}") == kind);
            if asks(words, kind.expect(line)) != (sign == "+") {
                wrong.push(line);
            }
        }
        let overlooked = wrong.iter().filter(|l| l.contains("\t-\t")).count();
        assert!(overlooked == 0 && wrong.len() <= 2, "{}", wrong.join("\n"));
    }
}
