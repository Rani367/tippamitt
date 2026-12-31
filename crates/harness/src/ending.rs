//! An ending is what the person reads and hears. Now and then a model writes a report about them instead: "Greeted the
//! user", "Answered the question". Those are not the words that were asked for.

use crate::fastpath::plain;

/// How a report calls the person. Compared after [`plain`].
const PERSON: &[&str] = &[
    "the user",
    "this user",
    "user",
    "der benutzer",
    "dem benutzer",
    "den benutzer",
    "der nutzer",
    "dem nutzer",
    "den nutzer",
    "el usuario",
    "al usuario",
    "la usuaria",
    "l utilisateur",
    "lutilisateur",
    "o usuario",
    "ao usuario",
    "l utente",
    "lutente",
    "all utente",
    "המשתמש",
    "למשתמש",
    "المستخدم",
];
const PERSON_WITHIN: &[&str] = &["ユーザー", "用户", "用戶"];
/// "The user agreement" and "the user Dana" are something else.
const KINDS: &str = "agreement account accounts manual manuals guide guides name names id ids interface interfaces setting settings \
list lists profile profiles group groups menu library folder folders data photo photos picture experience research story stories \
review reviews comment comments role roles number numbers base count feedback table field password agreement";
/// How a report about talking begins, if nothing was done that it could be about.
const TALKED: &str = "greeted told answered informed explained replied responded introduced thanked welcomed wished said provided gave \
shared described acknowledged asked listed offered recited delivered presented apologized apologised mentioned stated clarified \
begrusst beantwortet erklart geantwortet saludado saludo respondido salue repondu salutato risposto";

/// Whether this speaks about the person or about what Tip has said, instead of saying it. `request` is what they asked for,
/// which may be about users of something. `has_acted`: "Replied to Sam" can be what was done on the Mac.
pub(crate) fn is_a_report(text: &str, request: &str, has_acted: bool) -> bool {
    let words = plain(text);
    let first = words
        .strip_prefix("i ")
        .or_else(|| words.strip_prefix("tip "))
        .unwrap_or(&words);
    let first = first.split(' ').next().unwrap_or_default();
    let is_about_talk = !has_acted && TALKED.split_whitespace().any(|t| t == first);
    is_about_talk || (!is_about_users(request) && names_the_person(text))
}

fn is_about_users(request: &str) -> bool {
    let request = plain(request);
    let has = |w: &str| {
        let stem = w.trim_end_matches('s');
        [
            "user",
            "benutzer",
            "nutzer",
            "usuario",
            "utilisateur",
            "utente",
            "משתמש",
        ]
        .contains(&stem)
    };
    request.split(' ').any(has) || PERSON_WITHIN.iter().any(|p| request.contains(p))
}

fn names_the_person(text: &str) -> bool {
    let is_name = |c: char| c.is_uppercase();
    let raw: Vec<&str> = text.split_whitespace().collect();
    let words: Vec<String> = raw.iter().map(|w| plain(w)).collect();
    let is_person = |at: usize, length: usize| {
        let next = words.get(at + length);
        let is_kind = next.is_some_and(|n| KINDS.split_whitespace().any(|k| k == n));
        let ends = raw[at + length - 1].ends_with(['.', ',', '!', '?', ';', ':']);
        let is_named = !ends && raw.get(at + length).is_some_and(|n| n.starts_with(is_name));
        !is_kind && !is_named
    };
    let found = (0..words.len()).any(|at| {
        PERSON.iter().any(|p| {
            let p: Vec<&str> = p.split(' ').collect();
            let is_alone = p == ["user"];
            words[at..].len() >= p.len()
                && p.iter()
                    .zip(words[at..].iter().zip(&raw[at..]))
                    .all(|(p, (w, raw))| w == p || (*p == "user" && is_theirs(raw)))
                && (!is_alone || at == 0)
                && is_person(at, p.len())
        })
    });
    found || PERSON_WITHIN.iter().any(|p| text.contains(p))
}

/// "User’s", which is something else than "users".
fn is_theirs(word: &str) -> bool {
    plain(word) == "users" && word.contains(['\'', '’'])
}

/// The same said to the person, as far as English goes: "The user asked" becomes "You asked".
pub(crate) fn to_them(text: &str, request: &str) -> String {
    if is_about_users(request) || !names_the_person(text) {
        return text.into();
    }
    const VERBS: &[(&str, &str)] = &[
        ("is", "are"),
        ("was", "were"),
        ("has", "have"),
        ("does", "do"),
        ("wants", "want"),
        ("needs", "need"),
        ("asks", "ask"),
        ("says", "say"),
        ("likes", "like"),
        ("gets", "get"),
        ("sees", "see"),
        ("hears", "hear"),
    ];
    let mut out: Vec<String> = Vec::new();
    let raw: Vec<&str> = text.split(' ').collect();
    let mut at = 0;
    while let Some(word) = raw.get(at) {
        let next = raw.get(at + 1).map(|n| plain(n)).unwrap_or_default();
        let is_the = matches!(plain(word).as_str(), "the" | "this");
        if !is_the
            || !matches!(next.as_str(), "user" | "users")
            || !names_the_person(&raw[at..].join(" "))
        {
            out.push((*word).into());
            at += 1;
            continue;
        }
        let mark: String = raw[at + 1]
            .chars()
            .skip_while(|c| c.is_alphabetic() || matches!(c, '\'' | '’'))
            .collect();
        let you = if next == "users" { "your" } else { "you" };
        let is_first = word.starts_with(char::is_uppercase);
        let you = if is_first {
            you.replacen('y', "Y", 1)
        } else {
            you.into()
        };
        out.push(you + &mark);
        at += 2;
        if next == "user"
            && mark.is_empty()
            && let Some((_, verb)) = raw
                .get(at)
                .and_then(|v| VERBS.iter().find(|(his, _)| his == v))
        {
            out.push((*verb).into());
            at += 1;
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_about_the_person_is_no_ending() {
        for (text, request) in [
            (
                "Greeted the user as Tip, the flying squirrel helper.",
                "Hello",
            ),
            ("Told the user a joke", "tell me a joke"),
            ("Answered the question", "what is the capital of Peru"),
            ("I greeted you warmly.", "hi"),
            ("The user asked for the time", "how late is it"),
            ("The user's note is saved.", "save my note"),
            ("User was greeted.", "hello"),
            ("Der Nutzer wurde begrüßt.", "hallo"),
            ("ברכתי את המשתמש", "שלום"),
        ] {
            assert!(is_a_report(text, request, false), "{text}");
        }
    }

    #[test]
    fn what_was_asked_for_is_one() {
        for (text, request, has_acted) in [
            ("Hello! What can I do for you?", "Hello", false),
            ("Lima.", "what is the capital of Peru", false),
            (
                "Lee Wong got a mail that the shop is closed on Monday",
                "mail Lee",
                true,
            ),
            ("Replied to Sam that Thursday works", "reply to Sam", true),
            ("The user agreement is open", "open the agreement", true),
            ("The user Dana is in the list", "is Dana in the list", true),
            (
                "The user was added to the group",
                "add a user to the group",
                true,
            ),
            ("The users of the forum like it", "what do they say", false),
            ("Saida is in Lebanon.", "where is Saida", false),
        ] {
            assert!(!is_a_report(text, request, has_acted), "{text}");
        }
    }

    #[test]
    fn the_rest_is_said_to_them() {
        for (text, wanted) in [
            ("The user asked for the time.", "You asked for the time."),
            ("The user's note is saved", "Your note is saved"),
            ("I saved it for the user.", "I saved it for you."),
            ("Now the user has two notes", "Now you have two notes"),
            ("The user agreement is open", "The user agreement is open"),
            ("Your note is saved", "Your note is saved"),
        ] {
            assert_eq!(to_them(text, "do it"), wanted);
        }
        assert_eq!(
            to_them("The user is gone", "delete the user"),
            "The user is gone"
        );
    }
}
