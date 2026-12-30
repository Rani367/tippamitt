//! How much two pieces of English text sound alike, judged by the spelling alone.
//!
//! Recognisers write a name they do not know the way it sounds: "Zayamara" for Xiomara, "get hub" for
//! GitHub. Comparing sounds finds the name on the screen that was meant.

/// Names that are said quite unlike they are written.
const IRREGULAR: &[(&str, &str)] = &[
    ("nguyen", "win"),
    ("siobhan", "shivon"),
    ("saoirse", "sersha"),
    ("joaquin", "wakin"),
    ("eoin", "owen"),
    ("rhys", "rees"),
    ("sean", "shon"),
    ("niamh", "neev"),
    ("aoife", "eefa"),
    ("caoimhe", "keeva"),
    ("jose", "hosay"),
    ("jorge", "horhay"),
    ("javier", "havier"),
    ("juan", "wan"),
    ("jesus", "haysus"),
    ("geoff", "jeff"),
    ("stephen", "steven"),
    ("michael", "mikel"),
    ("sioux", "soo"),
];

/// Letters of one sound. Vowels are written in small letters, and all others in capitals.
pub(super) fn sound(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '\u{2019}');
    for word in words {
        let word: String = word
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .map(plain_letter)
            .collect();
        let known = IRREGULAR.iter().find(|(name, _)| {
            word == *name || word.strip_suffix('s').is_some_and(|stem| stem == *name)
        });
        spell(known.map_or(&word, |(_, said)| said), &mut out);
    }
    out
}

fn plain_letter(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' | 'ń' => 'n',
        'ç' => 's',
        'ł' => 'w',
        c => c,
    }
}

fn spell(word: &str, out: &mut Vec<u8>) {
    let w = word.as_bytes();
    let at = |i: usize| w.get(i).copied().unwrap_or(b' ');
    let soft = |i: usize| matches!(at(i), b'e' | b'i' | b'y');
    let mut i = 0;
    while i < w.len() {
        let start = i == 0;
        let (sounds, used): (&[u8], usize) = match (at(i), at(i + 1)) {
            (b'p', b'h') => (b"F", 2),
            (b't', b'c') if at(i + 2) == b'h' => (b"C", 3),
            (b'c', b'h') => (b"C", 2),
            (b's', b'h') => (b"X", 2),
            (b't', b'h') => (b"T", 2),
            (b'g', b'h') if start => (b"G", 2),
            (b'g', b'h') => (b"", 2),
            (b'c', b'k') => (b"K", 2),
            (b'q', b'u') => (b"KW", 2),
            (b'w', b'h') => (b"W", 2),
            (b'w', b'r') if start => (b"R", 2),
            (b'k', b'n') if start => (b"N", 2),
            (b'r' | b'h', b'h' | b'r') if start => (b"R", 2),
            (b't', b'i') if at(i + 2) == b'o' && at(i + 3) == b'n' => (b"X", 2),
            (b'd', b'g') if soft(i + 2) => (b"J", 2),
            (b'x', _) if start => (b"Z", 1),
            (b'x', _) => (b"KS", 1),
            (b'c', _) if soft(i + 1) => (b"S", 1),
            (b'c' | b'q', _) => (b"K", 1),
            (b'g', _) if soft(i + 1) && !start => (b"J", 1),
            (b'z', _) => (b"Z", 1),
            (b'y', _) if start => (b"Y", 1),
            (b'y', _) => (b"i", 1),
            (b'e', b' ') if i > 1 => (b"", 1),
            // "notes", but not "boxes".
            (b'e', b's')
                if i > 1
                    && i + 2 == w.len()
                    && !matches!(at(i - 1), b's' | b'x' | b'z' | b'h' | b'c' | b'g') =>
            {
                (b"", 1)
            }
            (b'a' | b'e' | b'i' | b'o' | b'u', _) => (&w[i..=i], 1),
            // Hardly heard at the end or before another consonant.
            (b'h', next) if !start && !matches!(next, b'a' | b'e' | b'i' | b'o' | b'u') => (b"", 1),
            (c, _) => {
                push(out, c.to_ascii_uppercase());
                i += 1;
                continue;
            }
        };
        sounds.iter().for_each(|s| push(out, *s));
        i += used;
    }
}

/// Doubled letters are one sound, and so are two vowels in a row.
fn push(out: &mut Vec<u8>, sound: u8) {
    let same = out
        .last()
        .is_some_and(|last| *last == sound || (is_vowel(*last) && is_vowel(sound)));
    if !same {
        out.push(sound);
    }
}

fn is_vowel(sound: u8) -> bool {
    sound.is_ascii_lowercase()
}

/// What it costs to hear a sound that was not there, or to miss one that was.
fn weight(sound: u8) -> f32 {
    match sound {
        s if is_vowel(s) => 0.45,
        b'H' | b'W' | b'Y' => 0.5,
        _ => 1.0,
    }
}

fn swap(a: u8, b: u8) -> f32 {
    const NEAR: &[&[u8]] = &[
        b"TD", b"PB", b"KG", b"FV", b"SZ", b"MN", b"LR", b"XC", b"CJ", b"SX", b"JZ", b"WV", b"TC",
    ];
    if a == b {
        0.0
    } else if is_vowel(a) && is_vowel(b) {
        0.2
    } else if NEAR.iter().any(|n| n.contains(&a) && n.contains(&b)) {
        0.4
    } else if is_vowel(a) != is_vowel(b) {
        weight(a) + weight(b)
    } else {
        weight(a).max(weight(b)) * 1.2
    }
}

/// From 0, nothing alike, to 1, the same.
pub(super) fn likeness(a: &[u8], b: &[u8]) -> f32 {
    let total = |s: &[u8]| s.iter().map(|c| weight(*c)).sum::<f32>();
    let (longest, shortest) = (total(a).max(total(b)), total(a).min(total(b)));
    // No row of changes is cheaper than the difference in length, and most pairs end here.
    if shortest < 0.4 * longest || longest == 0.0 {
        return 0.0;
    }
    let mut row = vec![0.0];
    for y in b {
        row.push(row[row.len() - 1] + weight(*y));
    }
    for x in a {
        let mut diagonal = row[0];
        row[0] += weight(*x);
        for (j, y) in b.iter().enumerate() {
            let swapped = diagonal + swap(*x, *y);
            diagonal = row[j + 1];
            row[j + 1] = swapped.min(diagonal + weight(*x)).min(row[j] + weight(*y));
        }
    }
    (1.0 - row[b.len()] / longest).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alike(a: &str, b: &str) -> f32 {
        likeness(&sound(a), &sound(b))
    }

    #[test]
    fn names_are_near_to_how_recognisers_write_them() {
        for (name, heard) in [
            ("Xiomara", "Zayamara"),
            ("Kateryna", "Katerina"),
            ("GitHub", "get hub"),
            ("Anneliese", "Annelies"),
            ("Ghostty", "Gosti"),
            ("Nguyen", "Wen"),
            ("Siobhan", "Shivaun"),
            ("WhatsApp", "What's app"),
            ("Oluwaseun", "Iluwason"),
            ("Rhys", "Reese"),
        ] {
            assert!(
                alike(name, heard) > 0.7,
                "{name}, {heard}: {}",
                alike(name, heard)
            );
        }
    }

    #[test]
    fn other_words_are_far_away() {
        for (a, b) in [
            ("Dana", "Marcus"),
            ("Safari", "Spotify"),
            ("Slack", "document"),
            ("Trello", "table"),
            ("", "Priya"),
        ] {
            assert!(alike(a, b) < 0.5, "{a}, {b}: {}", alike(a, b));
        }
        assert_eq!(alike("Safari", "safari"), 1.0);
    }
}
