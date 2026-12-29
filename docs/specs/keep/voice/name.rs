//! Was it really the name? The recogniser never spells it right, but what it writes sounds like it: "Hey, tipper mate",
//! "Hey, to permit". So the first word has to be a greeting, and of the words after it only the consonants are
//! compared. Those made at the same place in the mouth count as one.

/// One word of the transcript, and where it ends in the audio, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub end: f32,
}

/// How "hey" is written when somebody says it to Tip.
const GREETINGS: &[&str] = &[
    "hey", "hay", "hi", "heya", "ey", "hate", "ok", "okay", "hae", "haye", "k",
];
/// Somebody may have been speaking just before.
const EARLIEST: usize = 5;
/// "Hey Tippamitt" in the classes of [`class`].
const NAME: &[u8] = b"htpmt";
/// Beyond this it is something else.
const FARTHEST: f32 = 2.7;
/// The name takes no more words than this, however it is written.
const MOST_WORDS: usize = 6;
/// A letter too many counts less than a wrong or a missing one.
const EXTRA: f32 = 0.7;

fn class(c: char) -> Option<u8> {
    Some(match c {
        't' | 'd' => b't',
        'p' | 'b' | 'f' | 'v' => b'p',
        'm' | 'n' => b'm',
        'k' | 'g' | 'c' | 'q' => b'k',
        's' | 'z' | 'x' | 'j' => b's',
        'l' | 'r' => b'l',
        'h' => b'h',
        'w' => b'w',
        _ => return None,
    })
}

/// The consonants of some words, without doubled ones.
fn bones<'a>(words: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    for word in words {
        // "Th", "ph", "ck", "sh", "ch" and "wh" are one sound.
        let mut word = word.to_lowercase();
        for (two, one) in [
            ("th", "t"),
            ("ph", "f"),
            ("ck", "k"),
            ("sh", "s"),
            ("ch", "s"),
            ("wh", "w"),
        ] {
            word = word.replace(two, one);
        }
        for k in word.chars().filter_map(class) {
            if k == b'h' || out.last() != Some(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// Cost of turning each beginning of `said` into the name.
fn costs(said: &[u8]) -> Vec<f32> {
    let mut row: Vec<f32> = (0..=NAME.len()).map(|i| i as f32).collect();
    let mut out = vec![row[NAME.len()]];
    for (i, x) in said.iter().enumerate() {
        let mut above = row[0];
        row[0] = (i + 1) as f32 * EXTRA;
        for (j, y) in NAME.iter().enumerate() {
            let changed = above + f32::from(u8::from(x != y));
            above = row[j + 1];
            row[j + 1] = changed.min(above + EXTRA).min(row[j] + 1.0);
        }
        out.push(row[NAME.len()]);
    }
    out
}

/// Where the name ends, if it is there. What follows is the request.
pub fn end_of_name(words: &[Word]) -> Option<f32> {
    let is_greeting = |w: &Word| {
        let bare: String = w.text.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        GREETINGS.contains(&bare.to_lowercase().as_str())
    };
    let starts = (0..words.len().min(EARLIEST)).filter(|i| is_greeting(&words[*i]));
    starts.map(|i| &words[i..]).find_map(|words| {
        let mut said = bones(words.iter().take(MOST_WORDS + 1).map(|w| w.text.as_str()));
        said.truncate(9);
        let nearest = costs(&said).into_iter().fold(f32::MAX, f32::min);
        if nearest > FARTHEST {
            return None;
        }
        // As many words as sound most like it, and a comma is a sign that it ends there.
        let cost = |n: usize| {
            let whole = costs(&bones(words[..n].iter().map(|w| w.text.as_str())));
            let stops = words[n - 1].text.ends_with([',', '.', '!', '?']);
            whole.last().copied().unwrap_or(f32::MAX) - if stops { 0.6 } else { 0.0 }
                + 0.05 * n as f32
        };
        let n = (1..=words.len().min(MOST_WORDS)).min_by(|a, b| cost(*a).total_cmp(&cost(*b)))?;
        Some(words[n - 1].end)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every word takes a tenth of a second.
    fn words(text: &str) -> Vec<Word> {
        let words = text.split_whitespace().enumerate();
        words
            .map(|(i, w)| Word {
                text: w.into(),
                end: (i + 1) as f32 / 10.0,
            })
            .collect()
    }

    #[test]
    fn what_the_recogniser_makes_of_the_name_is_found() {
        for (text, name) in [
            ("Hey Tippamitt, open Safari.", 2),
            ("Hey, tipper mate, turn it down a bit.", 3),
            ("Hey tip permit, empty the trash.", 3),
            ("Hey, to permit, rename this file.", 3),
            ("Hey, tip of it, what's the weather like?", 4),
            ("Hey, tigamit, rename this file.", 2),
            ("Hey, tape on it, set a timer.", 4),
            ("later. Hey, tipper mate, set a timer.", 4),
            ("Hey Tippamitt", 2),
        ] {
            assert_eq!(
                end_of_name(&words(text)),
                Some(name as f32 / 10.0),
                "{text}"
            );
        }
    }

    #[test]
    fn other_speech_is_not_the_name() {
        for text in [
            "What's the weather like today?",
            "Strange, they evolve more quickly than the standard library.",
            "Hey guys, welcome back.",
            "Okay so where were we",
            "The permit came through.",
            "",
        ] {
            assert_eq!(end_of_name(&words(text)), None, "{text}");
        }
    }
}
