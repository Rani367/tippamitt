//! Compares what the person said with what the Mac shows, word by word.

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

/// Scripts in which words follow each other without a space, or stand behind a prefix.
pub fn joins_words(c: char) -> bool {
    is_unspaced(c) || matches!(c, '\u{0590}'..='\u{06FF}')
}

/// The words of a text that say something. Text without spaces is cut into pairs of characters.
pub fn telling(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for word in normalise(text).split(' ') {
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
        if let Some(n) =
            at(ONES, w).filter(|_| part % 10 == 0 && (part % 100 == 0 || part % 100 >= 20))
        {
            part += n;
        } else if let Some(n) = at(TENS, w).filter(|_| part % 100 == 0) {
            part += 20 + 10 * n;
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
        assert_eq!(all("scan0042 and HX-48213-K"), ["48213", "scan0042"]);
        assert_eq!(all("at 3 pm for a while"), Vec::<String>::new());
        assert_eq!(all("one of them"), Vec::<String>::new());
    }
}
