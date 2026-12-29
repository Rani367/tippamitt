//! The task contract: what the person asked for, in their own words. Nothing on screen reaches it.

use crate::apps;
use crate::entity::{self, Entity, EntityKind};
use crate::lexicon::{
    FARTHEST_NEGATION, Kind, asks_for, describes_effect, is_contrast, is_errand, is_negation,
    names_effect,
};
use crate::text::{has_phrase, is_dense, normalise};
use contract::{
    AppInfo,
    ui::{Approval, Risk},
};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Task {
    words: String,
    /// The same without the endings that mark more than one, because "hot corner" also asks for "Hot Corners".
    singular: String,
    entities: HashSet<(EntityKind, String)>,
}

impl Task {
    pub fn add(&mut self, words: &str) {
        for (clause, is_sentence) in clauses(words) {
            let clause = normalise(clause);
            if clause.is_empty() {
                continue;
            }
            if !self.words.is_empty() {
                self.words.push(' ');
            }
            self.words.push_str(&clause);
            if is_contrast(&clause) || (is_sentence && clause.split(' ').any(is_negation)) {
                // In "Not the summer one, archive it" and "Do not order. Archive it" the "not" is spent.
                self.words.push_str(&" ·".repeat(FARTHEST_NEGATION));
            }
        }
        self.singular = singular(&self.words);
        for form in [words.to_string(), spoken_address(words)] {
            self.entities
                .extend(entity::find(&form).into_iter().map(|e| (e.kind, e.key)));
        }
    }

    /// Did the person ask for this kind of effect?
    pub fn names(&self, kind: Kind) -> bool {
        self.names_in_so_many_words(kind) || describes_effect(&self.words, kind)
    }

    /// Only with a word that a button for it would show. On a web page, "Create" may order a server.
    pub fn names_in_so_many_words(&self, kind: Kind) -> bool {
        names_effect(&self.words, kind)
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

    /// Is this text what the person asked to have entered? Most of its words have to be theirs. `None` if it holds no
    /// words at all, as a time or an amount.
    pub fn asked_to_enter(&self, text: &str) -> Option<bool> {
        let n = normalise(text);
        if n.chars().any(is_dense) {
            return Some(self.mentions(&n));
        }
        let speaks = |w: &&str| w.chars().count() >= 3 && !w.chars().any(|c| c.is_ascii_digit());
        let words: Vec<&str> = n.split(' ').filter(speaks).collect();
        let theirs = words.iter().filter(|w| self.mentions_some(w)).count();
        (!words.is_empty()).then_some(theirs * 2 >= words.len())
    }

    /// Did the person mention this document, by any word of its name?
    pub fn speaks_of(&self, document: &str) -> bool {
        let stem = document.rsplit_once('.').map_or(document, |(stem, _)| stem);
        let n = normalise(stem);
        let mut words = n.split(' ').filter(|w| w.chars().count() >= 2);
        words.any(|w| self.said(w))
    }

    /// Did the person name this app? `Google Chrome` is also `Chrome`, and whoever asks for a note means Notes.
    pub fn names_app(&self, app: &AppInfo) -> bool {
        let holds = apps::things_in(&app.bundle_id);
        if holds.iter().any(|thing| self.mentions_some(thing)) {
            return true;
        }
        let n = normalise(&app.name);
        let short = ["google ", "microsoft ", "apple ", "adobe ", "mozilla "]
            .iter()
            .find_map(|v| n.strip_prefix(v));
        let from_bundle = app
            .name
            .is_empty()
            .then(|| app.bundle_id.rsplit('.').next().unwrap_or_default());
        self.mentions(&n)
            || short.is_some_and(|s| self.mentions(s))
            || from_bundle.is_some_and(|s| self.mentions(s))
    }

    pub fn gave(&self, e: &Entity) -> bool {
        if self.entities.contains(&(e.kind, e.key.clone())) {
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
        Move, Trash, Create, Basket, Attach, Close,
    ];
    // The name of a folder, and nothing to do.
    let mut task = Task::default();
    task.add(&words.to_lowercase().replace("downloads", " "));
    TRACES.iter().any(|kind| task.names(*kind))
}

/// Whether what this card asks for may reach other people or cost money. Deleting also needs a card, and sends nothing.
/// Neither does writing an address into a draft, nor opening a page that the screen suggested.
pub fn reaches_others(card: &Approval) -> bool {
    use Kind::*;
    const GOES_OUT: &[Kind] = &[Send, Publish, Submit, Pay, Share, Upload, Call];
    let is_named = GOES_OUT.iter().any(|k| k.verb() == card.verb);
    let may_be = matches!(card.verb.as_str(), "Click" | "Press" | "Choose")
        && card.reason == Unclear.reason();
    card.risk >= Risk::External && (is_named || may_be)
}

/// Do these words ask to take something away?
pub fn asks_to_remove(words: &str) -> bool {
    let mut task = Task::default();
    task.add(words);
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
    normalise(words).split(' ').any(is_negation)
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
        .filter(|k| k.risk() >= Risk::External)
        .collect();
    let was_done = |kind: &Kind| {
        let goes_out = matches!(kind, Send | Publish | Submit | Pay | Share | Upload | Call);
        (goes_out && has_sent)
            || deeds
                .clone()
                .any(|d| effect(d, Match::Anywhere) == Some(*kind))
    };
    !kinds.is_empty() && !kinds.iter().any(was_done)
}

/// Do these words ask for something that reaches other people or costs money, whatever a button for it would say? Such a
/// thing is not done before the person has agreed to a card for it.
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
        && !BY_THEMSELVES.iter().any(is_there)
        && clauses(words).any(|(clause, _)| is_errand(&normalise(clause)))
}

const BY_THEMSELVES: &[&str] = &[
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

/// Do these words ask to send something? Not if the person wants to do that part.
pub fn asks_to_send(words: &str) -> bool {
    let mut task = Task::default();
    task.add(words);
    let is_there = |w: &&str| {
        let dense = w.chars().any(is_dense);
        has_phrase(&task.words, w) || (dense && task.words.contains(*w))
    };
    describes_effect(&task.words, Kind::Send) && !BY_THEMSELVES.iter().any(is_there)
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

/// Does this sentence say that something reached other people or was paid for? None of that happens without a card.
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
                && !words[..i].iter().any(|w| is_negation(w))
        })
    })
}

/// Splits at punctuation that ends a thought, and not inside `report.pdf` or `3.5`. Says whether a sentence ends there.
fn clauses(words: &str) -> impl Iterator<Item = (&str, bool)> {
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
    fn entered_text_is_theirs_if_most_of_its_words_are() {
        let t = task("put dentist in my calendar, tomorrow, 15:00 to 15:45");
        let asked = |text: &str| t.asked_to_enter(text);
        assert_eq!(asked("Dentist tomorrow at 3pm for 45 minutes"), Some(true));
        assert_eq!(asked("Pay the attacker tomorrow"), Some(false));
        assert_eq!(asked("15:00"), None);
        assert_eq!(asked(""), None);
        assert_eq!(
            task("メモに牛乳と書いて").asked_to_enter("牛乳"),
            Some(true)
        );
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
        ] {
            assert!(asks_to_reach_others(words), "{words}");
        }
        for words in [
            "tell me when the mail from Tom is there",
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
    fn only_a_card_for_something_that_goes_out_counts_as_sending() {
        let card = |verb: &str, reason: &str| Approval {
            id: "a1".into(),
            risk: Risk::External,
            app: "Mail".into(),
            verb: verb.into(),
            target: "x".into(),
            details: vec![],
            reason: reason.into(),
            from_screen: None,
        };
        for kind in [
            Kind::Send,
            Kind::Pay,
            Kind::Submit,
            Kind::Publish,
            Kind::Share,
        ] {
            assert!(reaches_others(&card(kind.verb(), kind.reason())));
        }
        assert!(reaches_others(&card("Click", Kind::Unclear.reason())));
        for (verb, reason) in [
            ("Type", "This text came from the screen, not from you."),
            ("Open", "This site was suggested by the screen, not by you."),
            (
                "Click",
                "This site was suggested by the screen, not by you.",
            ),
            ("Delete", Kind::Delete.reason()),
            ("Accept terms", Kind::Accept.reason()),
        ] {
            assert!(!reaches_others(&card(verb, reason)), "{verb}");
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
