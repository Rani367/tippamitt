//! Days that people name by where they are, such as "tomorrow", and the dates that a window shows for them.

use crate::grammar::takes_text;
use chrono::{Datelike, Days, Local, NaiveDate};
use contract::Snapshot;
use policy::normalise;

const TODAY: &str = "today tonight heute hoy aujourd hui oggi hoje";
const TOMORROW: &str = "tomorrow tomorrows morgen manana demain domani amanha";
/// The same in scripts that join words.
const TODAY_WITHIN: &[&str] = &["今日", "今天", "اليوم", "היום"];
const TOMORROW_WITHIN: &[&str] = &["明日", "明天", "غدا", "غدًا", "מחר"];
const FORMATS: &[&str] = &[
    "%d/%m/%Y", "%m/%d/%Y", "%d.%m.%Y", "%Y-%m-%d", "%d/%m/%y", "%m/%d/%y",
];

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

const MONTHS: &[&[&str]] = &[
    &[
        "january", "januar", "enero", "janvier", "gennaio", "janeiro",
    ],
    &[
        "february",
        "februar",
        "febrero",
        "fevrier",
        "febbraio",
        "fevereiro",
    ],
    &["march", "marz", "marzo", "mars", "marco"],
    &["april", "abril", "avril", "aprile"],
    &["may", "mai", "mayo", "maggio", "maio"],
    &["june", "juni", "junio", "juin", "giugno", "junho"],
    &["july", "juli", "julio", "juillet", "luglio", "julho"],
    &["august", "agosto", "aout"],
    &[
        "september",
        "septiembre",
        "septembre",
        "settembre",
        "setembro",
    ],
    &[
        "october", "oktober", "octubre", "octobre", "ottobre", "outubro",
    ],
    &["november", "noviembre", "novembre", "novembro"],
    &[
        "december",
        "dezember",
        "diciembre",
        "decembre",
        "dicembre",
        "dezembro",
    ],
];

/// Whether a text names this day, or none at all.
pub fn is_on(text: &str, day: NaiveDate) -> bool {
    let written = dates(text);
    let is_written = written.is_empty() || written.iter().any(|d| d.contains(&day));
    is_written && in_words(text).is_none_or(|d| d == (day.day(), day.month()))
}

/// A day and a month in words, as in the heading "Wednesday 30 December".
fn in_words(text: &str) -> Option<(u32, u32)> {
    let normal = normalise(text);
    let words: Vec<&str> = normal.split(' ').collect();
    let (at, month) = words.iter().enumerate().find_map(|(i, w)| {
        let month = MONTHS.iter().position(|m| m.contains(w))?;
        Some((i, month as u32 + 1))
    })?;
    let beside = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
    let day = beside.filter_map(|i| words.get(i)?.parse::<u32>().ok());
    let day = day.into_iter().find(|d| (1..=31).contains(d))?;
    Some((day, month))
}

/// The one day that a request names in this way. `None` if it names none or several.
pub fn meant(request: &str, today: NaiveDate) -> Option<(&'static str, NaiveDate)> {
    let normal = normalise(request);
    let says = |list: &str, within: &[&str]| {
        normal.split(' ').any(|w| list.split(' ').any(|l| l == w))
            || within.iter().any(|w| request.contains(w))
    };
    match (says(TODAY, TODAY_WITHIN), says(TOMORROW, TOMORROW_WITHIN)) {
        (true, false) => Some(("today", today)),
        (false, true) => Some(("tomorrow", today + Days::new(1))),
        _ => None,
    }
}

/// Every written date in a text, in each way it can be read.
pub fn dates(text: &str) -> Vec<Vec<NaiveDate>> {
    let words = text.split(|c: char| !(c.is_ascii_digit() || matches!(c, '/' | '.' | '-')));
    let readings = words.map(|w| {
        let w = w.trim_matches(['.', '/', '-']);
        let read = FORMATS
            .iter()
            .filter_map(|f| NaiveDate::parse_from_str(w, f).ok());
        read.filter(|d| (2000..2100).contains(&d.year())).collect()
    });
    readings.filter(|r: &Vec<_>| !r.is_empty()).collect()
}

/// The person said "tomorrow", and every date that was filled in is another day. Says which day it should have been.
pub fn wrong_day(
    request: &str,
    screen: &Snapshot,
    proof: &str,
    today: NaiveDate,
) -> Option<String> {
    let (word, day) = meant(request, today)?;
    let fields = screen
        .elements
        .iter()
        .filter(|e| takes_text(e) && !e.secure);
    let mut shown = dates(proof);
    shown.extend(fields.filter_map(|e| e.value.as_deref()).flat_map(dates));
    let is_right = |readings: &Vec<NaiveDate>| readings.contains(&day);
    (!shown.is_empty() && !shown.iter().any(is_right))
        .then(|| format!("{word}, which is {}", day.format("%A %Y-%m-%d")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{snapshot, valued};

    #[test]
    fn a_date_that_is_not_the_day_that_was_asked_for_is_noticed() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let wrong = |words: &str, date: &str| {
            let s = snapshot("App", "Event", vec![valued(1, "field", "Start", date)]);
            wrong_day(words, &s, "", today)
        };
        for words in ["add lunch tomorrow", "morgen Mittagessen", "明日の昼食"] {
            let told = wrong(words, "31/12/2026").unwrap();
            assert_eq!(told, "tomorrow, which is Friday 2027-01-01");
            for right in ["01/01/2027", "1.1.2027", "2027-01-01", "1/1/27"] {
                assert_eq!(wrong(words, right), None, "{words} {right}");
            }
            assert_eq!(wrong(words, "12:30"), None, "no date, no opinion");
        }
        assert_eq!(wrong("add lunch on Friday", "31/12/2026"), None);
        assert_eq!(wrong("move it from today to tomorrow", "31/12/2026"), None);
    }

    #[test]
    fn one_date_that_fits_is_enough() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let s = snapshot("App", "", vec![valued(1, "field", "Until", "05/03/2026")]);
        assert_eq!(wrong_day("tomorrow", &s, "from 02/03/2026", today), None);
        assert!(wrong_day("tomorrow", &s, "from 01/03/2026", today).is_some());
    }
}
