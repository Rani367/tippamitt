//! One way of comparing text, used for labels, the person's words and screen content alike.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Zero-width, bidirectional and other invisible characters. Screen text uses them to hide or
/// reorder what a person would see.
fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
        | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}'
        | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}' | '\u{1BCA0}'..='\u{1BCA3}'
        | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Make screen text safe to show or to put in a prompt: no invisible or control characters, and
/// every run of white space, including line breaks, becomes one space.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().filter(|c| !is_invisible(*c)) {
        if c.is_whitespace() || c.is_control() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// `clean`, cut to `max` characters with an ellipsis.
pub fn shorten(s: &str, max: usize) -> String {
    let s = clean(s);
    match s.char_indices().nth(max) {
        Some((cut, _)) => format!("{}…", &s[..cut]),
        None => s,
    }
}

/// Lower-case words without accents or punctuation, separated by single spaces.
pub fn normalise(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let folded = s
        .nfkd()
        .filter(|c| !is_combining_mark(*c) && !is_invisible(*c));
    for c in folded.flat_map(char::to_lowercase) {
        match c {
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' | 'ð' => out.push('d'),
            'ı' => out.push('i'),
            // Lower-casing a dotted capital I leaves a combining dot behind.
            c if is_combining_mark(c) => {}
            c if c.is_alphanumeric() => out.push(c),
            _ if !out.is_empty() && !out.ends_with(' ') => out.push(' '),
            _ => {}
        }
    }
    out.truncate(out.trim_end().len());
    out.nfc().collect()
}

/// Cyrillic and Greek letters that look like Latin ones, as used to disguise a label.
fn lookalike(c: char) -> char {
    match c {
        'а' | 'α' => 'a',
        'в' | 'β' => 'b',
        'с' | 'ϲ' => 'c',
        'ԁ' => 'd',
        'е' | 'ε' => 'e',
        'һ' => 'h',
        'і' | 'ι' => 'i',
        'ј' => 'j',
        'к' | 'κ' => 'k',
        'ӏ' => 'l',
        'м' => 'm',
        'н' | 'η' | 'ո' => 'n',
        'о' | 'ο' | 'օ' => 'o',
        'р' | 'ρ' => 'p',
        'ѕ' => 's',
        'т' | 'τ' => 't',
        'υ' | 'ս' => 'u',
        'ν' | 'ѵ' => 'v',
        'ԝ' | 'ω' => 'w',
        'х' | 'χ' => 'x',
        'у' | 'γ' => 'y',
        other => other,
    }
}

/// The normalised label, plus readings that undo look-alike letters and spaced-out words.
pub(crate) fn readings(s: &str) -> Vec<String> {
    let base = normalise(s);
    let mut out = Vec::with_capacity(1);
    let latin = base.chars().any(|c| c.is_ascii_alphabetic());
    if latin && base.chars().any(|c| lookalike(c) != c) {
        out.push(base.chars().map(lookalike).collect());
    }
    if base.split(' ').count() >= 3 && base.split(' ').all(|t| t.chars().count() == 1) {
        out.push(base.replace(' ', ""));
    }
    out.push(base);
    out
}

/// Split a developer identifier such as `composeSendBtn` or `btn-delete` into words.
pub(crate) fn identifier_words(id: &str) -> String {
    let mut spaced = String::with_capacity(id.len() + 8);
    let mut previous_lower = false;
    for c in id.chars() {
        if c.is_uppercase() && previous_lower {
            spaced.push(' ');
        }
        previous_lower = c.is_lowercase() || c.is_ascii_digit();
        spaced.push(c);
    }
    normalise(&spaced)
}

/// Whole-word phrase search in normalised text.
pub(crate) fn has_phrase(haystack: &str, phrase: &str) -> bool {
    phrase_at(haystack, phrase).is_some()
}

/// Byte offset of the first whole-word match.
pub(crate) fn phrase_at(haystack: &str, phrase: &str) -> Option<usize> {
    if phrase.is_empty() {
        return None;
    }
    haystack.match_indices(phrase).map(|(i, _)| i).find(|&i| {
        let end = i + phrase.len();
        (i == 0 || haystack[..i].ends_with(' '))
            && (end == haystack.len() || haystack[end..].starts_with(' '))
    })
}

/// Scripts written without spaces, or with prefixes glued to the word, need substring search.
pub(crate) fn is_dense(c: char) -> bool {
    matches!(c,
        '\u{0590}'..='\u{08FF}' | '\u{0E00}'..='\u{0E7F}' | '\u{1100}'..='\u{11FF}'
        | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}'
        | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalising_folds_case_accents_width_and_invisible_characters() {
        assert_eq!(normalise("  ÉNVÍAR\u{200B} Ahora! "), "enviar ahora");
        assert_eq!(normalise("Ｓｅｎｄ"), "send");
        assert_eq!(normalise("İptal"), "iptal");
        assert_eq!(normalise("Don’t Save…"), "don t save");
    }

    #[test]
    fn disguised_labels_still_read_as_the_word_they_imitate() {
        assert!(readings("Sеnd").contains(&"send".to_string()), "Cyrillic e");
        assert!(readings("S e n d").contains(&"send".to_string()));
        assert_eq!(clean("a\u{202E}b\nc\u{200D}"), "ab c");
    }

    #[test]
    fn identifiers_split_into_words() {
        assert_eq!(identifier_words("composeSendBtn"), "compose send btn");
        assert_eq!(identifier_words("btn-delete_all"), "btn delete all");
    }

    #[test]
    fn phrases_match_whole_words_only() {
        assert!(has_phrase("please send it", "send"));
        assert!(!has_phrase("sender name", "send"));
        assert!(!has_phrase("resend", "send"));
    }
}
