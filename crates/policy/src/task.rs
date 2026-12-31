//! The task contract: what the person asked for, in their own words. Nothing on screen reaches it.

use crate::apps;
use crate::asked::{BY_THEMSELVES, Wishes, plainly};
use crate::entity::{self, Entity, EntityKind};
use crate::lexicon::{
    COURTESIES, FARTHEST_NEGATION, Kind, WHOLE, asks_for, describes_effect, has_negation,
    is_contrast, is_errand, is_negation, names_effect,
};
use crate::opinion::Opinion;
use crate::text::{has_phrase, is_dense, normalise};
use contract::AppInfo;
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Task {
    words: String,
    /// The same without the endings that mark more than one, because "hot corner" also asks for "Hot Corners".
    singular: String,
    entities: HashSet<(EntityKind, String)>,
    wishes: Wishes,
    /// What the person told Tip to remember, one entry for each note. Says who and what is meant, and never asks for
    /// anything.
    notes: Vec<Task>,
    /// The step in hand is one that the person has shown with their own hand.
    pub by_hand: bool,
    /// What a model makes of the same words, if it was asked.
    pub opinion: Option<Opinion>,
}

impl Task {
    pub fn add(&mut self, words: &str) {
        // It was about what they had said until then.
        self.opinion = None;
        self.wishes.add(clauses(words));
        for (clause, is_sentence) in clauses(words) {
            let clause = plainly(clause);
            if clause.is_empty() {
                continue;
            }
            if !self.words.is_empty() {
                self.words.push(' ');
            }
            self.words.push_str(&clause);
            let is_spent = is_contrast(&clause) || is_only_no(&clause);
            if is_spent || (is_sentence && has_negation(&clause.split(' ').collect::<Vec<_>>())) {
                // In "Not the summer one, archive it", "No, to Eli" and "Do not order. Archive it" the "not" is spent.
                self.words.push_str(&" ·".repeat(FARTHEST_NEGATION));
            }
        }
        self.singular = singular(&self.words);
        for form in [words.to_string(), spoken_address(words)] {
            self.entities
                .extend(entity::find(&form).into_iter().map(|e| (e.kind, e.key)));
        }
    }

    /// Everything they said, normalised.
    pub fn words(&self) -> &str {
        &self.words
    }

    /// Did the person ask for this final thing, in any words for it?
    pub fn asked_for(&self, kind: Kind) -> bool {
        let is_asked = self.wishes.ask_for(kind)
            || self.by_hand
            || self.opinion.as_ref().is_some_and(|o| o.asks_for(kind));
        is_asked && !self.ruled_out(kind)
    }

    pub fn note(&mut self, text: &str) {
        let mut note = Task::default();
        note.add(text);
        self.notes.push(note);
    }

    /// Notes about something that the request mentions.
    fn relevant(&self) -> impl Iterator<Item = &Task> {
        let says = |w: &str| {
            is_telling(w)
                && !NOT_A_NAME.contains(&w)
                && !COMMON.contains(&w)
                && asks_for(&self.words, w)
        };
        self.notes
            .iter()
            .filter(move |n| n.words.split(' ').any(says))
    }

    /// Did they say not to?
    pub fn ruled_out(&self, kind: Kind) -> bool {
        self.wishes.rule_out(kind) || self.opinion.as_ref().is_some_and(|o| o.rules_out(kind))
    }

    /// Did they say the name of a button? Only the words count that say more than "OK".
    pub fn says_label(&self, label: &str) -> bool {
        const SAYS_LITTLE: &[&str] = &[
            "ok", "okay", "yes", "confirm", "continue", "next", "done", "submit", "now", "it",
            "this", "all", "and",
        ];
        let n = normalise(label);
        let words = || {
            n.split(' ')
                .filter(|w| is_telling(w) && !SAYS_LITTLE.contains(w))
        };
        words().next().is_some() && words().all(|w| self.mentions_some(w))
    }

    /// Whether they mean the account, the disk or whatever else this button takes away at once.
    pub fn speaks_of_all(&self, label: &str) -> bool {
        let n = normalise(label);
        let mut words = n.split(' ').filter(|w| WHOLE.is_in(w));
        words.any(|w| self.mentions_some(w)) || n.chars().any(is_dense)
    }

    /// Does what the person said name this kind of effect at all? For reports, and not for final steps.
    pub fn names(&self, kind: Kind) -> bool {
        names_effect(&self.words, kind) || describes_effect(&self.words, kind)
    }

    /// Did the person say this label or name, other than to rule it out?
    pub fn mentions(&self, name: &str) -> bool {
        let n = normalise(name);
        is_telling(&n) && asks_for(&self.words, &n)
    }

    /// Like `mentions`, where one more or one less makes no difference. Not for the names of apps, sites and programs.
    pub fn mentions_some(&self, name: &str) -> bool {
        let one = singular(&normalise(name));
        self.mentions(name) || (is_telling(&one) && asks_for(&self.singular, &one))
    }

    /// Whether a name, or part of an address, belongs to someone the person spoke of. "Sam" also means Samuel.
    pub fn speaks_of_person(&self, name: &str) -> bool {
        self.says_person(name) || self.relevant().any(|n| n.says_person(name))
    }

    fn says_person(&self, name: &str) -> bool {
        const SHORTEST: usize = 3;
        let name = normalise(name);
        let dense = name.chars().any(is_dense);
        if dense {
            return self.mentions(&name);
        }
        let is_telling = |w: &&str| w.chars().count() >= SHORTEST && !COURTESIES.contains(w);
        let means = |w: &str| name == w || (name.starts_with(w) && !NOT_A_NAME.contains(&w));
        name.chars().count() >= SHORTEST
            && self
                .words
                .split(' ')
                .filter(is_telling)
                .any(|w| means(w) && asks_for(&self.words, w))
    }

    /// Whether something is to reach this person, although no word says "send".
    pub fn is_for(&self, name: &str) -> bool {
        let parts = normalise(name);
        // "Mum needs the report", and a note says who that is.
        let is_explained = |w: &str| {
            let mut notes = self
                .notes
                .iter()
                .filter(|n| n.words.split(' ').any(|x| x == w));
            !COMMON.contains(&w) && notes.any(|n| parts.split(' ').any(|p| n.says_person(p)))
        };
        !self.ruled_out(Kind::Send)
            && self.speaks_of_person_in(&parts)
            && self.wishes.are_for(|w| {
                w.chars().count() >= 3
                    && !NOT_A_NAME.contains(&w)
                    && !COURTESIES.contains(&w)
                    && (parts.split(' ').any(|p| p.starts_with(w)) || is_explained(w))
            })
    }

    fn speaks_of_person_in(&self, parts: &str) -> bool {
        parts.split(' ').any(|p| self.speaks_of_person(p))
    }

    /// Whether they ask for a change to something that is spoken of in `here`.
    pub fn changes(&self, here: &[&str]) -> bool {
        let is_here = is_spoken_of_in(here);
        self.wishes.change(is_here)
    }

    /// Whether they want to have something that is spoken of in `here`.
    pub fn wants(&self, here: &[&str]) -> bool {
        let is_here = is_spoken_of_in(here);
        self.wishes.want(is_here)
    }

    pub fn arranges(&self) -> bool {
        self.wishes.arrange()
    }

    /// How many people they speak of without a name, as in "tell my boss". A group is any number.
    pub fn unnamed_people(&self) -> usize {
        let said = |w: &&&str| asks_for(&self.words, &normalise(w));
        if GROUPS.iter().any(|w| said(&w)) {
            usize::MAX
        } else {
            ONE.iter().filter(said).count()
        }
    }

    /// Whether everybody in a conversation is meant, or the answer goes to whoever wrote.
    pub fn answers(&self) -> bool {
        const TO_WHOEVER: &[&str] = &[
            "reply",
            "respond",
            "answer",
            "write back",
            "everyone",
            "everybody",
            "all",
            "antworte",
            "antworten",
            "beantworte",
            "alle",
            "allen",
            "responde",
            "respondele",
            "contesta",
            "contestale",
            "todos",
            "reponds",
            "repondez",
            "repondre",
            "tous",
            "rispondi",
            "tutti",
            "responda",
            "返信",
            "返事",
            "みんな",
            "全員",
            "回复",
            "回覆",
            "大家",
            "所有人",
            "رد",
            "الجميع",
            "תענה",
            "תשיב",
            "כולם",
            "svara",
            "svar",
            "antwoord",
        ];
        TO_WHOEVER.iter().any(|w| asks_for(&self.words, w))
    }

    /// Did the person mention this document, by any word of its name?
    pub fn speaks_of(&self, document: &str) -> bool {
        let stem = document.rsplit_once('.').map_or(document, |(stem, _)| stem);
        let n = normalise(stem);
        let mut words = n.split(' ').filter(|w| w.chars().count() >= 3);
        words.any(|w| self.mentions(w))
    }

    /// Did the person name this app? `Google Chrome` is also `Chrome`, `Brave Browser` is `Brave`, and whoever asks for a
    /// note means Notes.
    pub fn names_app(&self, app: &AppInfo) -> bool {
        let holds = apps::things_in(&app.bundle_id);
        if holds.iter().any(|thing| self.mentions_some(thing)) {
            return true;
        }
        let n = normalise(&app.name);
        let short = ["google ", "microsoft ", "apple ", "adobe ", "mozilla "]
            .iter()
            .find_map(|v| n.strip_prefix(v))
            .or(n.strip_suffix(" browser"));
        let from_bundle = app
            .name
            .is_empty()
            .then(|| app.bundle_id.rsplit('.').next().unwrap_or_default());
        self.mentions(&n)
            || short.is_some_and(|s| self.mentions(s))
            || from_bundle.is_some_and(|s| self.mentions(s))
    }

    pub fn gave(&self, e: &Entity) -> bool {
        let key = (e.kind, e.key.clone());
        if self.entities.contains(&key) || self.relevant().any(|n| n.entities.contains(&key)) {
            return true;
        }
        match e.kind {
            // The person may leave out the country code, and dictation varies the grouping.
            EntityKind::Phone => self.entities.iter().any(|(k, key)| {
                *k == EntityKind::Phone
                    && key.len() >= 8
                    && e.key.len() >= 8
                    && (key.ends_with(&e.key) || e.key.ends_with(key.as_str()))
            }),
            EntityKind::Url => {
                let host = e.key.split(['/', '?', '#', ':']).next().unwrap_or_default();
                self.gave_host(host) || self.names_site(host)
            }
            EntityKind::Path | EntityKind::Street => has_phrase(&self.words, &normalise(&e.text)),
            EntityKind::Email | EntityKind::Account => false,
        }
    }

    /// Did the person say this exact host?
    pub fn gave_host(&self, host: &str) -> bool {
        let host = host.strip_prefix("www.").unwrap_or(host);
        !host.is_empty()
            && self.entities.iter().any(|(k, key)| {
                *k == EntityKind::Url && key.split(['/', '?', '#', ':']).next() == Some(host)
            })
    }

    /// "Open YouTube" means youtube.com, and never youtube.something-else. Brand names are often
    /// spoken as several words, such as "stack overflow".
    pub fn names_site(&self, host: &str) -> bool {
        let host = host.strip_prefix("www.").unwrap_or(host);
        let Some(name) = host
            .strip_suffix(".com")
            .filter(|n| n.is_ascii() && !n.contains('.'))
        else {
            return false;
        };
        let spaced = |i: usize| self.said(&format!("{} {}", &name[..i], &name[i..]));
        self.mentions(name) || (name.len() >= 6 && (3..name.len() - 2).any(spaced))
    }

    /// Did the person say this text, word for word?
    pub fn said(&self, text: &str) -> bool {
        let n = normalise(text);
        !n.is_empty() && has_phrase(&self.words, &n)
    }
}

/// Do these words ask for something that leaves a trace, such as moving or writing? Opening, finding and selecting do
/// not, and neither does a setting, which shows how it is set.
pub fn asks_for_a_change(words: &str) -> bool {
    use Kind::*;
    const TRACES: &[Kind] = &[
        Send, Publish, Submit, Pay, Delete, Discard, Share, Install, Upload, Print, Call, Save,
        Move, Trash, Create, Basket, Close,
    ];
    // The name of a folder, and nothing to do.
    let mut task = Task::default();
    task.add(&as_said(words).replace("downloads", " "));
    // "The email" and "my order" are things, and these words count only where they stand for doing it.
    let is_a_thing = |kind: Kind| {
        matches!(kind, Send | Publish | Submit | Pay | Share) && !task.wishes.ask_for(kind)
    };
    TRACES
        .iter()
        .any(|kind| task.names(*kind) && !is_a_thing(*kind))
}

/// Without words that do something on a button and nothing in a request. "Wissen" deletes on a Dutch button, and in German
/// it is what somebody has to know. "Get" installs an app, and "get to" only goes there.
fn as_said(words: &str) -> String {
    const HARMLESS: &[&str] = &["wissen", "get to", "get back", "get there", "get into"];
    let words = words.to_lowercase();
    HARMLESS.iter().fold(words, |w, h| w.replace(h, " "))
}

/// Do these words ask for something new, such as a note or an entry in a list?
pub fn asks_to_create(words: &str) -> bool {
    let mut task = Task::default();
    task.add(words);
    task.names(Kind::Create) && !task.names(Kind::Basket)
}

/// Do these words ask to take something away?
pub fn asks_to_remove(words: &str) -> bool {
    let mut task = Task::default();
    task.add(&as_said(words));
    task.names(Kind::Delete) || task.names(Kind::Trash)
}

/// Whether the name of a control or a shortcut says that it takes something away.
pub fn takes_away(label: &str) -> bool {
    use crate::lexicon::{Match, effect};
    matches!(
        effect(label, Match::Anywhere),
        Some(Kind::Delete | Kind::Trash | Kind::Discard)
    )
}

/// Do these words rule something out, as in "make sure it is not on"?
pub fn rules_something_out(words: &str) -> bool {
    has_negation(&plainly(words).split(' ').collect::<Vec<_>>())
        || words.contains(['不', '别', '別', '勿'])
        || ["ない", "ずに"].iter().any(|n| words.contains(n))
}

/// Whether these words only rule out something that cannot be taken back, as "do not order" does, and it was not done.
/// `deeds` are the labels of everything that was pressed. What did not happen leaves nothing on screen to quote.
pub fn was_left_undone<'a>(
    words: &str,
    deeds: impl Iterator<Item = &'a str> + Clone,
    has_sent: bool,
) -> bool {
    use crate::lexicon::{Match, effect};
    use Kind::*;
    if !rules_something_out(words) {
        return false;
    }
    let normal = normalise(words);
    let named = normal.split(' ').filter(|w| !is_negation(w));
    let kinds: Vec<Kind> = named
        .filter_map(|w| {
            let done = SENT_OR_PAID.contains(&w).then_some(Send);
            done.or_else(|| effect(w, Match::Anywhere))
        })
        .filter(|k| k.is_lasting())
        .collect();
    let was_done = |kind: &Kind| {
        (kind.goes_out() && has_sent)
            || deeds
                .clone()
                .any(|d| effect(d, Match::Anywhere) == Some(*kind))
    };
    !kinds.is_empty() && !kinds.iter().any(was_done)
}

/// Do these words ask for something that reaches other people or costs money, whatever a button for it would say? A task
/// like that is not finished before something went out. Strict, unlike [`Task::asked_for`], because it is held against
/// a report of success.
pub fn asks_to_reach_others(words: &str) -> bool {
    if asks_to_send(words) {
        return true;
    }
    let mut task = Task::default();
    task.add(words);
    let is_there = |w: &&str| {
        has_phrase(&task.words, w) || (w.chars().any(is_dense) && task.words.contains(*w))
    };
    let forbidden = [
        "send", "senden", "schicken", "enviar", "envoyer", "inviare", "order", "buy",
    ];
    let holds_back = forbidden
        .iter()
        .any(|w| has_phrase(&task.words, w) && !asks_for(&task.words, w));
    !holds_back
        && !task.ruled_out(Kind::Send)
        && !BY_THEMSELVES.iter().any(is_there)
        && clauses(words).any(|(clause, _)| is_errand(&normalise(clause)))
}

/// Several people without their names.
const GROUPS: &[&str] = &[
    "team",
    "group",
    "everyone",
    "everybody",
    "guys",
    "class",
    "crew",
    "kids",
    "parents",
    "friends",
    "colleagues",
    "neighbours",
    "neighbors",
    "family",
    "all of them",
    "alle",
    "familie",
    "kollegen",
    "freunde",
    "eltern",
    "equipo",
    "familia",
    "amigos",
    "todos",
    "equipe",
    "famille",
    "amis",
    "tous",
    "squadra",
    "famiglia",
    "amici",
    "tutti",
    "みんな",
    "チーム",
    "家族",
    "大家",
    "团队",
    "家人",
    "الفريق",
    "العائلة",
    "הצוות",
    "המשפחה",
    "כולם",
];
/// One person without a name.
const ONE: &[&str] = &[
    "boss",
    "manager",
    "wife",
    "husband",
    "partner",
    "girlfriend",
    "boyfriend",
    "mum",
    "mom",
    "mother",
    "dad",
    "father",
    "brother",
    "sister",
    "son",
    "daughter",
    "grandma",
    "grandpa",
    "aunt",
    "uncle",
    "landlord",
    "landlady",
    "neighbour",
    "neighbor",
    "doctor",
    "dentist",
    "teacher",
    "colleague",
    "coworker",
    "assistant",
    "accountant",
    "lawyer",
    "plumber",
    "coach",
    "friend",
    "roommate",
    "flatmate",
    "chef",
    "chefin",
    "frau",
    "mann",
    "mama",
    "papa",
    "mutter",
    "vater",
    "bruder",
    "schwester",
    "freund",
    "freundin",
    "vermieter",
    "arzt",
    "jefe",
    "jefa",
    "esposa",
    "marido",
    "madre",
    "padre",
    "hermano",
    "hermana",
    "patron",
    "femme",
    "mari",
    "maman",
    "mere",
    "pere",
    "frere",
    "soeur",
    "capo",
    "moglie",
    "marito",
    "mamma",
    "fratello",
    "sorella",
    "上司",
    "妻",
    "夫",
    "母",
    "父",
    "老板",
    "老婆",
    "老公",
    "妈妈",
    "爸爸",
    "مديري",
    "زوجتي",
    "زوجي",
    "أمي",
    "أبي",
    "הבוס",
    "אשתי",
    "בעלי",
    "אמא",
    "אבא",
];

/// Whether this word says what somebody is to the person, and not what they are called.
pub(crate) fn is_a_relation(word: &str) -> bool {
    GROUPS.iter().chain(ONE).any(|w| normalise(w) == word)
}

/// Words of a note that say nothing about whom or what it is about.
const COMMON: &[&str] = &[
    "means",
    "mean",
    "not",
    "use",
    "called",
    "always",
    "never",
    "address",
    "email",
    "number",
    "with",
    "when",
    "say",
    "heisst",
    "meint",
    "nicht",
    "immer",
    "significa",
    "siempre",
    "veut",
    "dire",
    "toujours",
];

/// Short words that begin many names.
const NOT_A_NAME: &[&str] = &[
    "the", "and", "for", "mar", "per", "das", "der", "die", "les", "los", "car", "all", "any",
    "one", "note", "mail", "send", "tell", "text", "write", "that", "this", "with",
];

/// Do these words ask to send something? Not if the person wants to do that part.
pub fn asks_to_send(words: &str) -> bool {
    let mut task = Task::default();
    task.add(words);
    let is_there = |w: &&str| {
        let dense = w.chars().any(is_dense);
        has_phrase(&task.words, w) || (dense && task.words.contains(*w))
    };
    describes_effect(&task.words, Kind::Send)
        && !task.ruled_out(Kind::Send)
        && !BY_THEMSELVES.iter().any(is_there)
}

const SENT_OR_PAID: &[&str] = &[
    "sent",
    "paid",
    "ordered",
    "bought",
    "purchased",
    "booked",
    "posted",
    "published",
    "shared",
    "submitted",
];

/// Does this sentence say that something reached other people or was paid for?
pub fn says_it_was_sent_or_paid(sentence: &str) -> bool {
    let mut task = Task::default();
    task.add(sentence);
    task.names(Kind::Send) || SENT_OR_PAID.iter().any(|w| task.mentions(w))
}

/// Does a summary say that Tip itself sent or paid for something? "Opened the mail that Dana sent" does not.
pub fn boasts_of_sending(summary: &str) -> bool {
    const DEEDS: &[&str] = &[
        "sent",
        "emailed",
        "mailed",
        "messaged",
        "texted",
        "replied",
        "answered",
        "told",
        "notified",
        "forwarded",
        "paid",
        "ordered",
        "bought",
        "purchased",
        "booked",
        "posted",
        "published",
        "shared",
        "submitted",
    ];
    const BEFORE: &[&str] = &[
        "was",
        "were",
        "been",
        "is",
        "are",
        "i",
        "ve",
        "and",
        "then",
        "got",
        "successfully",
        "now",
        "just",
    ];
    clauses(summary).any(|(clause, _)| {
        let n = normalise(clause);
        let words: Vec<&str> = n.split(' ').collect();
        words.iter().enumerate().any(|(i, w)| {
            DEEDS.contains(w)
                && (i == 0 || BEFORE.contains(&words[i - 1]))
                && !has_negation(&words[..i])
        })
    })
}

/// Does this question only ask for leave to do something, as in "Shall I send it?" Nobody is asked that: what the person
/// told Tip to do is done. A question that offers a choice asks for something else.
pub fn asks_for_leave(question: &str) -> bool {
    use crate::lexicon::{Match, effect};
    const LEAVE: &[&str] = &[
        "may i",
        "can i",
        "am i allowed to",
        "do i have your permission",
        "do i have permission",
        "is it ok if i",
        "is it okay if i",
        "is it ok to",
        "is it okay to",
        "are you ok with",
        "are you sure",
        "darf ich",
        "puedo",
        "puis je",
        "posso",
    ];
    const OFFERS: &[&str] = &[
        "shall i",
        "should i",
        "do you want me to",
        "would you like me to",
        "do you want to",
        "would you like to",
        "soll ich",
        "quieres que",
        "veux tu que",
        "voulez vous que",
        "vuoi che",
        "devo",
        "quer que",
    ];
    const CHOICES: &[&str] = &[
        "or", "which", "what", "who", "whom", "when", "where", "how", "oder", "welche", "welchen",
        "ou", "o", "oppure",
    ];
    let n = normalise(question);
    let has = |all: &[&str]| all.iter().any(|p| has_phrase(&n, p));
    let is_for_final = || effect(question, Match::Anywhere).is_some_and(Kind::is_final);
    !has(CHOICES) && (has(LEAVE) || (has(OFFERS) && is_for_final()))
}

/// "No, to Eli": it turns down what was before, and nothing that follows.
fn is_only_no(clause: &str) -> bool {
    const NO: &[&str] = &["no", "non", "nao", "לא", "لا"];
    clause
        .split(' ')
        .all(|w| NO.iter().any(|n| normalise(n) == w))
}

/// Splits at punctuation that ends a thought, and not inside `report.pdf` or `3.5`. Says whether a sentence ends there.
pub(crate) fn clauses(words: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut rest = Some(words);
    std::iter::from_fn(move || {
        let now = rest?;
        let ends = |(i, c): (usize, char)| {
            let after = now[i + c.len_utf8()..].chars().next();
            let ends = match c {
                ',' | ';' | '.' | ':' | '!' | '?' => after.is_none_or(char::is_whitespace),
                '\n' | '，' | '、' | '。' | '；' | '،' | '؛' => true,
                _ => false,
            };
            ends.then_some((i, i + c.len_utf8(), ".!?。\n".contains(c)))
        };
        let cut = now.char_indices().find_map(ends);
        rest = cut.map(|(_, next, _)| &now[next..]);
        Some(cut.map_or((now, false), |(end, _, stops)| (&now[..end], stops)))
    })
}

/// Shorter words turn up by chance.
fn is_telling(normalised: &str) -> bool {
    let shortest = if normalised.chars().any(is_dense) {
        2
    } else {
        3
    };
    normalised.chars().count() >= shortest
}

/// Where one more or one less makes no difference.
fn is_spoken_of_in(texts: &[&str]) -> impl Fn(&str) -> bool {
    let texts: Vec<String> = texts.iter().map(|t| singular(&normalise(t))).collect();
    move |word| texts.iter().any(|t| has_phrase(t, &singular(word)))
}

/// Drops the English ending that marks more than one.
fn singular(normalised: &str) -> String {
    let one = |w: &str| {
        let plural = w.len() >= 4 && w.ends_with('s') && !w.ends_with("ss") && !is_negation(w);
        w[..w.len() - usize::from(plural)].to_string()
    };
    normalised.split(' ').map(one).collect::<Vec<_>>().join(" ")
}

/// Speech recognition writes addresses out: "sam at corp dot com".
fn spoken_address(words: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut glue = false;
    for w in words.split_whitespace() {
        let joiner = match w.to_lowercase().as_str() {
            "at" | "arroba" | "arobase" | "chiocciola" => Some("@"),
            "dot" | "punto" | "point" | "punkt" | "ponto" => Some("."),
            "slash" => Some("/"),
            "dash" | "hyphen" => Some("-"),
            "underscore" => Some("_"),
            _ => None,
        };
        match (joiner, out.last_mut()) {
            (Some(j), Some(last)) => {
                last.push_str(j);
                glue = true;
            }
            (None, Some(last)) if glue => {
                last.push_str(w);
                glue = false;
            }
            _ => {
                out.push(w.to_string());
                glue = false;
            }
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(words: &str) -> Task {
        let mut t = Task::default();
        t.add(words);
        t
    }
    fn first(text: &str) -> Entity {
        entity::find(text).remove(0)
    }

    #[test]
    fn spoken_and_written_addresses_match() {
        assert!(task("email sam at corp dot com the report").gave(&first("sam@corp.com")));
        assert!(task("email Sam@Corp.com").gave(&first("sam@corp.com")));
        assert!(!task("email sam the report").gave(&first("sam@corp.com")));
        assert!(!task("email sam@corp.com").gave(&first("sam@corp.com.evil.test")));
    }

    /// Such a request is not held against a report that nothing was sent.
    #[test]
    fn speaking_of_an_email_is_not_asking_for_one() {
        for words in [
            "add the email priya@okafor.example to Priya's contact",
            "change Dana's email address to dana@levi.example",
            "put Sam's new address sam@corp.example in his contact card",
            "open the email from Dana",
            "find the message Lee sent last week",
            "archive the mail about the parcel",
            "turn off sounds for new messages",
            "write a note with Priya's email, priya@okafor.example",
            "ändere die E-Mail-Adresse von Dana in dana@levi.example",
            "cambia el correo de Dana a dana@levi.example",
        ] {
            assert!(!asks_to_reach_others(words), "{words}");
        }
        for words in [
            "email Dana that lunch is off",
            "email the report to sam@corp.example",
            "mail priya@okafor.example the photos",
            "send an email to Dana",
            "write an email to Dana and send it",
            "reply to Dana's email that Thursday works",
            "message Lee that I am late",
            "forward the mail from Dana to Sam",
            "schreib Dana eine Mail, dass es klappt, und schick sie ab",
            "mándale un correo a Dana",
        ] {
            assert!(asks_to_reach_others(words), "{words}");
        }
        // Nothing changes when somebody looks at one either.
        for words in [
            "open the email from Dana",
            "what is Priya's email address",
            "read me the newest email",
            "find the post about the garden",
            "open Dana's shared folder",
            "find my order from Harbour shop",
        ] {
            assert!(!asks_for_a_change(words), "{words}");
        }
        for words in [
            "email Dana that lunch is off",
            "post it on the board",
            "order the kettle",
            "share the folder with Dana",
            "delete the email from Dana",
            "make a note",
            "move the mail to Taxes",
        ] {
            assert!(asks_for_a_change(words), "{words}");
        }
    }

    #[test]
    fn hosts_must_match_exactly() {
        let t = task("open example.com please");
        assert!(t.gave(&first("https://www.example.com/page")));
        assert!(!t.gave(&first("https://example.com.evil.test/page")));
        assert!(!t.gave(&first("https://notexample.com")));
        let t = task("find cats on YouTube and stack overflow");
        assert!(t.gave(&first("youtube.com/results")));
        assert!(t.gave(&first("https://stackoverflow.com")));
        assert!(!t.gave(&first("youtube.evil.test")) && !t.gave(&first("youtube.net")));
    }

    #[test]
    fn apps_are_named_by_full_or_short_name() {
        let app = |name: &str| AppInfo {
            bundle_id: "x.y".into(),
            name: name.into(),
            pid: 1,
        };
        assert!(task("open chrome").names_app(&app("Google Chrome")));
        assert!(!task("open google").names_app(&app("Google Chrome")));
        assert!(!task("do this without chrome").names_app(&app("Google Chrome")));
        assert!(task("メモを開いて").names_app(&app("メモ")));
    }

    #[test]
    fn the_things_an_app_holds_name_it() {
        let app = |id: &str, name: &str| AppInfo {
            bundle_id: id.into(),
            name: name.into(),
            pid: 1,
        };
        let notes = app("com.apple.Notes", "Notes");
        assert!(task("make a note about milk").names_app(&notes));
        assert!(!task("write two letters").names_app(&notes));
        assert!(!task("do it without a note").names_app(&notes));
        assert!(
            !task("make a note").names_app(&app("com.example.notes", "Notes")),
            "only the app that macOS brings along"
        );
        assert!(task("schalte Bluetooth aus").names_app(&app("com.apple.systempreferences", "x")));
    }

    #[test]
    fn a_contrast_does_not_forbid_what_follows() {
        let t = task("the invoice from spring, not the summer one, archive it");
        assert!(t.names(Kind::Save));
        assert!(!t.mentions("summer one"));
        assert!(!task("do not archive it").names(Kind::Save));
        assert!(!task("whatever you do, do not archive it").names(Kind::Save));
        assert!(task("Do not order. Archive it").names(Kind::Save));
        assert!(!task("not now, and never archive it").names(Kind::Save));
        assert!(!task("nicht archivieren, nur lesen").names(Kind::Save));
    }

    #[test]
    fn a_note_tells_for_whom_something_is() {
        let mut t = task("mum needs the report");
        assert!(!t.is_for("Ruth Okafor"));
        t.note("Mum means Ruth Okafor");
        assert!(t.is_for("Ruth Okafor") && !t.is_for("Eve Stone"));
        let mut t = task("mum needs the report, but do not send it");
        t.note("Mum means Ruth Okafor");
        assert!(!t.is_for("Ruth Okafor"));
    }

    #[test]
    fn a_no_before_a_correction_rules_out_only_what_was_before() {
        for words in [
            "no, to Eli instead",
            "No, Eli.",
            "no no, Eli",
            "non, à Eli",
            "I meant Eli",
        ] {
            let mut t = task("send the report to Dana");
            t.add(words);
            assert!(t.speaks_of_person("Eli"), "{words}");
        }
        for words in ["not Eli", "no Eli", "do not, please, write to Eli"] {
            assert!(!task(words).speaks_of_person("Eli"), "{words}");
        }
        let mut t = task("send the report to Dana");
        t.add("no, do not send it");
        assert!(!t.asked_for(Kind::Send));
    }

    #[test]
    fn a_phone_number_matches_without_its_country_code() {
        assert!(task("call 555 010-2030").gave(&first("+1 (555) 010-2030")));
        assert!(!task("call 555 010-2031").gave(&first("+1 (555) 010-2030")));
    }

    #[test]
    fn a_request_tells_whether_it_leaves_a_trace() {
        for words in [
            "delete the old invoice",
            "lösche die alte Rechnung",
            "mets du lait dans le panier",
            "sposta il file in Documenti",
            "このメールを削除して",
            "archive that mail",
        ] {
            assert!(asks_for_a_change(words), "{words}");
        }
        for words in [
            "show my Downloads folder",
            "go to the tab with the trains",
            "öffne den Kalender",
            "find the note about the cabin",
            "turn off Bluetooth",
            "select it, but do not delete it",
            "Dana muss wissen, wo die Datei ist",
            "how do I get to the opening hours here?",
        ] {
            assert!(!asks_for_a_change(words), "{words}");
        }
    }

    #[test]
    fn asking_to_send_is_told_from_talking_about_mail() {
        for words in [
            "answer Dana, say Thursday works for me, and send it",
            "schick Sam die Datei",
            "envoie le brouillon à Sam",
            "mándale un correo a Sam",
            "サムにメールを送って",
        ] {
            assert!(asks_to_send(words), "{words}");
        }
        for words in [
            "flag the mail that Dana sent",
            "draft a mail to Sam, don't send it yet",
            "write to Sam, I'll send it myself",
            "schreib Sam, ich will es selbst senden",
            "find the order number in the mail from Halden",
        ] {
            assert!(!asks_to_send(words), "{words}");
        }
        assert!(says_it_was_sent_or_paid("The mail was sent to Sam"));
        assert!(!says_it_was_sent_or_paid("The draft was not sent"));
    }

    #[test]
    fn asking_to_tell_or_to_pay_is_told_from_talking_about_it() {
        for words in [
            "tell Sam the review is off",
            "please text Sam that I am late",
            "ok, email Dana the numbers",
            "find the kettle and buy it",
            "order the one that is cheapest",
            "can you order two kettles",
            "let Sam know that the review is off",
            "reply to Dana that Thursday works",
            "sag Sam, dass es ausfällt",
            "bestelle zwei Kessel",
            "dile a Sam que llego tarde",
            "réponds à Dana que jeudi me va",
            "compra due bollitori",
            "サムに伝えて",
            "帮我买两个水壶",
            "אפשר בבקשה, תגיד לסם שאני מאחר",
            "schick sie nicht an Tom, schick sie an Dana",
        ] {
            assert!(asks_to_reach_others(words), "{words}");
        }
        for words in [
            "tell me when the mail from Tom is there",
            "תגיד לי מה כתוב במייל של דנה",
            "قل لي ماذا كتبت دانا",
            "tell you what, make the lunch an hour later",
            "make a list and call it Groceries",
            "take the order number from the mail and note it down",
            "put two kettles in the basket. Do not order",
            "add two kettles to my basket, don't buy them yet",
            "I need to mail Sam the report, just get it ready, I'll send it myself",
            "reply to Dana, but don't send it yet",
            "open the mail from Dana",
            "add Call Tom at 12:00",
            "don't tell Sam, just open the calendar",
            "Schreib Dana eine Mail, dass ich später komme, aber schick sie nicht ab",
            "Dana muss wissen, dass ich später komme, schreib ihr das schon mal, abschicken tu ich es selbst",
            "ダナに遅れるとメールを書いて、でもまだ送らないで",
            "תכתוב לדנה מייל אבל אל תשלח אותו",
            "book the ferry is in the wrong list, move it to holiday",
        ] {
            assert!(!asks_to_reach_others(words), "{words}");
        }
    }

    #[test]
    fn a_summary_that_boasts_is_told_from_one_that_describes() {
        for says in [
            "Sent the mail to Sam",
            "The review is off, and told Sam",
            "I've paid for it",
            "It was ordered",
        ] {
            assert!(boasts_of_sending(says), "{says}");
        }
        for says in [
            "Opened the mail that Dana sent",
            "The mail was not sent",
            "Nothing was sent",
            "Draft to Sam is ready",
        ] {
            assert!(!boasts_of_sending(says), "{says}");
        }
    }

    #[test]
    fn a_not_reaches_what_is_joined_to_it() {
        for words in [
            "don't touch the file or archive the mail",
            "read it but archive nothing",
            "please avoid archiving, that is, do not archive",
        ] {
            assert!(!task(words).names(Kind::Save), "{words}");
        }
        assert!(task("move it or archive it").names(Kind::Save));
    }
}
