//! Compares what the person said with what the Mac shows, word by word.

use crate::snapshot::unbroken;
use policy::normalise;
use std::collections::HashSet;

/// Words that hold a sentence together and say nothing about its subject. Words that never turn up on screen are left
/// out anyway, so this list only has to cover what is written everywhere.
const EVERYWHERE: &str = "\
the and for with you your can are one that this from into please was its not but all new now then them they have has had \
will would could should just like some any out off get got put let how what when where which who why there here more open \
que los las del una uno por para con como esta este sus mas todo todos abre abrir \
les des une est pour avec dans sur pas mon mes ses qui tout tous plus ouvre ouvrir \
der die das den dem des ein eine einen einem und oder mit von auf ist nicht auch noch alle mein meine offne offnen \
uma dos das nos nas com seu sua mais tudo todos \
gli del della dei delle una uno per con che non piu tutto tutti apri aprire";

/// Two characters of a script without spaces already say something. Others need three letters, or two if one is a digit.
fn is_telling(word: &str) -> bool {
    let length = word.chars().count();
    let shortest = if word.chars().any(|c| c.is_ascii_digit()) {
        2
    } else {
        3
    };
    length >= shortest && !EVERYWHERE.split(' ').any(|w| w == word)
}

fn is_unspaced(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{0E00}'..='\u{0E7F}')
}

/// The words to look for one by one if nothing has them all in one piece, the longest first.
pub fn apart(query: &str) -> Vec<String> {
    const MOST: usize = 3;
    let mut words: Vec<String> = telling(query).into_iter().collect();
    words.sort_by_key(|w| (std::cmp::Reverse(w.chars().count()), w.clone()));
    words.truncate(MOST);
    words
}

/// Scripts in which words follow each other without a space, or stand behind a prefix.
pub fn joins_words(c: char) -> bool {
    is_unspaced(c) || matches!(c, '\u{0590}'..='\u{06FF}')
}

/// The words of a text that say something. Text without spaces is cut into pairs of characters.
pub fn telling(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for word in normalise(&unbroken(text)).split(' ') {
        let letters: Vec<char> = word.chars().collect();
        if letters.iter().any(|c| is_unspaced(*c)) {
            let pairs = letters
                .windows(2)
                .filter(|p| p.iter().all(|c| is_unspaced(*c)));
            out.extend(pairs.map(|p| p.iter().collect::<String>()));
        } else if is_telling(word) {
            out.insert(word.to_string());
        }
    }
    out
}

/// Whether the request has a word that begins like this, or contains this in a script that joins words.
fn begins_or_holds(words: &str, stems: &str, within: &str) -> bool {
    let normal = normalise(words);
    let mut said = normal.split(' ');
    said.any(|w| stems.split_whitespace().any(|s| w.starts_with(s)))
        || within.split_whitespace().any(|w| words.contains(w))
}

/// Whether somebody wants a thing to be selected and no more than that.
pub fn asks_to_select(words: &str) -> bool {
    begins_or_holds(
        words,
        "select highlight mark click choos pick auswahl wahl markier klick seleccion elige marca pincha choisi cliqu \
        seleziona scegli clicca evidenzia escolh",
        "選 选 クリック בחר סמן לחץ اختر حدد انقر",
    )
}

/// Whether somebody wants something to be set, and not only shown. "Switch to the next tab" and "change to the list" are
/// about what to look at.
pub fn asks_to_set(words: &str) -> bool {
    let looks = ["switch to", "change to", "turn to", "set up"];
    let normal = format!(" {} ", normalise(words));
    let normal = looks
        .iter()
        .fold(normal, |n, l| n.replace(&format!(" {l} "), " "));
    // Whole words, because "settings" and "Turner" begin with them, too.
    normal
        .split(' ')
        .any(|w| matches!(w, "set" | "turn" | "pon" | "mets"))
        || begins_or_holds(
            &normal,
            "switch chang enabl disabl activat deactivat always never einstell schalt ander aktivier activ desactiv cambia         pon apag encien allum etein mets imposta attiva disattiva cambi",
            "設定して オンに オフに 设为 設為 关闭 關閉 改成 שנה הדלק כבה غير شغل أطفئ",
        )
}

/// The number of things that these words are about, as in "3 lamps". Times, days and larger numbers mean something else.
pub fn how_many(words: &str) -> Option<u32> {
    const UNITS: &[&str] = &[
        "am",
        "pm",
        "o",
        "min",
        "mins",
        "minute",
        "minutes",
        "hour",
        "hours",
        "h",
        "uhr",
        "minuten",
        "stunden",
        "day",
        "days",
        "week",
        "weeks",
        "percent",
        "jan",
        "january",
        "feb",
        "february",
        "mar",
        "march",
        "apr",
        "april",
        "may",
        "jun",
        "june",
        "jul",
        "july",
        "aug",
        "august",
        "sep",
        "september",
        "oct",
        "october",
        "nov",
        "november",
        "dec",
        "december",
    ];
    const BEFORE: &[&str] = &[
        "at", "by", "until", "um", "bis", "las", "room", "platform", "seat", "page", "step",
    ];
    let said: Vec<&str> = words.split_whitespace().collect();
    said.iter().enumerate().find_map(|(at, w)| {
        let number: u32 = w.parse().ok().filter(|n| (2..=20).contains(n))?;
        let next = normalise(said.get(at + 1)?);
        let before = at.checked_sub(1).map(|i| normalise(said[i]));
        let is_date =
            before.is_some_and(|b| BEFORE.contains(&b.as_str()) || UNITS.contains(&b.as_str()));
        let is_word = next.chars().next().is_some_and(char::is_alphabetic);
        (is_word && !is_date && !UNITS.contains(&next.as_str())).then_some(number)
    })
}

/// Whether somebody wants a thing to be in another place, and not in both.
pub fn asks_to_move(words: &str) -> bool {
    let goes = ["go in", "goes in", "go into", "go to", "go there"];
    let normal = format!(" {} ", normalise(words));
    let is_to_go = goes.iter().any(|g| normal.contains(&format!(" {g} ")));
    let is_move = begins_or_holds(
        words,
        "move moving belong verschieb beweg mueve mover traslad deplace sposta",
        "移 העבר תעביר انقل",
    );
    (is_move || is_to_go)
        && !begins_or_holds(
            words,
            "copy copies duplicat kopier copia copie",
            "复制 複製 コピー העתק انسخ",
        )
}

/// Whether somebody wants a search and what it brings up.
pub fn asks_to_search(words: &str) -> bool {
    begins_or_holds(
        words,
        "search filter google suche busca cherch recherch cerca procur pesquis",
        "検索 探 搜 查 חפש ابحث",
    )
}

/// Whether somebody only wants to be told something, as in "what is my first meeting tomorrow?" Then the answer is all
/// there is to do, and what was on screen all along can be the proof of it.
pub fn asks_to_know(words: &str) -> bool {
    /// Such a word begins a question. "When" also begins a condition, so it needs its verb, or a question mark.
    const BEGINS: &str = "what what s whats which who who s whose where how is are does do did was were \
was welche welcher welches wer wann wo wie wieviel ist sind hat que cual cuales quien donde cuanto cuanta cuantos \
cuantas es hay quel quelle quels quelles qui ou combien est che quale quali chi dove quanto quanta quanti \
quante qual quais quem onde ha";
    const WHEN: &[&str] = &[
        "when is",
        "when s",
        "when are",
        "when does",
        "when do",
        "when did",
        "when was",
        "when will",
    ];
    /// Said before the question, or as a part of it.
    const TELL: &[&str] = &[
        "tell me",
        "let me know",
        "sag mir",
        "dime",
        "dis moi",
        "dimmi",
        "diz me",
        "do you know",
        "can you see",
        "i want to know",
        "and",
        "so",
        "hey",
        "tip",
        "ok",
        "please",
    ];
    /// In scripts that join words or put the question last.
    const WITHIN: &[&str] = &[
        "何時",
        "いつ",
        "どこ",
        "誰",
        "いくら",
        "いくつ",
        "何です",
        "何が",
        "ですか",
        "ますか",
        "教えて",
        "什么",
        "什麼",
        "哪",
        "谁",
        "誰",
        "几点",
        "幾點",
        "多少",
        "吗",
        "嗎",
        "告诉我",
        "告訴我",
    ];
    const FIRST: &[&str] = &[
        "מה", "מתי", "איפה", "מי", "כמה", "האם", "איזה", "איזו", "ما", "ماذا", "متى", "أين", "اين",
        "من", "كم", "هل", "تגיד",
    ];
    /// "Tell me" in one word.
    const TELL_WITHIN: &[&str] = &["תגיד לי", "תגידי לי", "קל لي", "قل لي", "أخبرني"];
    if policy::asks_for_a_change(words)
        || policy::asks_to_reach_others(words)
        || asks_to_set(words)
        || asks_to_move(words)
        || asks_to_select(words)
    {
        return false;
    }
    let begins = |clause: &str| {
        let normal = normalise(clause);
        let mut rest = normal.as_str();
        while let Some(next) = TELL
            .iter()
            .find_map(|t| rest.strip_prefix(t)?.strip_prefix(' '))
        {
            rest = next;
        }
        let first = rest.split(' ').next().unwrap_or_default();
        if ["what about", "how about"]
            .iter()
            .any(|p| rest.starts_with(p))
        {
            // Something they propose.
            return false;
        }
        let is_asked = matches!(first, "cuando" | "quand" | "quando") && words.contains('?');
        is_asked
            || BEGINS.split_whitespace().any(|b| b == first)
            || FIRST.contains(&first)
            || WHEN.iter().any(|w| rest.starts_with(w))
    };
    words.split([',', '.', ';', '،', '。']).any(begins)
        || WITHIN.iter().chain(TELL_WITHIN).any(|w| words.contains(w))
}

/// Whether words that come in the middle of a task put something in the place of what was asked before, as in "no, the
/// other one". "And also" adds to it.
pub fn replaces(words: &str) -> bool {
    const INSTEAD: &str = "instead other another rather wrong meant mean actually undo \
stattdessen lieber falsch andere anderen anderes otro otra mejor autre plutot altro altra invece outro outra";
    let normal = normalise(words);
    policy::rules_something_out(words)
        || normal
            .split(' ')
            .any(|w| INSTEAD.split(' ').any(|i| i == w))
}

/// The same word, or a form of it: "invoice" and "invoices", or an Arabic or Hebrew word behind its prefix.
pub fn same(a: &str, b: &str) -> bool {
    const STEM: usize = 4;
    const ENDING: usize = 3;
    if a == b {
        return true;
    }
    if a.chars().chain(b.chars()).any(|c| c.is_ascii_digit()) {
        return false;
    }
    let shared = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let (la, lb) = (a.chars().count(), b.chars().count());
    let inflected = shared >= STEM.min(la).min(lb).max(3) && la.max(lb) - shared <= ENDING;
    let has_prefixes = |w: &str| w.chars().any(|c| ('\u{0590}'..='\u{06FF}').contains(&c));
    let prefixed = has_prefixes(a) && la.min(lb) >= 3 && (a.ends_with(b) || b.ends_with(a));
    inflected && la.min(lb) >= STEM || prefixed
}

/// The last word of every file name with its ending, as "report" in "Q3 report.pdf".
fn files(words: &str) -> impl Iterator<Item = String> + '_ {
    const ENDINGS: &[&str] = &[
        "pdf", "csv", "txt", "md", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "key",
        "pages", "numbers", "png", "jpg", "jpeg", "heic", "gif", "svg", "mov", "mp4", "mp3", "wav",
        "m4a", "zip", "dmg", "html", "json",
    ];
    words.split_whitespace().filter_map(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        let (stem, ending) = w.rsplit_once('.')?;
        let is_file = ENDINGS.contains(&ending.to_lowercase().as_str());
        let stem = normalise(stem);
        let last = stem.rsplit(' ').next().filter(|_| is_file)?;
        (!last.is_empty()).then(|| last.to_string())
    })
}

/// Numbers, codes and file names that the person gave, which have to turn up again exactly. Short numbers are left out,
/// because "3 pm" may be written as 15:00.
pub fn exact(words: &str) -> HashSet<String> {
    const SHORTEST: usize = 3;
    let said = normalise(words);
    let digits = |w: &&str| w.chars().filter(char::is_ascii_digit).count() >= SHORTEST;
    let mut out: HashSet<String> = said.split(' ').filter(digits).map(str::to_string).collect();
    out.extend(files(words));
    out.extend(
        spoken_numbers(&said)
            .into_iter()
            .map(|n| n.to_string())
            .filter(|n| n.len() >= 2),
    );
    out
}

/// A name that the person gave to something they want, as in "a note called Haifa trip with the code".
#[derive(Debug, PartialEq, Eq)]
pub struct Given {
    /// What they said from the name on. Nobody can tell where it ends.
    from_here: String,
    /// The part that is the name for certain.
    pub at_least: String,
}

impl Given {
    /// Whether a title is this name, and not longer or shorter than it can be.
    pub fn is(&self, title: &str) -> bool {
        let title = normalise(title);
        let starts =
            |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with(' '));
        starts(&self.from_here, &title) && starts(&title, &self.at_least)
    }
}

/// Names that come after words such as "called". Only what is written like a name counts.
pub fn given_names(words: &str) -> Vec<Given> {
    const CALLED: &[&str] = &[
        "called", "named", "titled", "namens", "genannt", "llamada", "llamado", "llamalo",
        "appele", "appelee", "nomme", "intitule", "chiamata", "chiamato", "chamada", "chamado",
    ];
    const LINKS: &[&str] = &[
        "to", "at", "of", "the", "and", "for", "de", "du", "la", "von", "und", "fur", "y", "e",
        "da", "di",
    ];
    let said: Vec<&str> = words.split_whitespace().collect();
    let own: Vec<String> = said.iter().map(|w| normalise(w)).collect();
    let is_capital = |w: &str| {
        let first = w
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .chars()
            .next();
        first.is_some_and(|c| c.is_uppercase() || c.is_numeric())
    };
    let ends = |w: &str| w.ends_with([',', '.', ';', ':', '!', '?', '"', '”', '“']);
    let mut out = Vec::new();
    for at in 0..said.len() {
        let is_call = CALLED.contains(&own[at].as_str());
        let calls_it = at > 0
            && matches!(
                (own[at - 1].as_str(), own[at].as_str()),
                ("call" | "name" | "title", "it")
            );
        let start = at + 1;
        if !(is_call || calls_it)
            || ends(said[at])
            || !said.get(start).is_some_and(|w| is_capital(w))
        {
            continue;
        }
        let clause = said[start..]
            .iter()
            .position(|w| ends(w))
            .map_or(said.len(), |i| start + i + 1);
        // In "Notes for Lee" the small word belongs to the name.
        let mut last = start;
        for i in start + 1..clause {
            let is_link = LINKS.contains(&own[i].as_str());
            if is_capital(said[i]) {
                last = i;
            } else if !is_link || i > last + 1 {
                break;
            }
        }
        out.push(Given {
            from_here: own[start..clause].join(" "),
            at_least: own[start..=last].join(" "),
        });
    }
    out
}

/// A code that somebody spelled out, such as "zero zero four two". `None` if there is none.
pub fn spoken_digits(said: &str) -> Option<String> {
    const DIGITS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    const SHORTEST: usize = 3;
    let mut code = String::new();
    for w in normalise(said).split(' ').chain([""]) {
        if let Some(d) = DIGITS.iter().position(|x| *x == w) {
            code.push_str(&d.to_string());
        } else if code.len() >= SHORTEST {
            return Some(code);
        } else {
            code.clear();
        }
    }
    None
}

/// English numbers in words, as some speech recognisers write them: "a hundred and twenty eight".
fn spoken_numbers(said: &str) -> Vec<u32> {
    const ONES: &[&str] = &[
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: &[&str] = &[
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let at = |list: &[&str], w: &str| list.iter().position(|x| *x == w).map(|i| i as u32);
    let mut found = Vec::new();
    // Thousands that are complete, and the part below them.
    let (mut total, mut part, mut begun) = (0u32, 0u32, false);
    for w in said.split(' ').chain([""]) {
        let one = at(ONES, w);
        let ten = at(TENS, w).map(|n| 20 + 10 * n);
        // A year: "twenty twenty seven", "twenty twelve", "nineteen eighty four". With other numbers it may be a time.
        let is_year = |n: u32| match part {
            20 => (10..=20).contains(&n),
            18 | 19 => n >= 60,
            _ => false,
        };
        if let Some(n) = one.or(ten).filter(|n| begun && total == 0 && is_year(*n)) {
            part = part * 100 + n;
        } else if let Some(n) = one
            .filter(|n| *n < 10 || part % 100 == 0)
            .filter(|_| part % 10 == 0 && (part % 100 == 0 || part % 100 >= 20))
        {
            part += n;
        } else if let Some(n) = ten.filter(|_| part % 100 == 0) {
            part += n;
        } else if w == "hundred" && part < 10 {
            part = part.max(1) * 100;
        } else if w == "thousand" && part > 0 && total == 0 {
            (total, part) = (part * 1000, 0);
        } else if w == "and" && begun {
            continue;
        } else {
            if begun {
                found.push(total + part);
            }
            total = 0;
            // This word may begin the next number.
            let first = at(ONES, w).or_else(|| at(TENS, w).map(|n| 20 + 10 * n));
            begun = first.is_some();
            part = first.unwrap_or_default();
            continue;
        }
        begun = true;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_something_is_told_from_looking_at_it() {
        for words in [
            "set the scroll bars to always",
            "turn on dark mode",
            "schalte Bluetooth aus",
            "把蓝牙设为关闭",
        ] {
            assert!(asks_to_set(words), "{words}");
        }
        for words in [
            "open the Wi-Fi settings",
            "switch to the next tab",
            "show me Turner's note",
            "read the page",
        ] {
            assert!(!asks_to_set(words), "{words}");
        }
    }

    #[test]
    fn a_question_is_told_from_something_to_do() {
        for words in [
            "what's my first meeting tomorrow?",
            "tell me how much the invoice is",
            "when is the dentist",
            "hey tip, who sent the last mail",
            "is Bluetooth on?",
            "wie viel kostet der Kessel",
            "dime cuánto cuesta",
            "quel est le prix de la bouilloire ?",
            "מה הפגישה הראשונה מחר?",
            "תגיד לי מה הדבר הראשון שיש לי מחר ביומן",
            "אה, מתי מתחיל לי מחר, מה הפגישה הראשונה",
            "明日の最初の予定は何ですか",
            "كم سعر الغلاية؟",
        ] {
            assert!(asks_to_know(words), "{words}");
        }
        for words in [
            "open the October invoice",
            "delete whatever is in the Trash, is that ok?",
            "turn on Bluetooth",
            "when the download is done, open it",
            "tell Dana what time works",
            "send Sam the file, what was it called",
            "cuando termine la descarga, avísame",
            "what about Bluetooth",
            "move the haircut to Friday",
            "make a note",
            "que el jueves me va bien, dile a Dana",
        ] {
            assert!(!asks_to_know(words), "{words}");
        }
    }

    #[test]
    fn words_are_compared_by_their_stem() {
        for (a, b) in [
            ("invoice", "invoices"),
            ("archive", "archived"),
            ("rechnung", "rechnungen"),
            ("حذف", "احذف"),
            ("קטלוג", "הקטלוג"),
        ] {
            assert!(same(a, b) && same(b, a), "{a} {b}");
        }
        for (a, b) in [
            ("card", "cart"),
            ("2026", "2027"),
            ("sam", "samira"),
            ("milk", "eggs"),
        ] {
            assert!(!same(a, b) && !same(b, a), "{a} {b}");
        }
    }

    #[test]
    fn filler_says_nothing_and_unspaced_text_is_cut() {
        let words = telling("Can you open the Q3 report for me, please");
        assert_eq!(words, ["q3", "report"].map(String::from).into());
        assert!(telling("牛乳を買う").contains("牛乳"));
    }

    #[test]
    fn a_number_of_things_is_told_from_times_and_days() {
        assert_eq!(how_many("Add 3 lamps, green, to the basket"), Some(3));
        for none in [
            "at 3 pm",
            "on 14 March",
            "for 15 minutes",
            "a lamp",
            "128 lamps",
            "seat 12 please",
            "Q3 numbers",
        ] {
            assert_eq!(how_many(none), None, "{none}");
        }
    }

    #[test]
    fn a_name_that_was_given_is_exact() {
        let is = |request: &str, title: &str| {
            let names = given_names(request);
            assert_eq!(names.len(), 1, "{request}");
            names[0].is(title)
        };
        let party = "put it in the calendar, call it Party at Lee, with the address";
        assert!(is(party, "Party at Lee") && !is(party, "Party"));
        assert!(!is(party, "Party at Lee with the address"));
        assert!(!is(party, "Party at Lee, 12 Harbour Street"));
        let list = "a note called Garden list with roses and a hedge";
        assert!(is(list, "Garden list") && is(list, "garden"));
        assert!(!is(list, "Garden list roses") && !is(list, "List"));
        let year = "make a folder called March 2027 inside Documents";
        assert!(is(year, "March 2027") && !is(year, "March 2027 copy"));
        for none in [
            "i called sam",
            "call it a day",
            "what is it called?",
            "a mail to Sam",
        ] {
            assert!(given_names(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn a_code_that_was_spelled_out_is_found_in_digits() {
        let code = |s: &str| spoken_digits(s);
        assert_eq!(
            code("the scan, zero zero four two, please").as_deref(),
            Some("0042")
        );
        assert_eq!(code("ends in seven one nine").as_deref(), Some("719"));
        assert_eq!(code("one or two of them"), None);
    }

    #[test]
    fn a_correction_is_told_from_an_addition() {
        for w in [
            "no, the red one",
            "make it five instead",
            "nein, der andere",
            "不是这个",
        ] {
            assert!(replaces(w), "{w}");
        }
        for w in ["and also the red one", "make it quick", "danke, und Brot"] {
            assert!(!replaces(w), "{w}");
        }
    }

    #[test]
    fn a_file_name_has_to_turn_up_as_well() {
        let all = |s: &str| exact(s).into_iter().collect::<Vec<_>>();
        assert_eq!(all("select participants.csv, please"), ["participants"]);
        assert_eq!(all("attach \"Q3 report.pdf\"."), ["report"]);
        assert!(all("look at railways.example at 3.30").is_empty());
    }

    #[test]
    fn numbers_are_found_as_digits_and_as_words() {
        let all = |s: &str| {
            let mut v: Vec<_> = exact(s).into_iter().collect();
            v.sort();
            v
        };
        assert_eq!(all("128 times 37"), ["128"]);
        assert_eq!(
            all("a hundred and twenty eight times thirty seven"),
            ["128", "37"]
        );
        assert_eq!(all("two thousand and twelve"), ["2012"]);
        assert_eq!(all("the budget for twenty twenty-seven"), ["2027"]);
        assert_eq!(
            all("twenty twenty two, and twenty twelve"),
            ["2012", "2022"]
        );
        assert_eq!(all("the summer of nineteen eighty four"), ["1984"]);
        assert_eq!(all("at nineteen thirty"), ["19", "30"], "a time");
        assert_eq!(all("a hundred and twelve"), ["112"]);
        assert_eq!(all("scan0042 and HX-48213-K"), ["48213", "scan0042"]);
        assert_eq!(all("at 3 pm for a while"), Vec::<String>::new());
        assert_eq!(all("one of them"), Vec::<String>::new());
    }
}
