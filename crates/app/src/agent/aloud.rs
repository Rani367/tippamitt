//! Text for the eye, made fit to be spoken.

use contract::say;

/// "Press ⌘S" is spoken as "Press Command S".
pub fn aloud(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let name = match c {
            '⌘' => say!("Command"),
            '⌥' => say!("Option"),
            '⌃' => say!("Control"),
            '⇧' => say!("Shift"),
            '⎋' => say!("Escape"),
            '↩' | '⏎' => say!("Return"),
            '⇥' => say!("Tab"),
            '⌫' => say!("Delete"),
            '←' => say!("Left Arrow"),
            '→' => say!("Right Arrow"),
            '↑' => say!("Up Arrow"),
            '↓' => say!("Down Arrow"),
            c => {
                out.push(c);
                continue;
            }
        };
        if !out.is_empty() && !out.ends_with(char::is_whitespace) {
            out.push(' ');
        }
        out.push_str(&name);
        out.push(' ');
    }
    out.truncate(out.trim_end().len());
    out
}

/// The end of a task as one or two sentences. What was not checked is said to be so, unless the words say it already.
pub fn ending(summary: &str, verified: bool) -> String {
    let mut out = summary.trim().to_owned();
    if !out.ends_with(['.', '!', '?', '…', '。', '！', '？', '؟']) {
        out.push('.');
    }
    if !verified && !out.contains("could not") && !out.contains("couldn’t") {
        out.push(' ');
        out.push_str(&say!("I could not confirm it."));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ending_is_one_sentence_and_doubt_is_said_once() {
        for (summary, verified, spoken) in [
            ("Clicked “Join” in Zoom", true, "Clicked “Join” in Zoom."),
            ("The invoice is open.", true, "The invoice is open."),
            ("It is at 9", false, "It is at 9. I could not confirm it."),
            (
                "I finished, but I could not confirm: the lamp",
                false,
                "I finished, but I could not confirm: the lamp.",
            ),
        ] {
            assert_eq!(ending(summary, verified), spoken);
        }
    }

    #[test]
    fn keys_are_spoken_by_their_names() {
        for (shown, spoken) in [
            ("Press ⌘S", "Press Command S"),
            ("Press ⇧⌘4", "Press Shift Command 4"),
            ("Press ⎋", "Press Escape"),
            ("Click “Save”", "Click “Save”"),
        ] {
            assert_eq!(aloud(shown), spoken);
        }
    }
}
