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

/// Whether a text names any day of a year.
pub fn names_a_day(text: &str) -> bool {
    !dates(text).is_empty() || in_words(text).is_some()
}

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

/// Each day of the week by its names, from Monday, and the ways to write it in scripts that join words.
const WEEK: [(&str, &str, &[&str]); 7] = [
    (
        "Monday",
        "monday montag lunes lundi lunedi segunda",
        &[
            "月曜",
            "星期一",
            "周一",
            "週一",
            "الاثنين",
            "יום שני",
            "בשני ",
            "יום ב'",
        ],
    ),
    (
        "Tuesday",
        "tuesday dienstag martes mardi martedi terca",
        &[
            "火曜",
            "星期二",
            "周二",
            "週二",
            "الثلاثاء",
            "יום שלישי",
            "בשלישי",
            "לשלישי",
            "יום ג'",
        ],
    ),
    (
        "Wednesday",
        "wednesday mittwoch miercoles mercredi mercoledi quarta",
        &[
            "水曜",
            "星期三",
            "周三",
            "週三",
            "الأربعاء",
            "יום רביעי",
            "ברביעי",
            "לרביעי",
            "יום ד'",
        ],
    ),
    (
        "Thursday",
        "thursday donnerstag jueves jeudi giovedi quinta",
        &[
            "木曜",
            "星期四",
            "周四",
            "週四",
            "الخميس",
            "יום חמישי",
            "בחמישי",
            "לחמישי",
            "יום ה'",
        ],
    ),
    (
        "Friday",
        "friday freitag viernes vendredi venerdi sexta",
        &[
            "金曜",
            "星期五",
            "周五",
            "週五",
            "الجمعة",
            "יום שישי",
            "בשישי",
            "לשישי",
            "יום ו'",
        ],
    ),
    (
        "Saturday",
        "saturday samstag sonnabend sabado samedi sabato",
        &[
            "土曜",
            "星期六",
            "周六",
            "週六",
            "السبت",
            "יום שבת",
            "בשבת",
            "לשבת",
        ],
    ),
    (
        "Sunday",
        "sunday sonntag domingo dimanche domenica",
        &[
            "日曜",
            "星期日",
            "星期天",
            "周日",
            "週日",
            "الأحد",
            "יום ראשון",
            "יום א'",
        ],
    ),
];

/// The next day of this name, if a request names just one of them. "Next Friday" can be either of two, "every Friday" is
/// none, and on a Friday nobody knows whether "on Friday" is today.
pub fn weekday(request: &str, today: NaiveDate) -> Option<(&'static str, NaiveDate)> {
    const UNSURE: &str = "next last every each past previous nachsten nachster letzten jeden jede proximo pasado cada prochain \
dernier chaque prossimo scorso ogni passada toda todo";
    const UNSURE_WITHIN: &[&str] = &[
        "来週",
        "先週",
        "毎",
        "下周",
        "下週",
        "上周",
        "上週",
        "每",
        "كل",
        "القادم",
        "הבא",
        "שעבר",
        "כל יום",
    ];
    let normal = normalise(request);
    let words: Vec<&str> = normal.split(' ').collect();
    let is_unsure = words.iter().any(|w| UNSURE.split(' ').any(|u| u == *w))
        || UNSURE_WITHIN.iter().any(|w| request.contains(w));
    let mut named = (0..).zip(WEEK).filter(|(_, (_, names, within))| {
        words.iter().any(|w| names.split(' ').any(|n| n == *w))
            || within.iter().any(|w| request.contains(w))
    });
    let (at, (name, ..)) = named.next().filter(|_| !is_unsure)?;
    let ahead = (7 + at - u64::from(today.weekday().num_days_from_monday())) % 7;
    (named.next().is_none() && ahead > 0).then(|| (name, today + Days::new(ahead)))
}

/// The one day that a request names. `None` if it names none or several.
pub fn meant(request: &str, today: NaiveDate) -> Option<(&'static str, NaiveDate)> {
    let normal = normalise(request);
    let says = |list: &str, within: &[&str]| {
        normal.split(' ').any(|w| list.split(' ').any(|l| l == w))
            || within.iter().any(|w| request.contains(w))
    };
    match (says(TODAY, TODAY_WITHIN), says(TOMORROW, TOMORROW_WITHIN)) {
        (true, false) => Some(("today", today)),
        (false, true) => Some(("tomorrow", today + Days::new(1))),
        (false, false) => weekday(request, today),
        (true, true) => None,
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
    // "Friday works for me" is about no entry of a calendar, whatever dates stand in a letter.
    let is_weekday = !matches!(word, "today" | "tomorrow");
    if is_weekday && policy::asks_to_reach_others(request) {
        return None;
    }
    let mut shown = if is_weekday { Vec::new() } else { dates(proof) };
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
        let told = wrong("add lunch on Friday", "31/12/2026").unwrap();
        assert_eq!(told, "Friday, which is Friday 2027-01-01");
        assert_eq!(wrong("add lunch on Friday", "01/01/2027"), None);
        assert_eq!(wrong("reply to Tom that Friday works", "31/12/2026"), None);
        assert_eq!(wrong("move it from today to tomorrow", "31/12/2026"), None);
    }

    #[test]
    fn the_name_of_a_day_means_the_next_one() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let day = |words: &str| weekday(words, today).map(|(_, d)| d.format("%d/%m").to_string());
        for words in [
            "lunch on Friday",
            "Mittagessen am Freitag",
            "金曜日の昼食",
            "תזיז ליום שישי",
        ] {
            assert_eq!(day(words).as_deref(), Some("01/01"), "{words}");
        }
        assert_eq!(day("the dentist on Tuesday").as_deref(), Some("05/01"));
        for words in [
            "lunch next Friday",
            "every Friday at 4",
            "from Friday to Monday",
            "on Wednesday",
            "lunch",
        ] {
            assert_eq!(day(words), None, "{words}");
        }
    }

    #[test]
    fn one_date_that_fits_is_enough() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let s = snapshot("App", "", vec![valued(1, "field", "Until", "05/03/2026")]);
        assert_eq!(wrong_day("tomorrow", &s, "from 02/03/2026", today), None);
        assert!(wrong_day("tomorrow", &s, "from 01/03/2026", today).is_some());
    }
}
