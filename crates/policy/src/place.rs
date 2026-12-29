//! Where a control stands in its window. "Renew" alone does not say what, but the row it is in does, or the words
//! beside it.

use crate::apps;
use crate::scene::{is_static, is_toggle};
use crate::text::shorten;
use contract::{Element, Ref};
use std::fmt;

/// The surroundings that tell one control from others with the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The row it belongs to, if it is part of a list.
    pub row: Option<Ref>,
    /// The words of that row, or those beside or above the control. Cleaned and short.
    pub words: String,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let how = if self.row.is_some() { "in" } else { "beside" };
        write!(f, "{how} “{}”", self.words)
    }
}

const LONGEST: usize = 120;

/// Everything an element says, including what is inside it. Lists name a row by its columns and keep the file name in
/// a field below it.
pub(crate) fn texts_in(elements: &[Element], r: Ref) -> Vec<&str> {
    let Some(at) = elements.iter().position(|e| e.r == r) else {
        return Vec::new();
    };
    let depth = elements[at].depth;
    let inside = elements[at + 1..].iter().take_while(|e| e.depth > depth);
    std::iter::once(&elements[at])
        .chain(inside)
        .flat_map(|e| [Some(e.name.as_str()), e.value.as_deref()])
        .flatten()
        .filter(|t| !t.trim().is_empty())
        .collect()
}

/// Whether two elements stand next to each other. `None` if a place is not known.
pub(crate) fn on_one_line(a: &Element, b: &Element) -> Option<bool> {
    let (a, b) = a.frame.zip(b.frame)?;
    let shared = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    Some(shared > 0.0 && shared >= a.h.min(b.h) * 0.5)
}

/// The place of an element, or `None` if its window says nothing about it.
pub fn place_of(elements: &[Element], r: Ref) -> Option<Place> {
    let at = elements.iter().position(|e| e.r == r)?;
    in_row(elements, at).or_else(|| beside(elements, at))
}

fn speaks(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

fn in_row(elements: &[Element], at: usize) -> Option<Place> {
    let mut depth = elements[at].depth;
    let mut outer = elements[..at].iter().rev().filter(|e| {
        let is_outer = e.depth < depth;
        depth = depth.min(e.depth);
        is_outer
    });
    let row = outer.find(|e| matches!(e.role.as_str(), "row" | "listitem" | "treeitem"))?;
    let texts = texts_in(elements, row.r);
    let document = texts.iter().find_map(|t| apps::document_name(t));
    let words = document.or_else(|| texts.iter().copied().find(|t| speaks(t)))?;
    Some(Place {
        row: Some(row.r),
        words: shorten(words, LONGEST),
    })
}

fn beside(elements: &[Element], at: usize) -> Option<Place> {
    const MOST: usize = 3;
    const ABOVE: f64 = 120.0;
    let me = &elements[at];
    if !is_toggle(&me.role) && !matches!(me.role.as_str(), "button" | "link" | "popup") {
        return None;
    }
    let is_label = |e: &&Element| {
        (is_static(&e.role) || matches!(e.role.as_str(), "link" | "tab" | "image"))
            && speaks(&e.name)
    };
    // The words between this control and the next one like it belong to this one.
    let twin = |e: &Element| e.role == me.role && e.name == me.name;
    let (before, after) = (&elements[..at], &elements[at + 1..]);
    let before = &before[before.iter().rposition(twin).map_or(0, |i| i + 1)..];
    let after = &after[..after.iter().position(twin).unwrap_or(after.len())];
    let on_my_line = |some: &[Element]| -> Vec<String> {
        let labels = some.iter().filter(is_label);
        labels
            .filter(|e| on_one_line(e, me) == Some(true))
            .map(|e| e.name.clone())
            .collect()
    };
    // In a grid the name of a thing stands above its button.
    let is_above = |e: &&Element| {
        e.frame.zip(me.frame).is_some_and(|(a, b)| {
            let gap = b.y - (a.y + a.h);
            a.x < b.x + b.w && b.x < a.x + a.w && (0.0..=ABOVE).contains(&gap)
        })
    };
    let mut texts = on_my_line(before);
    if texts.is_empty() {
        texts = on_my_line(after);
    }
    if texts.is_empty() {
        let above = before.iter().filter(is_label).rfind(is_above);
        texts.extend(above.map(|e| e.name.clone()));
    }
    texts.truncate(MOST);
    (!texts.is_empty()).then(|| Place {
        row: None,
        words: shorten(&texts.join(", "), LONGEST),
    })
}
