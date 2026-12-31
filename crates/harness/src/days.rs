//! Days that people name by where they are, such as "tomorrow", and the dates that a window shows for them.

use crate::grammar::takes_text;
use crate::words::{asks_to_move, telling};
use chrono::{Datelike, Days, Local, NaiveDate};
use contract::{Ref, Snapshot};
use policy::{clean, normalise};

const TODAY: &str = "today tonight heute hoy aujourd hui oggi hoje";
const TOMORROW: &str = "tomorrow tomorrows morgen manana demain domani amanha";
/// The same in scripts that join words.
const TODAY_WITHIN: &[&str] = &["今日", "今天", "اليوم", "היום"];
const TOMORROW_WITHIN: &[&str] = &["明日", "明天", "غدا", "غدًا", "מחר"];
const FORMATS: &[&str] = &[
    "%d/%m/%Y", "%m/%d/%Y", "%d.%m.%Y", "%Y-%m-%d", "%d/%m/%y", "%m/%d/%y",
];

/// A request without the words that only look like "tomorrow": "por la mañana" and "Freitag Morgen", which are mornings,
/// and lunch and Baghdad, which in Arabic have its letters in them.
fn without_mornings(request: &str) -> String {
    const BEFORE: &str = "la cada esta am guten jeden diesen";
    let words: Vec<&str> = request.split_whitespace().collect();
    let is_morning = |at: usize| {
        let before = at.checked_sub(1).map(|i| words[i]);
        // "Not on Friday, tomorrow."
        let before = before.filter(|b| !b.ends_with([',', ';', '.', ':']));
        matches!(normalise(words[at]).as_str(), "morgen" | "manana")
            && before
                .map(normalise)
                .is_some_and(|b| is_weekday(&b) || BEFORE.split(' ').any(|w| w == b))
    };
    let kept = (0..words.len()).filter(|at| !is_morning(*at));
    let kept: Vec<&str> = kept.map(|at| words[at]).collect();
    without_lookalikes(&kept.join(" "))
}

fn without_lookalikes(text: &str) -> String {
    text.replace("غداء", "").replace("بغداد", "")
}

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

/// Why an entry of a calendar is not the one that is meant, if the person has named one day, it stands on another, and
/// there is one of the same name on theirs. It has to be called by words of theirs. In "move the choir to Friday" the day
/// is where it is to go, so that says nothing about where it stands.
pub fn on_another_day(r: Ref, s: &Snapshot, request: &str, today: NaiveDate) -> Option<String> {
    let (said, day) = meant(request, today).filter(|_| !asks_to_move(request))?;
    let e = s.elements.iter().find(|e| e.r == r)?;
    let group = e.group.as_deref().filter(|g| names_a_day(g))?;
    let title_of = |e: &contract::Element| telling(e.name.split(", ").next().unwrap_or_default());
    let title = title_of(e);
    let asked = telling(request);
    let is_theirs = !title.is_empty() && title.iter().all(|w| asked.contains(w));
    let is_other = crate::times::is_entry(&e.name) && is_theirs && !is_on(group, day);
    let is_the_one = |o: &contract::Element| {
        let is_there = o
            .group
            .as_deref()
            .is_some_and(|g| names_a_day(g) && is_on(g, day));
        is_there && title_of(o) == title
    };
    (is_other && s.elements.iter().any(is_the_one)).then(|| {
        format!(
            "it stands in {}, and they spoke only of {said}, which is {}. Leave this one as it is",
            clean(group),
            day.format("%A %-d %B")
        )
    })
}

/// Whether a text says when something is, by a day or a time of any kind, also one that hangs on another, as in "the day
/// before".
pub fn says_when(text: &str) -> bool {
    const BESIDE: &[&str] = &[
        "day before",
        "day after",
        "evening before",
        "morning after",
        "tag davor",
        "tag vorher",
        "tag danach",
        "dia antes",
        "dia anterior",
        "dia despues",
        "la veille",
        "lendemain",
        "giorno prima",
        "giorno dopo",
        "vespera",
        "dia seguinte",
    ];
    let normal = normalise(text);
    let own = without_lookalikes(text);
    let near = [(TODAY, TODAY_WITHIN), (TOMORROW, TOMORROW_WITHIN)];
    let is_near = near.iter().any(|(list, within)| {
        normal.split(' ').any(|w| list.split(' ').any(|l| l == w))
            || within.iter().any(|w| own.contains(w))
    });
    let is_day = WEEK.iter().any(|(_, names, within)| {
        normal.split(' ').any(|w| names.split(' ').any(|n| n == w))
            || within.iter().any(|w| text.contains(w))
    });
    is_near
        || is_day
        || names_a_day(text)
        || !crate::times::times(text).is_empty()
        || BESIDE.iter().any(|b| normal.contains(b))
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

/// Whether a text names a day of the week, and this day is another one.
pub fn names_another_weekday(text: &str, day: NaiveDate) -> bool {
    let normal = normalise(text);
    let own = day.weekday().num_days_from_monday() as usize;
    let mut named = WEEK.iter().enumerate().filter(|(_, (_, names, within))| {
        normal.split(' ').any(|w| names.split(' ').any(|n| n == w))
            || within.iter().any(|w| text.contains(w))
    });
    named.any(|(at, _)| at != own)
}

/// Whether this word is only a part of what a day is called, such as "january", "1st" or "after" in "the day after tomorrow".
pub fn is_day_word(word: &str) -> bool {
    const PARTS: &str = "day date after tag datum dia fecha jour giorno data";
    let digits = word.trim_end_matches(|c: char| "stndrh".contains(c));
    is_weekday(word)
        || MONTHS.iter().any(|m| m.contains(&word))
        || [TODAY, TOMORROW, PARTS]
            .iter()
            .any(|l| l.split(' ').any(|w| w == word))
        || (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether this word is the name of a day of the week.
pub fn is_weekday(word: &str) -> bool {
    WEEK.iter()
        .any(|(_, names, _)| names.split(' ').any(|n| n == word))
}

/// Whether a request is about more than one day, as "on Monday and on Thursday".
pub fn names_several(request: &str) -> bool {
    let normal = normalise(request);
    let words: Vec<&str> = normal.split(' ').collect();
    let named = WEEK.iter().filter(|(_, names, within)| {
        words.iter().any(|w| names.split(' ').any(|n| n == *w))
            || within.iter().any(|w| request.contains(w))
    });
    let mut written = dates(request);
    written.dedup();
    named.count() + written.len() > 1
}

/// The day after tomorrow, which has "tomorrow" in it in most languages.
fn is_day_after(normal: &str, request: &str) -> bool {
    const AFTER: &[&str] = &[
        "after tomorrow",
        "ubermorgen",
        "pasado manana",
        "apres demain",
        "dopodomani",
        "dopo domani",
        "depois de amanha",
    ];
    const WITHIN: &[&str] = &["明後日", "あさって", "后天", "後天", "بعد غد", "מחרתיים"];
    // "Not tomorrow but the day after".
    let is_corrected = normal.contains("not tomorrow") && normal.contains("the day after");
    is_corrected
        || AFTER.iter().any(|a| normal.contains(a))
        || WITHIN.iter().any(|w| request.contains(w))
}

/// The one day that a request names. `None` if it names none or several.
pub fn meant(request: &str, today: NaiveDate) -> Option<(&'static str, NaiveDate)> {
    let request = &without_mornings(request);
    let normal = normalise(request);
    if is_day_after(&normal, request) {
        let day = today + Days::new(2);
        // "Tomorrow and the day after tomorrow" are two.
        let tomorrows = normal.matches("tomorrow").count();
        return (tomorrows < 2).then_some(("the day after tomorrow", day));
    }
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

    #[test]
    fn a_day_that_is_ruled_out_is_not_the_one_that_is_meant() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let day = |request| meant(request, today).map(|(_, d)| d.day());
        assert_eq!(day("so the choir, not tomorrow but the day after"), Some(1));
        assert_eq!(day("the choir the day after tomorrow"), Some(1));
        assert_eq!(day("the choir tomorrow"), Some(31));
        assert_eq!(day("the choir tomorrow and the day after tomorrow"), None);
    }

    #[test]
    fn of_two_with_the_same_name_only_the_one_on_their_day_is_meant() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let entry = |r, name: &str, day: &str| contract::Element {
            group: Some(format!("list \"{day}\"")),
            ..crate::fixture::el(r, "button", name)
        };
        let s = snapshot(
            "Calendar",
            "December",
            vec![
                entry(1, "Choir, 19:15 to 20:30", "Friday 1 January"),
                entry(2, "Choir, 19:15 to 20:30", "Monday 4 January"),
                entry(3, "Lunch, 12:00 to 13:00", "Monday 4 January"),
            ],
        );
        let is_other = |r, request| on_another_day(Ref(r), &s, request, today).is_some();
        let request = "the choir the day after tomorrow is in room 4";
        assert!(!is_other(1, request));
        assert!(is_other(2, request));
        assert!(
            !is_other(3, request),
            "nobody spoke of lunch, so this is no mix-up"
        );
        assert!(!is_other(2, "the choir is in room 4 from now on"));
        assert!(
            !is_other(2, "move the choir to the day after tomorrow"),
            "that is where it is to go"
        );
        let mut alone = s.clone();
        alone.elements.remove(0);
        for request in [
            "make it the day after tomorrow for the choir",
            "the choir is tomorrow now",
            "reschedule the choir to Friday",
        ] {
            assert_eq!(
                on_another_day(Ref(2), &alone, request, today),
                None,
                "{request}"
            );
        }
    }

    #[test]
    fn a_word_about_when_is_known_in_many_forms() {
        for text in [
            "the day before",
            "due tomorrow",
            "04/01/2027",
            "at 17:00",
            "am Freitag",
            "el día antes",
            "明日まで",
            "غدا",
            "por la mañana",
        ] {
            assert!(says_when(text), "{text}");
        }
        for text in [
            "Make up the spare bed",
            "to the Home list",
            "room 12",
            "غداء مع سارة",
        ] {
            assert!(!says_when(text), "{text}");
        }
    }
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
    fn in_the_morning_and_lunch_are_not_tomorrow() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let day = |words: &str| meant(words, today).map(|(_, d)| d.format("%d/%m").to_string());
        for (words, wanted) in [
            ("Pon una comida el viernes por la mañana", Some("01/01")),
            ("reunión el viernes a las 9 de la mañana", Some("01/01")),
            ("Termin am Freitag Morgen", Some("01/01")),
            ("Termin am Freitag am Morgen", Some("01/01")),
            ("أضف غداء يوم الجمعة", Some("01/01")),
            ("رحلة إلى بغداد يوم الجمعة", Some("01/01")),
            ("Wecker jeden Morgen um 7", None),
            ("Pon la reunión a las 9 de la mañana", None),
            ("mañana por la mañana", Some("31/12")),
            ("reunión mañana a las 9 de la mañana", Some("31/12")),
            ("Termin morgen am Morgen", Some("31/12")),
            ("nicht am Freitag, morgen", Some("31/12")),
            ("Mittagessen morgen", Some("31/12")),
            ("أضف غداء غدا", Some("31/12")),
            ("pasado mañana por la mañana", Some("01/01")),
            ("hoy por la mañana", Some("30/12")),
        ] {
            assert_eq!(day(words).as_deref(), wanted, "{words}");
        }
    }

    #[test]
    fn the_day_after_tomorrow_is_not_tomorrow_and_two_days_are_none() {
        let today = NaiveDate::from_ymd_opt(2026, 5, 4).unwrap();
        let day = |words: &str| meant(words, today).map(|(_, d)| d.day());
        for words in [
            "tennis the day after tomorrow",
            "übermorgen Tennis",
            "pasado mañana tenis",
            "明後日テニス",
        ] {
            assert_eq!(day(words), Some(6), "{words}");
        }
        assert_eq!(day("tennis tomorrow"), Some(5));
        assert_eq!(day("tennis tomorrow and the day after tomorrow"), None);
        assert!(names_several("tennis on Monday and on Thursday"));
        assert!(names_several("tennis on 5/6/2026 and 7/6/2026"));
        assert!(!names_several("tennis on Monday") && !names_several("tennis on 5/6/2026"));
    }

    #[test]
    fn one_date_that_fits_is_enough() {
        let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let s = snapshot("App", "", vec![valued(1, "field", "Until", "05/03/2026")]);
        assert_eq!(wrong_day("tomorrow", &s, "from 02/03/2026", today), None);
        assert!(wrong_day("tomorrow", &s, "from 01/03/2026", today).is_some());
    }
}
