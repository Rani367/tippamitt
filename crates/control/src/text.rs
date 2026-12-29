//! Names and values from other apps, made safe to show on one line.

/// Longest element name kept.
pub(crate) const MAX_NAME: usize = 160;
/// Longest value kept in a snapshot.
pub(crate) const MAX_VALUE: usize = 2000;

/// Invisible characters that can make a label read differently from what it contains. Zero-width
/// joiners are kept, because emoji and several scripts need them.
fn is_deceptive(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{E0000}'..='\u{E007F}')
}

/// One line, single spaces, no control or direction-override characters.
pub(crate) fn line(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut length = 0;
    for word in s.split(|c: char| c.is_whitespace() || c.is_control()) {
        let word: String = word.chars().filter(|c| !is_deceptive(*c)).collect();
        if word.is_empty() {
            continue;
        }
        if length > 0 {
            out.push(' ');
            length += 1;
        }
        for c in word.chars() {
            if length >= max {
                return out.trim_end().to_owned();
            }
            out.push(c);
            length += 1;
        }
    }
    out
}

/// Keeps line breaks, because they are part of what the person wrote.
pub(crate) fn value(s: &str) -> String {
    s.chars()
        .filter(|c| !is_deceptive(*c) && (!c.is_control() || matches!(c, '\n' | '\t')))
        .take(MAX_VALUE)
        .collect()
}

/// For comparing labels: case, spacing and a trailing ellipsis do not matter.
pub(crate) fn fold(s: &str) -> String {
    line(s, usize::MAX)
        .trim_end_matches(['…', '.', ' '])
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_hide_text_or_break_the_line() {
        assert_eq!(
            line("  Send\n\tnow \u{202E}evil\u{0} ", 99),
            "Send now evil"
        );
        assert_eq!(line("abc def", 5), "abc d");
        assert_eq!(line("abc def", 4), "abc");
        assert_eq!(line("\u{200B}\n", 9), "");
        assert_eq!(value("a\nb\u{202E}c\u{7}"), "a\nbc");
    }

    #[test]
    fn menu_labels_match_with_or_without_an_ellipsis() {
        assert_eq!(fold("Save As…"), fold("save as..."));
        assert_ne!(fold("Save"), fold("Save As…"));
    }
}
