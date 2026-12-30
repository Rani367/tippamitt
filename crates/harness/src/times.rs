//! Times of day and how long something takes, as people say them and as a calendar shows them.

use crate::days::{is_day_word, is_on, names_a_day, names_another_weekday, says_when};
use crate::words::telling;
use chrono::NaiveDate;
use policy::normalise;

const NOON: u32 = 12 * 60;

/// An entry with a beginning and an end, such as "Swimming, 17:00 to 18:00".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    start: u32,
    end: u32,
}

/// `15:00`, `3pm`, `3:30 pm` or `noon` at the start of these words, and how many words it takes.
fn time_at(words: &[&str]) -> Option<(u32, usize)> {
    let first = words.first()?.to_lowercase();
    if matches!(
        first.as_str(),
        "noon" | "midday" | "mittag" | "mediodia" | "midi"
    ) {
        return Some((NOON, 1));
    }
    let digits = first.trim_end_matches(|c: char| c.is_alphabetic());
    let own_half = &first[digits.len()..];
    let next = words.get(1).map(|w| w.to_lowercase());
    let next = next.filter(|n| matches!(n.as_str(), "am" | "pm"));
    let half = if own_half.is_empty() {
        next.as_deref()
    } else {
        Some(own_half)
    };
    let (hours, minutes) = match digits.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        // A bare number can be anything.
        None => (digits.parse::<u32>().ok().filter(|_| half.is_some())?, 0),
    };
    let hours = match half {
        Some("pm") if hours < 12 => hours + 12,
        Some("am") if hours == 12 => 0,
        Some("am" | "pm") | None => hours,
        Some(_) => return None,
    };
    let used = if own_half.is_empty() && half.is_some() {
        2
    } else {
        1
    };
    (hours < 24 && minutes < 60).then_some((hours * 60 + minutes, used))
}

fn words(text: &str) -> Vec<&str> {
    let is_edge = |c: char| !c.is_alphanumeric();
    text.split(|c: char| c.is_whitespace() || matches!(c, '–' | '—' | '-'))
        .map(|w| w.trim_matches(is_edge))
        .filter(|w| !w.is_empty())
        .collect()
}

pub fn times(text: &str) -> Vec<u32> {
    let words = words(text);
    let mut out = Vec::new();
    let mut at = 0;
    while at < words.len() {
        match time_at(&words[at..]) {
            Some((time, used)) => {
                out.push(time);
                at += used;
            }
            None => at += 1,
        }
    }
    out
}

/// The same words with times and lengths in digits, as "at 12:00 for 30 minutes" for "at twelve for thirty minutes".
/// Whoever copies what was said copies it like that. For English, in which needs are written.
pub fn in_digits(text: &str) -> String {
    const HOURS: &str = "one two three four five six seven eight nine ten eleven twelve";
    const MINUTES: &[(&str, u32)] = &[
        ("five", 5),
        ("ten", 10),
        ("fifteen", 15),
        ("twenty", 20),
        ("thirty", 30),
        ("forty", 40),
        ("forty five", 45),
        ("fifty", 50),
        ("sixty", 60),
        ("ninety", 90),
    ];
    let said: Vec<&str> = text.split_whitespace().collect();
    let plain: Vec<String> = said.iter().map(|w| normalise(w)).collect();
    let word = |i: usize| plain.get(i).map_or("", String::as_str);
    let hour = |i: usize| {
        (1..)
            .zip(HOURS.split(' '))
            .find(|(_, h)| *h == word(i))
            .map(|(n, _)| n)
    };
    let is_unit = |i: usize| {
        matches!(
            word(i),
            "minutes" | "minute" | "min" | "mins" | "hours" | "hour"
        )
    };
    // How many minutes, and how many words that takes. The longest one first.
    let minutes = |i: usize| {
        let pair = format!("{} {}", word(i), word(i + 1));
        let of = |s: &str| MINUTES.iter().find(|(m, _)| *m == s).map(|(_, n)| *n);
        of(&pair)
            .map(|n| (n, 2))
            .or_else(|| Some((of(word(i))?, 1)))
    };
    // Not "at three pictures".
    let is_alone = |i: usize| {
        const NEXT: &str = "in on for to until till and with from pm am sharp o today tomorrow";
        let next = word(i + 1);
        let is_end = next.is_empty() || !said[i].ends_with(char::is_alphanumeric);
        is_end
            || minutes(i + 1).is_some()
            || NEXT.split(' ').any(|n| n == next)
            || crate::days::is_weekday(next)
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < said.len() {
        let is_at = i > 0 && matches!(word(i - 1), "at" | "until" | "till");
        let length = minutes(i).or_else(|| Some((hour(i)?, 1)));
        let (digits, used) = if let Some((n, used)) = length.filter(|(_, used)| is_unit(i + used)) {
            (n.to_string(), used)
        } else if let Some(h) = hour(i).filter(|_| is_at && is_alone(i)) {
            let (minute, used) = minutes(i + 1)
                .filter(|(m, used)| *m < 60 && !is_unit(i + 1 + used))
                .map_or((0, 1), |(m, used)| (m, used + 1));
            let after = (i + used..i + used + 3).map(word);
            let is_late = after
                .take(3)
                .any(|w| matches!(w, "pm" | "afternoon" | "evening"));
            (
                format!(
                    "{:02}:{minute:02}",
                    if is_late && h < 12 { h + 12 } else { h }
                ),
                used,
            )
        } else {
            out.push(said[i].to_string());
            i += 1;
            continue;
        };
        let last = said[i + used - 1];
        let tail = last.trim_start_matches(char::is_alphanumeric);
        out.push(digits + tail);
        i += used;
        if word(i) == "pm" {
            // It is counted already.
            i += 1;
        }
    }
    out.join(" ")
}

/// "45 minutes", "half an hour", "2 hours".
fn length(text: &str) -> Option<u32> {
    let normal = normalise(text);
    if normal.contains("half an hour") || normal.contains("halbe stunde") {
        return Some(30);
    }
    let words: Vec<&str> = normal.split(' ').collect();
    words.windows(2).find_map(|w| {
        let unit = if w[1].starts_with("min") {
            1
        } else if ["hour", "stunde", "hora", "heure"]
            .iter()
            .any(|h| w[1].starts_with(h))
        {
            60
        } else {
            return None;
        };
        let count = if matches!(w[0], "an" | "one" | "eine" | "una" | "une") {
            1
        } else {
            w[0].parse().ok()?
        };
        Some(count * unit)
    })
}

/// A beginning and an end that stand next to each other.
fn span(text: &str) -> Option<Span> {
    let words = words(text);
    (0..words.len()).find_map(|at| {
        let (start, used) = time_at(&words[at..])?;
        let mut then = at + used;
        if matches!(
            words.get(then).copied(),
            Some("to" | "until" | "bis" | "a" | "à" | "às")
        ) {
            then += 1;
        }
        let (end, _) = time_at(words.get(then..)?)?;
        Some(Span { start, end })
    })
}

/// Something in a window that may be an entry of a calendar: its title, all that it says, and the words beside it, which
/// mostly name its day.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub title: &'a str,
    pub says: &'a str,
    pub place: &'a str,
}

/// The same time, where the words may leave open which half of the day they mean. Whoever says "at three" and no more does
/// not mean the night.
fn is_same(said: u32, is: u32) -> bool {
    const MORNING: u32 = 6 * 60;
    said == is || (said.abs_diff(is) == NOON && is >= MORNING)
}

/// The time at which something is to end, if these words name that one and no other, as in "until 9 pm".
fn end_only(need: &str) -> Option<u32> {
    const ENDS: &str = "until till til ends end ending finishes finish bis endet hasta termina fino jusque jusqu \
finit ate";
    let [end] = times(need)[..] else {
        return None;
    };
    let normal = normalise(need);
    let mut words = normal.split(' ');
    words
        .any(|w| ENDS.split(' ').any(|e| e == w))
        .then_some(end)
}

/// Part of a quick entry that was not understood stays in the name of what came of it, as in "Swimming 45 min".
fn has_leftovers(title: &str) -> bool {
    const UNITS: &[&str] = &["m", "min", "mins", "h", "hr", "hrs", "std"];
    let normal = normalise(title);
    // "45min", without a space.
    let is_length = |w: &str| {
        let unit = w.trim_start_matches(|c: char| c.is_ascii_digit());
        unit.len() < w.len() && UNITS.contains(&unit)
    };
    length(title).is_some() || !times(title).is_empty() || normal.split(' ').any(is_length)
}

/// What stands in quotation marks.
fn quoted(need: &str) -> Vec<String> {
    let parts = need.split(['"', '\'', '“', '”', '‘', '’']);
    let inside = parts.skip(1).step_by(2).map(normalise);
    inside.filter(|q| !q.is_empty()).collect()
}

/// Whether a request names two times at which the same is to happen, as in "my pills at 8:00 and at 20:00". A time that comes
/// with words of its own belongs to something else.
pub fn names_several(request: &str) -> bool {
    const AND: &[&str] = &[" and ", " und ", " y ", " et ", " e ", " & "];
    const SMALL: &str = "at um a an as las la alle ore uhr o clock again then once more am pm";
    let mut said = request.to_lowercase();
    for and in AND {
        said = said.replace(and, ", ");
    }
    let parts: Vec<&str> = said.split(", ").collect();
    /// With one of these a bare number is an hour.
    const HOUR: &str = "at um las alle ore uhr clock am pm";
    let is_in = |list: &str, w: &str| list.split(' ').any(|l| l == normalise(w));
    let has_time = |part: &str| part.bytes().any(|b| b.is_ascii_digit());
    let is_only_a_time = |part: &str| {
        let words = || part.split_whitespace();
        let is_time = times(part).len() == 1 || words().any(|w| is_in(HOUR, w));
        let numbers = words().filter(|w| has_time(w)).count();
        is_time && numbers == 1 && words().all(|w| has_time(w) || is_in(SMALL, w))
    };
    parts
        .windows(2)
        .any(|p| has_time(p[0]) && is_only_a_time(p[1].trim_end_matches(['.', '!', '?'])))
}

/// When something begins that has a beginning and an end.
pub fn begins(says: &str) -> Option<u32> {
    span(says).map(|s| s.start)
}

pub fn is_entry(says: &str) -> bool {
    span(says).is_some()
}

/// Whether something was made that is just what this need says: its name, its day, its beginning, and its end or how long
/// it takes. Then nobody has to be asked whether it is so. `day` is the one that the person has named. Only if they said
/// nothing in the whole `request` about how long it is, any end will do.
pub fn is_just_that<'a>(
    need: &str,
    request: &str,
    day: (&str, NaiveDate),
    mut made: impl Iterator<Item = Entry<'a>>,
) -> bool {
    let about = telling(need);
    let (wanted, long, names) = (times(need), length(need), quoted(need));
    let Some(start) = wanted.first() else {
        // "The rehearsal on Friday" is right as soon as the one on Friday is what was changed.
        return long.is_none()
            && made.any(|Entry { title, says, place }| {
                let called = telling(title);
                let mut rest = about.iter().filter(|w| !called.contains(*w));
                !called.is_empty()
                    && called.iter().all(|w| about.contains(w))
                    && rest.all(|w| is_day_word(w))
                    && span(says).is_some()
                    && says_when(need)
                    && !names_another_weekday(need, day.1)
                    && names_a_day(place)
                    && is_on(place, day.1)
            });
    };
    made.any(|Entry { title, says, place }| {
        let Some(is) = span(says).filter(|_| span(title).is_none()) else {
            return false;
        };
        let called = telling(title);
        let is_it = !called.is_empty()
            && called.iter().all(|w| about.contains(w))
            && names.iter().all(|n| *n == normalise(title));
        let ends = match (wanted.get(1), long) {
            (Some(end), _) => is_same(*end, is.end),
            (None, Some(long)) => is.start + long == is.end,
            (None, None) => length(request).is_none() && times(request).len() < 2,
        };
        is_it && is_same(*start, is.start) && ends && names_a_day(place) && is_on(place, day.1)
    })
}

/// The person has said when something is to end and nothing else about its time, and it begins then instead. Says how it
/// is now.
pub fn begins_at_its_end<'a>(
    request: &str,
    made: impl Iterator<Item = Entry<'a>>,
) -> Option<String> {
    let end = end_only(request)?;
    let about = telling(request);
    let is_it = |e: &Entry<'_>| {
        let words = telling(e.title);
        !words.is_empty() && words.iter().any(|w| about.contains(w)) && span(e.title).is_none()
    };
    let last = made
        .filter(is_it)
        .filter_map(|e| Some((e, span(e.says)?)))
        .last();
    let (entry, is) = last?;
    (is_same(end, is.start) && !is_same(end, is.end)).then(|| entry.says.trim().to_string())
}

/// Whether the line about the only thing that was made for a request shows other times than the request names. Whoever says
/// "half past six until 20:15" has named one of them in a way that nobody reads here, so one alone may be either end.
pub fn is_at_another_time(request: &str, line: &str) -> bool {
    let Some(is) = span(line) else {
        return false;
    };
    match (times(request).as_slice(), end_only(request)) {
        // Only if the two belong together. "Move lunch to 13:00 and add tennis at 18:00" is about two things.
        ([_, _], _) => {
            span(request).is_some_and(|s| !is_same(s.start, is.start) || !is_same(s.end, is.end))
        }
        ([_], Some(end)) => !is_same(end, is.end),
        ([one], None) => !is_same(*one, is.start) && !is_same(*one, is.end),
        _ => false,
    }
}

/// Something with a beginning and an end was made or changed for this need, and it is at another time, or its name holds
/// what belongs elsewhere. `day` is the only one that the person has named. Says what is wrong with the last.
pub fn wrong_entry<'a>(
    need: &str,
    day: Option<(&str, NaiveDate)>,
    made: impl Iterator<Item = Entry<'a>>,
) -> Option<String> {
    let about = telling(need);
    let (mut wanted, long, names) = (times(need), length(need), quoted(need));
    let end = end_only(need);
    if end.is_some() {
        wanted.clear();
    }
    let mut wrong = None;
    for Entry { title, says, place } in made {
        // An entry has its times after its title. In a line of a list they can be part of any text.
        let Some(is) = span(says).filter(|_| span(title).is_none()) else {
            continue;
        };
        if !telling(title).iter().any(|w| about.contains(w)) {
            continue;
        }
        let starts = wanted.first().is_none_or(|t| is_same(*t, is.start));
        let ends = wanted
            .get(1)
            .copied()
            .or(end)
            .is_none_or(|t| is_same(t, is.end));
        let lasts =
            wanted.is_empty() || wanted.len() > 1 || long.is_none_or(|l| is.start + l == is.end);
        let normal = normalise(title);
        let goes_on = |n: &String| normal.strip_prefix(n).is_some_and(|r| r.starts_with(' '));
        let is_day = day.is_none_or(|(_, day)| is_on(place, day));
        if starts && ends && lasts && is_day && !has_leftovers(title) && !names.iter().any(goes_on)
        {
            return None;
        }
        let mut now = if is_day {
            says.trim().to_string()
        } else {
            format!("{} on {place}", says.trim())
        };
        if has_leftovers(title) {
            now.push_str(", with a time in its name");
        }
        wrong = Some(now);
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_in_words_are_the_same_as_in_digits() {
        for (said, is) in [
            (
                "Call Tom at twelve, thirty minutes",
                "Call Tom at 12:00, 30 minutes",
            ),
            (
                "lunch at four thirty in the afternoon",
                "lunch at 16:30 in the afternoon",
            ),
            (
                "tennis until nine pm for two hours",
                "tennis until 21:00 for 2 hours",
            ),
            ("at ten forty five", "at 10:45"),
            (
                "add two lamps and look at three pictures at 9:30",
                "add two lamps and look at three pictures at 9:30",
            ),
            ("two tickets for one", "two tickets for one"),
        ] {
            assert_eq!(in_digits(said), is);
        }
    }

    #[test]
    fn times_are_read_in_their_usual_forms() {
        assert_eq!(times("at 15:00, or 3 pm, or 3:30pm"), [900, 900, 930]);
        assert_eq!(times("noon to 12:30"), [720, 750]);
        assert!(times("buy 3 lamps for room 12, 45 minutes, 14/03/2027").is_empty());
        assert_eq!(length("for 45 minutes"), Some(45));
        assert_eq!(length("half an hour"), Some(30));
        assert_eq!(length("it takes 2 hours"), Some(120));
        assert_eq!(length("three lamps"), None);
        assert_eq!(
            span("Swimming, 17:00 to 18:00, Pool"),
            Some(Span {
                start: 1020,
                end: 1080
            })
        );
        assert_eq!(span("Swimming 17:00–18:00").map(|s| s.end), Some(1080));
        assert_eq!(span("Lee Wong 17:00 Swimming at 18:00"), None);
    }

    #[test]
    fn an_end_is_no_beginning_and_three_is_not_at_night() {
        let check = |need: &str, says: &'static str| {
            let title = "Yoga";
            wrong_entry(
                need,
                None,
                [Entry {
                    title,
                    says,
                    place: "",
                }]
                .into_iter(),
            )
        };
        for need in ["yoga until 9 pm", "yoga ends at 21:00"] {
            assert_eq!(check(need, "Yoga, 19:30 to 21:00"), None, "{need}");
            assert!(check(need, "Yoga, 21:00 to 22:30").is_some(), "{need}");
            let says = "Yoga, 21:00 to 22:30";
            let made = [Entry {
                title: "Yoga",
                says,
                place: "",
            }];
            assert_eq!(
                begins_at_its_end(need, made.into_iter()).as_deref(),
                Some(says)
            );
        }
        let line = "Yoga 03/02/2027 19:30 to 21:00";
        for right in [
            "yoga from 19:30 to 21:00",
            "yoga until 9 pm",
            "yoga at 19:30",
            "yoga, half past seven, over at 21:00",
            "move lunch to 13:00 and add yoga at 19:30",
            "yoga",
        ] {
            assert!(!is_at_another_time(right, line), "{right}");
        }
        for wrong in [
            "yoga from 19:30 to 20:00",
            "yoga until 10 pm",
            "yoga at 18:00",
        ] {
            assert!(is_at_another_time(wrong, line), "{wrong}");
        }
        assert!(!is_at_another_time("yoga at 18:00", "Yoga 03/02/2027"));
        assert!(check("yoga at 15:00", "Yoga, 03:00 to 04:00").is_some());
        assert_eq!(check("yoga at 7:00", "Yoga, 19:00 to 20:00"), None);
        assert_eq!(check("yoga at 3 am", "Yoga, 03:00 to 04:00"), None);
    }

    #[test]
    fn an_entry_has_to_be_at_the_time_that_was_asked_for() {
        let on = |place: &'static str| {
            let day = NaiveDate::from_ymd_opt(2026, 5, 7).unwrap();
            move |need: &str, made: &[(&'static str, &'static str)]| {
                let made = made
                    .iter()
                    .map(|(title, says)| Entry { title, says, place });
                wrong_entry(need, Some(("tomorrow", day)), made)
            }
        };
        let check = on("a pool");
        let need = "swimming tomorrow at 17:00 for 45 minutes";
        let right = ("Swimming", "Swimming, 17:00 to 17:45");
        let late = ("Swimming", "Swimming, 17:30 to 18:30");
        let long = ("Swimming", "Swimming, 17:00 to 18:00");
        let messy = ("Swimming 45 min", "Swimming 45 min, 17:00 to 17:45");
        assert_eq!(check(need, &[right]), None);
        assert_eq!(on("Thursday 7 May")(need, &[right]), None);
        assert_eq!(on("Start date 07/05/2026")(need, &[right]), None);
        assert!(on("Start date 06/05/2026")(need, &[right]).is_some());
        let told = on("Wednesday 6 May, today")(need, &[right]).unwrap();
        assert!(told.ends_with("on Wednesday 6 May, today"), "{told}");
        let tight = ("Swimming 45min", "Swimming 45min, 17:00 to 17:45");
        assert!(check(need, &[tight]).is_some_and(|w| w.contains("in its name")));
        for wrong in [late, long, messy] {
            assert!(check(need, &[wrong]).is_some(), "{wrong:?}");
            assert_eq!(check(need, &[wrong, right]), None, "it was put right");
        }
        assert_eq!(check("swimming at 5 pm", &[long]), None);
        let place = (
            "Swimming Harbour Pool",
            "Swimming Harbour Pool, 17:00 to 17:45",
        );
        assert!(check("event 'Swimming' with the place", &[place]).is_some());
        assert_eq!(check("event 'Swimming Harbour Pool'", &[place]), None);
        assert_eq!(
            check("swimming an hour later", &[late]),
            None,
            "nobody named a time"
        );
        assert_eq!(check(need, &[("Lunch", "Lunch, 12:00 to 13:00")]), None);
        assert_eq!(check(need, &[("Lee", "Lee 09:12 about swimming")]), None);
        // Only what fits in every way needs nobody's word.
        let day = ("tomorrow", NaiveDate::from_ymd_opt(2026, 5, 7).unwrap());
        let is_it = |need: &str, (title, says): (&'static str, &'static str), place| {
            let request = "swimming tomorrow at 17:00 for 45 minutes";
            is_just_that(
                need,
                request,
                day,
                [Entry { title, says, place }].into_iter(),
            )
        };
        let (title, says) = right;
        let made = [Entry {
            title,
            says,
            place: "Thursday 7 May",
        }];
        let short = "swimming tomorrow at 5 pm";
        assert!(is_just_that(short, short, day, made.into_iter()));
        let is_that = |need: &str| is_just_that(need, need, day, made.into_iter());
        assert!(is_that("Swimming on Thursday"));
        assert!(!is_that("Swimming on Friday"));
        assert!(
            !is_that("Swimming on Thursday in Room 4"),
            "nothing says that"
        );
        assert!(!is_that("Swimming"), "and this says no day");
        assert!(!is_that("Tennis on Thursday"));
        assert!(is_it(need, right, "Thursday 7 May"));
        assert!(is_it(
            "Swimming on 7 May, 5 pm to 5:45 pm",
            right,
            "Thursday 7 May"
        ));
        for (need, entry, place) in [
            (need, right, "a pool"),
            (need, right, "Friday 8 May"),
            (need, late, "Thursday 7 May"),
            (need, long, "Thursday 7 May"),
            ("swimming tomorrow at 17:00", right, "Thursday 7 May"),
            (
                "lunch tomorrow at 17:00 for 45 minutes",
                right,
                "Thursday 7 May",
            ),
        ] {
            assert!(!is_it(need, entry, place), "{need} {entry:?} {place}");
        }
        let note = "Pool Swimming from 11:00 to 15:00";
        assert_eq!(check(need, &[(note, note)]), None, "a line of a list");
    }
}
