//! Word error rate and names, after evening out ways to write the same words.

/// Pairs that sound the same and mean the same.
const SAME: &[(&str, &str)] = &[
    ("git hub", "github"),
    ("whats app", "whatsapp"),
    ("face time", "facetime"),
    ("da vinci", "davinci"),
    ("summarize", "summarise"),
    ("ok", "okay"),
    ("4", "four"),
];

pub fn words(text: &str) -> Vec<String> {
    let plain: String = text
        .to_lowercase()
        .replace(['\'', '\u{2019}'], "")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut text = format!(
        " {} ",
        plain.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    for (from, to) in SAME {
        text = text.replace(&format!(" {from} "), &format!(" {to} "));
    }
    text.split_whitespace().map(str::to_owned).collect()
}

/// Words to insert, delete or replace to get from `heard` to `said`.
pub fn errors(said: &[String], heard: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, s) in said.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, h) in heard.iter().enumerate() {
            let replaced = diagonal + usize::from(s != h);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[heard.len()]
}

/// Spaces do not count, so "What's App" is right for WhatsApp.
pub fn has_name(heard: &str, name: &str) -> bool {
    words(heard).concat().contains(&words(name).concat())
}
