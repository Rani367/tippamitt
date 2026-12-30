//! Days and times in the fields of a form. Each field has a way of its own to write them, which can be read from what it
//! holds already. So a value is written in that way from the start, a value that is there already is not typed again, and
//! a field that refuses one is told apart from a field that only shows it differently.

use crate::days::dates;
use crate::grammar::takes_text;
use crate::snapshot::{prune, quote};
use crate::times::times;
use chrono::{Datelike, Days, NaiveDate};
use contract::{Ref, Snapshot};
use policy::{clean, normalise};

/// All that somebody has written is one day or one time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Day(NaiveDate),
    /// Minutes since midnight.
    Time(u32),
}

/// Which of the two short numbers of a date comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    DayFirst,
    MonthFirst,
}

/// A date in numbers, as its parts and the sign between them.
fn parts(text: &str) -> Option<([&str; 3], char)> {
    let text = text.trim();
    let sign = text.chars().find(|c| !c.is_ascii_digit())?;
    let mut all = text.trim_end_matches('.').split(sign).map(str::trim);
    let three = [all.next()?, all.next()?, all.next()?];
    let is_number =
        |p: &&str| !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit());
    let fits =
        matches!(sign, '/' | '.' | '-') && all.next().is_none() && three.iter().all(is_number);
    fits.then_some((three, sign))
}

/// The order that this date can only have, if so.
fn order_of(text: &str, today: NaiveDate) -> Option<Order> {
    let ([a, b, year], sign) = parts(text)?;
    if a.len() == 4 {
        return None;
    }
    if sign == '.' {
        return Some(Order::DayFirst);
    }
    let (first, second): (u32, u32) = (a.parse().ok()?, b.parse().ok()?);
    let is_now = |day: u32, month: u32| {
        (day, month) == (today.day(), today.month()) && today.year().to_string().ends_with(year)
    };
    match (first > 12, second > 12) {
        (true, false) => Some(Order::DayFirst),
        (false, true) => Some(Order::MonthFirst),
        // What a new form shows is mostly today.
        (false, false) if first != second && is_now(first, second) => Some(Order::DayFirst),
        (false, false) if first != second && is_now(second, first) => Some(Order::MonthFirst),
        _ => None,
    }
}

/// How this Mac writes dates, as far as the fields of a window tell.
pub fn order(s: &Snapshot, today: NaiveDate) -> Option<Order> {
    let fields = s.elements.iter().filter(|e| takes_text(e) && !e.secure);
    let mut known = fields.filter_map(|e| order_of(e.value.as_deref()?, today));
    known.next()
}

/// Whether this window is a form with a day or a time in it, as for an event.
pub fn has_times(s: &Snapshot) -> bool {
    let mut fields = s.elements.iter().filter(|e| takes_text(e) && !e.secure);
    fields.any(|e| {
        e.value
            .as_deref()
            .is_some_and(|v| moment(v, None).is_some())
    })
}

fn day(text: &str, order: Option<Order>) -> Option<NaiveDate> {
    let date = |y: &str, m: &str, d: &str| {
        let year: i32 = y.parse().ok()?;
        let year = if y.len() == 2 { 2000 + year } else { year };
        NaiveDate::from_ymd_opt(year, m.parse().ok()?, d.parse().ok()?)
    };
    if let Some(([a, b, c], sign)) = parts(text) {
        if a.len() == 4 {
            return date(a, b, c);
        }
        let of = |order| match order {
            Order::DayFirst => date(c, b, a),
            Order::MonthFirst => date(c, a, b),
        };
        let order = if sign == '.' {
            Some(Order::DayFirst)
        } else {
            order
        };
        return match order {
            // "12/30/2026" is a date of the other kind where days come first.
            Some(Order::DayFirst) => of(Order::DayFirst).or_else(|| of(Order::MonthFirst)),
            Some(Order::MonthFirst) => of(Order::MonthFirst).or_else(|| of(Order::DayFirst)),
            None => {
                let (one, other) = (of(Order::DayFirst), of(Order::MonthFirst));
                match (one, other) {
                    (Some(a), Some(b)) if a != b => None,
                    _ => one.or(other),
                }
            }
        };
    }
    const FORMS: &[&str] = &["%d %B %Y", "%B %d %Y", "%d %b %Y", "%b %d %Y"];
    let words = normalise(text);
    FORMS
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(&words, f).ok())
}

/// The one time in a text that says nothing else.
fn time(text: &str) -> Option<u32> {
    let text = text.trim().replace(['\u{202F}', '\u{A0}'], " ");
    let is_time = |c: char| c.is_ascii_digit() || matches!(c, ':' | ' ' | '.');
    let rest = text.to_lowercase();
    let rest = rest.trim_end_matches("am").trim_end_matches("pm");
    let all = times(&text);
    match all.as_slice() {
        [one] if rest.chars().all(is_time) && rest.chars().any(|c| c.is_ascii_digit()) => {
            Some(*one)
        }
        _ => None,
    }
}

pub fn moment(text: &str, order: Option<Order>) -> Option<Moment> {
    time(text)
        .map(Moment::Time)
        .or_else(|| day(text, order).map(Moment::Day))
}

/// The same day or time in the form in which `held` is written. `None` if one of them is no day or time, if it is not
/// certain how the field means it, or if there is nothing to change.
pub fn in_its_form(text: &str, held: &str, order: Option<Order>) -> Option<String> {
    let written = match (moment(text, order)?, moment(held, order)) {
        (Moment::Time(t), Some(Moment::Time(_))) => as_time(t, held),
        (Moment::Day(d), _) => as_day(d, held, order)?,
        _ => return None,
    };
    (written != text.trim()).then_some(written)
}

/// The day that was meant, if somebody has written one of last year around the turn of the year: long past, while the same
/// day of this year comes soon. Not if they have named the year or speak of what has been, as with an old bill.
pub fn in_the_right_year(
    text: &str,
    held: &str,
    order: Option<Order>,
    today: NaiveDate,
    request: &str,
) -> Option<String> {
    const LONG_PAST: u64 = 60;
    const SOON: u64 = 60;
    const PAST: &str = "last ago was were yesterday past previous since letzte letzten letzter letztes war waren gestern vorige \
vorigen pasado pasada fue era ayer ultimo ultima dernier derniere etait hier passe scorso scorsa ieri passado passada foi ontem";
    let Moment::Day(day) = moment(text, order)? else {
        return None;
    };
    let is_past = day.checked_add_days(Days::new(LONG_PAST))? < today;
    let later = day.with_year(day.year() + 1)?;
    let is_soon = later >= today && later <= today.checked_add_days(Days::new(SOON))?;
    let is_meant = request.contains(&day.year().to_string())
        || normalise(request)
            .split(' ')
            .any(|w| PAST.split_whitespace().any(|p| p == w));
    (is_past && is_soon && !is_meant).then(|| as_day(later, held, order))?
}

fn as_time(minutes: u32, held: &str) -> String {
    let (hour, minute) = (minutes / 60, minutes % 60);
    let lower = held.to_lowercase();
    let Some(at) = lower.find("am").or_else(|| lower.find("pm")) else {
        return format!("{hour:02}:{minute:02}");
    };
    let gap: String = held[..at]
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace())
        .collect();
    let is_small = held[at..].starts_with(char::is_lowercase);
    let half = match (hour < 12, is_small) {
        (true, true) => "am",
        (false, true) => "pm",
        (true, false) => "AM",
        (false, false) => "PM",
    };
    format!("{}:{minute:02}{gap}{half}", (hour + 11) % 12 + 1)
}

fn as_day(day: NaiveDate, held: &str, order: Option<Order>) -> Option<String> {
    let ([a, b, c], sign) = parts(held)?;
    if a.len() == 4 {
        return Some(day.format(&format!("%Y{sign}%m{sign}%d")).to_string());
    }
    let order = if sign == '.' {
        Some(Order::DayFirst)
    } else {
        order
    };
    let (first, second) = match order? {
        Order::DayFirst => (day.day(), day.month()),
        Order::MonthFirst => (day.month(), day.day()),
    };
    let year = if c.len() == 2 {
        day.year() % 100
    } else {
        day.year()
    };
    let is_short = a.len() == 1 || b.len() == 1;
    Some(if is_short {
        format!("{first}{sign}{second}{sign}{year:02}")
    } else {
        format!("{first:02}{sign}{second:02}{sign}{year:02}")
    })
}

/// Whether a field that holds this holds what was to be typed, only written in another way.
pub fn is_same(text: &str, held: &str, order: Option<Order>) -> bool {
    let (wanted, is) = (moment(text, order), moment(held, order));
    wanted.is_some() && wanted == is
}

/// Why a field kept its old value although it was given another day or time, and what helps. `None` if that is about
/// something else.
pub fn why_not(r: Ref, text: &str, s: &Snapshot, today: NaiveDate) -> Option<String> {
    const MOST: usize = 4;
    let order = order(s, today);
    let held = s.elements.iter().find(|e| e.r == r)?.value.as_deref()?;
    let is = moment(held, order)?;
    let kept = format!(
        "the field did not take that and still reads {}",
        quote(held, 60)
    );
    if let Some(better) = in_its_form(text, held, order) {
        return Some(format!(
            "{kept}. Write it like that: {}",
            quote(&better, 40)
        ));
    }
    let wanted = moment(text, order)?;
    let shown = prune(s.elements.iter());
    let others = shown
        .iter()
        .filter(|x| x.element.r != r && takes_text(x.element) && !x.element.secure);
    let others: Vec<String> = others
        .filter_map(|x| {
            let value = x.element.value.as_deref()?;
            let is_alike = matches!(
                (moment(value, order)?, is),
                (Moment::Day(_), Moment::Day(_)) | (Moment::Time(_), Moment::Time(_))
            );
            let name = x.label.unwrap_or(&x.element.name);
            is_alike.then(|| {
                format!(
                    "{} {} reads {}",
                    x.element.r,
                    quote(name, 40),
                    quote(value, 20)
                )
            })
        })
        .take(MOST)
        .collect();
    let is_kind = matches!(
        (wanted, is),
        (Moment::Day(_), Moment::Day(_)) | (Moment::Time(_), Moment::Time(_))
    );
    if !is_kind {
        return Some(format!(
            "{kept}, which is of another kind. Look which field is meant"
        ));
    }
    let beside = if others.is_empty() {
        String::new()
    } else {
        format!(
            ". An end cannot come before its beginning, and beside it {}. Correct that first if it is wrong",
            others.join(" and ")
        )
    };
    Some(format!(
        "{kept}. The form is right, so the field does not allow this value now, and typing it again will not help{beside}. If they did not ask for this value, leave it and go on"
    ))
}

/// A day or a time has been typed where something is given its name or described. Says which fields are for that.
pub fn is_misplaced(
    r: Ref,
    text: &str,
    request: &str,
    s: &Snapshot,
    today: NaiveDate,
) -> Option<String> {
    const WORDS: &str =
        "title name subject notes note description titel notizen titulo notas titre titolo note";
    let order = order(s, today);
    let is_moment = moment(text, order).is_some()
        || matches!(dates(text).as_slice(), [_] if parts(text).is_some())
        || text
            .trim()
            .split_once(' ')
            .is_some_and(|(day, at)| moment(day, order).is_some() && moment(at, order).is_some());
    let shown = prune(s.elements.iter());
    let field = shown.iter().find(|x| x.element.r == r)?;
    let name = clean(field.label.unwrap_or(&field.element.name));
    let is_for_words = normalise(&name)
        .split(' ')
        .any(|w| WORDS.split(' ').any(|o| o == w));
    let is_said = normalise(request).contains(&normalise(text));
    if !is_moment || !is_for_words || is_said {
        return None;
    }
    let fits = shown.iter().filter(|x| {
        let value = x.element.value.as_deref();
        takes_text(x.element)
            && value.is_some_and(|v| moment(v, order).is_some() || !dates(v).is_empty())
    });
    let fits: Vec<String> = fits
        .take(4)
        .map(|x| {
            format!(
                "{} {}",
                x.element.r,
                quote(x.label.unwrap_or(&x.element.name), 40)
            )
        })
        .collect();
    let there = if fits.is_empty() {
        "Switch on what brings up a field for it first".into()
    } else {
        format!("The fields for that are {}", fits.join(", "))
    };
    Some(format!(
        "{r} is {}, and {} is a day or a time. {there}",
        quote(&name, 40),
        quote(text, 40)
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_day_of_last_year_is_a_slip_at_the_turn_of_the_year() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let first = Some(Order::DayFirst);
        let right = |text, request| {
            in_the_right_year(text, "02/01/2027", first, day(2026, 12, 30), request)
        };
        assert_eq!(
            right("01/01/2026", "move it to Friday").as_deref(),
            Some("01/01/2027")
        );
        assert_eq!(right("01/01/2026", "it was on 1 January 2026"), None);
        assert_eq!(right("28/12/2026", "it was on Monday"), None, "just past");
        assert_eq!(right("31/12/2026", "tomorrow"), None);
        assert_eq!(
            right("01/06/2025", "in June"),
            None,
            "not to come this year either"
        );
        assert_eq!(
            right(
                "05/01/2026",
                "put the bill of last January into my expenses"
            ),
            None,
            "they speak of what has been"
        );
        assert_eq!(
            right("01/06/2026", "the lamp I bought on 1 June goes on the list"),
            None,
            "June is far from the turn of the year"
        );
    }

    use super::*;
    use crate::fixture::{snapshot, valued};

    fn day_of(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn a_value_is_written_in_the_way_of_its_field() {
        use Order::*;
        for (text, held, order, wanted) in [
            (
                "2027-02-03",
                "30/12/2026",
                Some(DayFirst),
                Some("03/02/2027"),
            ),
            (
                "2027-02-03",
                "12/30/2026",
                Some(MonthFirst),
                Some("02/03/2027"),
            ),
            ("2027-02-03", "30.12.26", None, Some("03.02.27")),
            ("2027-02-03", "5/2/2026", Some(DayFirst), Some("3/2/2027")),
            ("3 February 2027", "2026-12-30", None, Some("2027-02-03")),
            (
                "02/14/2027",
                "30/12/2026",
                Some(DayFirst),
                Some("14/02/2027"),
            ),
            // Nobody knows which of the two is the month.
            ("2027-02-03", "05/02/2026", None, None),
            ("03/02/2027", "30/12/2026", Some(DayFirst), None),
            ("5 pm", "09:30", None, Some("17:00")),
            ("17:00", "9:30 AM", None, Some("5:00 PM")),
            ("0:15", "9:30am", None, Some("12:15am")),
            ("17:00", "09:30", None, None),
            ("Lunch at 12:00", "09:30", None, None),
            ("17:00", "30/12/2026", Some(DayFirst), None),
            ("Room 4", "Hall", None, None),
        ] {
            assert_eq!(
                in_its_form(text, held, order).as_deref(),
                wanted,
                "{text} in {held}"
            );
        }
    }

    #[test]
    fn the_order_is_read_from_the_window_and_never_guessed() {
        let today = day_of(2026, 5, 4);
        let of = |values: &[&str]| {
            let fields = (1..).zip(values).map(|(r, v)| valued(r, "field", "Day", v));
            order(&snapshot("App", "", fields.collect()), today)
        };
        assert_eq!(of(&["Hall", "16/05/2026"]), Some(Order::DayFirst));
        assert_eq!(of(&["05/16/2026"]), Some(Order::MonthFirst));
        assert_eq!(of(&["04/05/2026"]), Some(Order::DayFirst), "today");
        assert_eq!(of(&["05/04/2026"]), Some(Order::MonthFirst), "today");
        assert_eq!(of(&["02/03/2026"]), None);
        assert_eq!(of(&["2026-05-04"]), None);
    }

    #[test]
    fn the_same_day_in_other_words_is_there_already() {
        let order = Some(Order::DayFirst);
        assert!(is_same("2027-02-03", "03/02/2027", order));
        assert!(!is_same("2027-02-03", "02/03/2027", order));
        assert!(
            !is_same("2027-02-03", "03/02/2027", None),
            "it could be March"
        );
        assert!(is_same("5 pm", "17:00", None));
        assert!(
            !is_same("Hall", "Hall", None),
            "this is about days and times only"
        );
    }

    #[test]
    fn a_refusal_says_what_stands_in_the_way() {
        let today = day_of(2026, 5, 4);
        let form = |end: &str| {
            let all = vec![
                valued(1, "field", "Opens", "18:00"),
                valued(2, "field", "Closes", end),
                valued(3, "field", "Day", "16/05/2026"),
            ];
            snapshot("App", "Hall", all)
        };
        let why = |text: &str| why_not(Ref(2), text, &form("19:00"), today).unwrap();
        let told = why("17:30");
        assert!(
            told.contains("r1 \"Opens\" reads \"18:00\"") && !told.contains("Day"),
            "{told}"
        );
        assert!(why("5 pm").contains("Write it like that: \"17:00\""));
        assert!(why("2026-05-20").contains("another kind"));
        assert_eq!(why_not(Ref(2), "17:30", &form("late"), today), None);
    }

    #[test]
    fn a_day_is_no_name() {
        let today = day_of(2026, 5, 4);
        let s = snapshot(
            "App",
            "Shift",
            vec![
                valued(1, "field", "Name", "Early"),
                valued(2, "field", "From", "16/05/2026"),
            ],
        );
        let told =
            is_misplaced(Ref(1), "2026-05-20", "early shift on the 20th", &s, today).unwrap();
        assert!(told.contains("r2 \"From\""), "{told}");
        assert_eq!(
            is_misplaced(Ref(1), "2026-05-20", "call it 2026-05-20", &s, today),
            None
        );
        assert_eq!(
            is_misplaced(Ref(1), "Late", "the late shift", &s, today),
            None
        );
        assert_eq!(
            is_misplaced(Ref(2), "2026-05-20", "on the 20th", &s, today),
            None
        );
    }
}
