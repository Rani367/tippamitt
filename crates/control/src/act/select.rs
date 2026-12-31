//! Marking words: through accessibility in fields, and with clicks on pages.

use super::{
    Aim, Env, aim, app_route, click_with_events, editor, failed, is_uncovered, look_up, spot,
    typing,
};
use crate::{
    ax::{
        Fault,
        element::Element,
        session::{Resolved, Session},
    },
    control::Control,
    hand::{Chord, Hand, Mods},
    refs, text,
};
use contract::{Button, ControlError, Effect, Point, Rect, Target};
use std::{collections::VecDeque, time::Duration};

/// Empty `wanted` means all of it, `start … end` everything between.
pub(crate) fn select(
    control: &Control,
    hand: Hand,
    target: Target,
    wanted: &str,
) -> Result<Effect, ControlError> {
    if target.secure {
        return Err(ControlError::SecureInput);
    }
    let words = wanted.trim().to_owned();
    let is_all = words.is_empty();
    control.act_on(
        target,
        hand,
        move |s, hand, env, target| by_app(s, hand, env, target, &words),
        move |s, hand, _, place| by_sight(s, hand, place, is_all),
    )
}

fn only_whole() -> ControlError {
    failed("only the whole text can be selected here. Use select with an empty text")
}

fn not_there(words: &str, live: &Resolved) -> ControlError {
    ControlError::NotFound {
        what: format!(
            "\"{}\" in \"{}\"",
            text::line(words, 80),
            text::line(&live.item.name, 80)
        ),
    }
}

/// The paragraph around a place on a picture.
fn by_sight(
    s: &Session,
    hand: &Hand,
    place: &refs::Spot,
    is_all: bool,
) -> Result<Effect, ControlError> {
    if !is_all {
        return Err(only_whole());
    }
    spot::press(s, hand, place, Button::Left, 3)?;
    Ok(Effect::Unknown)
}

fn by_app(
    s: &Session,
    hand: &Hand,
    env: &Env,
    target: &Target,
    words: &str,
) -> Result<Effect, ControlError> {
    let live = look_up(s, target, hand.deadline())?;
    if live.item.secure {
        return Err(ControlError::SecureInput);
    }
    match live.item.role {
        "field" | "combobox" => in_field(s, hand, env, &live, words),
        "editor" if words.is_empty() => editor::select_all(s, hand, env, &live),
        "editor" => Err(only_whole()),
        "text" | "heading" => on_page(s, hand, &live, words),
        role => Err(failed(format!(
            "a {role} has no words to select. Click it to select it"
        ))),
    }
}

fn in_field(
    s: &Session,
    hand: &Hand,
    env: &Env,
    live: &Resolved,
    words: &str,
) -> Result<Effect, ControlError> {
    let field = &live.element;
    let all = field.whole_text("AXValue").unwrap_or_default();
    let found = if words.is_empty() {
        // The app's own count holds even if it does not hand out the text.
        let length = field.number("AXNumberOfCharacters").map(|n| n as usize);
        Found::all(length.unwrap_or(0).max(all.encode_utf16().count()))
    } else {
        find(&all, words).ok_or_else(|| not_there(words, live))?
    };
    if found.length == 0 {
        return Err(failed(format!("\"{}\" is empty", live.item.name)));
    }
    typing::enter(s, hand, live)?;
    let range = (found.start, found.length);
    let set = hand.set_range(field, "AXSelectedTextRange", range.0, range.1)?;
    match set {
        Ok(()) | Err(Fault::Unsupported | Fault::Other(_) | Fault::NoAnswer) => {}
        Err(fault) => return Err(fault.into_error(&s.app)),
    }
    if reads_back(hand, || field.range("AXSelectedTextRange") == Some(range))? {
        return Ok(confirmed(field, &found, &all));
    }
    if !words.is_empty() {
        return by_clicks(s, hand, live, field, &all, &found);
    }
    // The one selection that has a key.
    let (code, mods) = Chord::parse("cmd+a")?.resolve(&env.keys)?;
    super::refuse_secret_focus(Some(field))?;
    if s.focused().as_ref() != Some(field) {
        return Err(failed("the keyboard focus moved to something else"));
    }
    hand.key(code, mods, app_route(s, None))?;
    let has_some = || {
        field
            .range("AXSelectedTextRange")
            .is_some_and(|(_, length)| length > 0)
    };
    Ok(if reads_back(hand, has_some)? {
        confirmed(field, &found, &all)
    } else {
        Effect::Unknown
    })
}

fn reads_back(hand: &Hand, is_so: impl Fn() -> bool) -> Result<bool, ControlError> {
    for _ in 0..5 {
        hand.rest(Duration::from_millis(20))?;
        if is_so() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The place was read back. The words come from there too, where the app knows them.
fn confirmed(from: &Element, found: &Found, all: &str) -> Effect {
    let words = from.text("AXSelectedText").filter(|w| !w.is_empty());
    selected(&words.unwrap_or_else(|| found.of(all)), found)
}

fn selected(words: &str, found: &Found) -> Effect {
    let words = text::line(words, 80);
    let which = if found.count > 1 {
        format!(", the first of {}", found.count)
    } else {
        String::new()
    };
    Effect::Confirmed {
        detail: format!("selected \"{words}\"{which}"),
    }
}

fn on_page(s: &Session, hand: &Hand, live: &Resolved, words: &str) -> Result<Effect, ControlError> {
    if words.is_empty() {
        let Aim { at, .. } = aim(s, hand, live, None)?;
        refuse_links(s, &live.element, at)?;
        // Three clicks select the paragraph.
        click_with_events(s, hand, live, None, Button::Left, 3)?;
        let shown = text::fold(&live.item.name);
        return Ok(
            read_selection(s, hand, &live.element, |now| now.contains(&shown))?
                .map_or(Effect::Unknown, |now| selected(&now, &Found::all(0))),
        );
    }
    let parts = texts(&live.element);
    let hit = parts.iter().find_map(|part| {
        let all = part
            .whole_text("AXValue")
            .or_else(|| part.text("AXTitle"))?;
        let found = find(&all, words)?;
        Some((part, all, found))
    });
    let (part, all, found) = hit.ok_or_else(|| {
        // Words on both sides of a link belong to different elements.
        if find(&live.item.name, words).is_some() {
            only_whole()
        } else {
            not_there(words, live)
        }
    })?;
    by_clicks(s, hand, live, part, &all, &found)
}

/// The texts that make up a heading or a paragraph, or the element itself.
fn texts(element: &Element) -> Vec<Element> {
    const MOST: usize = 60;
    let mut queue = VecDeque::from([element.clone()]);
    let (mut out, mut asked) = (vec![], 0);
    while let Some(next) = queue.pop_front()
        && asked < MOST
    {
        asked += 1;
        if next.text("AXRole").as_deref() == Some("AXStaticText") {
            out.push(next);
        } else {
            queue.extend(next.list("AXChildren", MOST).unwrap_or_default());
        }
    }
    out
}

/// A click before the first letter, and one with Shift after the last.
fn by_clicks(
    s: &Session,
    hand: &Hand,
    live: &Resolved,
    part: &Element,
    all: &str,
    found: &Found,
) -> Result<Effect, ControlError> {
    let (first, last) = found.ends(all).ok_or_else(only_whole)?;
    let bounds = |letter: &Letter| part.bounds_of(letter.at, letter.length).filter(is_drawn);
    let (Some(from), Some(to)) = (bounds(&first), bounds(&last)) else {
        return Err(only_whole());
    };
    let points = [edge(from, first.runs_left), edge(to, !last.runs_left)];
    for at in points {
        refuse_links(s, &live.element, at)?;
    }
    for (at, shift) in points.into_iter().zip([false, true]) {
        let Aim { route, .. } = aim(s, hand, live, Some(at))?;
        let mods = Mods {
            shift,
            ..Mods::default()
        };
        let still_there = || is_uncovered(s, live, at);
        hand.click_with(at, Button::Left, 1, mods, route, &still_there)?;
        hand.rest(Duration::from_millis(40))?;
    }
    let wanted = text::fold(&found.of(all));
    Ok(read_selection(s, hand, part, |now| now == wanted)?
        .map_or(Effect::Unknown, |now| selected(&now, found)))
}

fn is_drawn(r: &Rect) -> bool {
    r.w > 0.0 && r.h > 0.0
}

/// Just inside one side of a letter, so that the click lands on it and the caret beside it.
fn edge(letter: Rect, right: bool) -> Point {
    let inside = (letter.w / 4.0).min(1.0);
    Point {
        x: if right {
            letter.x + letter.w - inside
        } else {
            letter.x + inside
        },
        y: letter.y + letter.h / 2.0,
    }
}

/// A click on a link in the middle of a text would open it.
fn refuse_links(s: &Session, inside: &Element, at: Point) -> Result<(), ControlError> {
    const MAX_PARENTS: usize = 12;
    let mut hit = s.root.hit_test(at).ok();
    for _ in 0..MAX_PARENTS {
        let Some(e) = hit.filter(|e| e != inside) else {
            break;
        };
        if matches!(e.text("AXRole").as_deref(), Some("AXLink" | "AXButton")) {
            return Err(failed(
                "there is a link at that place, and a click would open it. Select other words",
            ));
        }
        hit = e.element("AXParent").ok();
    }
    Ok(())
}

/// What is selected, as soon as it is what was meant. Apps differ in who knows it.
fn read_selection(
    s: &Session,
    hand: &Hand,
    part: &Element,
    is_right: impl Fn(&str) -> bool,
) -> Result<Option<String>, ControlError> {
    for _ in 0..6 {
        hand.rest(Duration::from_millis(30))?;
        for e in [Some(part.clone()), s.focused()].into_iter().flatten() {
            if let Some(now) = e.whole_text("AXSelectedText")
                && !now.is_empty()
                && is_right(&text::fold(&now))
            {
                return Ok(Some(now));
            }
        }
    }
    Ok(None)
}

/// A part of a text, in UTF-16 units, as accessibility counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Found {
    start: usize,
    length: usize,
    /// How often the words are there.
    count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Letter {
    at: usize,
    length: usize,
    /// Hebrew and Arabic: the text begins at its right side.
    runs_left: bool,
}

impl Found {
    fn all(length: usize) -> Self {
        Self {
            start: 0,
            length,
            count: 1,
        }
    }

    fn of(&self, all: &str) -> String {
        let units: Vec<u16> = all
            .encode_utf16()
            .skip(self.start)
            .take(self.length)
            .collect();
        String::from_utf16_lossy(&units)
    }

    fn ends(&self, all: &str) -> Option<(Letter, Letter)> {
        let mut at = 0;
        let inside = all.chars().filter_map(|c| {
            let letter = Letter {
                at,
                length: c.len_utf16(),
                runs_left: runs_left(c),
            };
            at += letter.length;
            let is_in = letter.at >= self.start && letter.at < self.start + self.length;
            // A space or a line break has no place of its own.
            (is_in && !c.is_whitespace()).then_some(letter)
        });
        inside.fold(None, |ends, letter| match ends {
            None => Some((letter, letter)),
            Some((first, _)) => Some((first, letter)),
        })
    }
}

fn runs_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')
}

/// Letters with the place where each came from.
struct Letters(Vec<(char, usize, usize)>);

impl Letters {
    fn exact(s: &str) -> Self {
        let mut at = 0;
        let letters = s.chars().map(|c| {
            let start = at;
            at += c.len_utf16();
            (c, start, at)
        });
        Self(letters.collect())
    }

    /// Case, the kind of quote and the amount of white space do not matter.
    fn loose(s: &str) -> Self {
        let mut out: Vec<(char, usize, usize)> = vec![];
        for (c, start, end) in Self::exact(s).0 {
            if c.is_whitespace() {
                match out.last_mut() {
                    Some((' ', _, last)) => *last = end,
                    _ => out.push((' ', start, end)),
                }
                continue;
            }
            // Names and values are shown without these, so the words cannot have them either.
            if c.is_control() || text::line(c.encode_utf8(&mut [0; 4]), 1).is_empty() {
                continue;
            }
            let c = match c {
                '‘' | '’' | '‚' => '\'',
                '“' | '”' | '„' => '"',
                c => c,
            };
            out.extend(c.to_lowercase().map(|c| (c, start, end)));
        }
        Self(out)
    }

    fn places(&self, wanted: &Self, from: usize) -> Vec<usize> {
        let n = wanted.0.len();
        if n == 0 {
            return vec![];
        }
        let fits = |at: usize| {
            let here = self.0[at..at + n].iter().map(|l| l.0);
            here.eq(wanted.0.iter().map(|l| l.0))
        };
        let (mut out, mut at) = (vec![], from);
        while at + n <= self.0.len() {
            if fits(at) {
                out.push(at);
                at += n;
            } else {
                at += 1;
            }
        }
        out
    }

    fn found(&self, first: usize, end: usize, count: usize) -> Option<Found> {
        let (start, end) = (self.0.get(first)?.1, self.0.get(end.checked_sub(1)?)?.2);
        Some(Found {
            start,
            length: end.checked_sub(start)?,
            count,
        })
    }
}

fn find(all: &str, wanted: &str) -> Option<Found> {
    let wanted = wanted.trim();
    let ways: [fn(&str) -> Letters; 2] = [Letters::exact, Letters::loose];
    let whole = ways.iter().find_map(|read| {
        let (all, wanted) = (read(all), read(wanted));
        let places = all.places(&wanted, 0);
        let first = *places.first()?;
        all.found(first, first + wanted.0.len(), places.len())
    });
    whole.or_else(|| {
        let (start, end) = ends(wanted)?;
        ways.iter().find_map(|read| {
            let (all, start, end) = (read(all), read(start), read(end));
            let (first, count, after) = if start.0.is_empty() {
                (0, 1, 0)
            } else {
                let places = all.places(&start, 0);
                let first = *places.first()?;
                (first, places.len(), first + start.0.len())
            };
            let last = if end.0.is_empty() {
                all.0.len()
            } else {
                all.places(&end, after).first()? + end.0.len()
            };
            all.found(first, last, count)
        })
    })
}

/// The two sides of `start … end`. One of them may be empty.
fn ends(wanted: &str) -> Option<(&str, &str)> {
    let (at, length) = ["…", "..."]
        .iter()
        .filter_map(|dots| Some((wanted.find(dots)?, dots.len())))
        .min()?;
    let rest = &wanted[at + length..];
    let after = ["…", "..."]
        .iter()
        .filter_map(|dots| Some(rest.rfind(dots)? + dots.len()))
        .max()
        .unwrap_or(0);
    let (start, end) = (wanted[..at].trim(), rest[after..].trim());
    (!start.is_empty() || !end.is_empty()).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(all: &str, wanted: &str) -> Option<(String, usize)> {
        find(all, wanted).map(|f| (f.of(all), f.count))
    }

    #[test]
    fn words_are_found_exactly_first_and_loosely_second() {
        let all = "dear sam,\nDear Sam,  the numbers\u{A0}are in";
        assert_eq!(part(all, "Dear Sam"), Some(("Dear Sam".into(), 1)));
        assert_eq!(part(all, "DEAR SAM"), Some(("dear sam".into(), 2)));
        assert_eq!(
            part(all, "sam, the numbers are"),
            Some(("Sam,  the numbers\u{A0}are".into(), 1))
        );
        assert_eq!(
            part("It’s “fine”", "it's \"fine\""),
            Some(("It’s “fine”".into(), 1))
        );
        assert_eq!(part(all, "Dana"), None);
        assert_eq!(part("", "x"), None);
        assert_eq!(part("xx xx xx", "xx"), Some(("xx".into(), 3)));
    }

    #[test]
    fn words_far_down_in_a_long_text_are_found() {
        let all = format!("{}Dear Sam, that is all.", "word ".repeat(6_000));
        let found = find(&all, "dear sam").unwrap();
        assert_eq!((found.start, found.length), (30_000, 8));
        let to_the_end = find(&all, "Dear Sam …").unwrap();
        assert_eq!((to_the_end.start, to_the_end.length), (30_000, 22));
    }

    #[test]
    fn positions_count_as_macos_counts() {
        let all = "🪂 é ש done 🪂";
        let found = find(all, "done").unwrap();
        // The parachute takes two units.
        assert_eq!((found.start, found.length), (7, 4));
        assert_eq!(part(all, "done 🪂"), Some(("done 🪂".into(), 1)));
        // A letter that becomes two when it is small.
        assert_eq!(part("İstanbul now", "now"), Some(("now".into(), 1)));
        assert_eq!(part("İSTANBUL NOW", "now"), Some(("NOW".into(), 1)));
    }

    #[test]
    fn dots_mean_everything_between() {
        let all = "One two three. Four five six. Four seven.";
        for dots in ["…", "..."] {
            assert_eq!(
                part(all, &format!("two {dots} five")),
                Some(("two three. Four five".into(), 1))
            );
        }
        assert_eq!(
            part(all, "Four … seven"),
            Some(("Four five six. Four seven".into(), 2))
        );
        assert_eq!(part(all, "Four seven …"), Some(("Four seven.".into(), 1)));
        assert_eq!(part(all, "… two"), Some(("One two".into(), 1)));
        assert_eq!(part(all, "five … two"), None, "in this order or not at all");
        assert_eq!(part(all, "…"), None);
        assert_eq!(
            part("Wait … what", "Wait … what"),
            Some(("Wait … what".into(), 1))
        );
    }

    #[test]
    fn letters_are_pressed_on_the_side_where_the_words_begin() {
        let all = " שלום Dana 🪂 ";
        let (first, last) = Found::all(all.encode_utf16().count()).ends(all).unwrap();
        assert_eq!((first.at, first.length, first.runs_left), (1, 1, true));
        assert_eq!((last.at, last.length, last.runs_left), (11, 2, false));
        assert_eq!(Found::all(1).ends(all), None, "nothing but a space");
        let letter = Rect {
            x: 10.0,
            y: 0.0,
            w: 8.0,
            h: 12.0,
        };
        assert_eq!(edge(letter, false), Point { x: 11.0, y: 6.0 });
        assert_eq!(edge(letter, true), Point { x: 17.0, y: 6.0 });
    }

    #[test]
    fn a_second_place_with_the_same_words_is_said() {
        let once = selected("Dear Sam", &Found::all(8));
        assert_eq!(
            once,
            Effect::Confirmed {
                detail: "selected \"Dear Sam\"".into()
            }
        );
        let found = find("a a a", "a").unwrap();
        let Effect::Confirmed { detail } = selected("a", &found) else {
            panic!("it was read back");
        };
        assert_eq!(detail, "selected \"a\", the first of 3");
    }
}
