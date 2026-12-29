//! Fields that hold a secret even though the app does not say so.

use crate::entity;
use crate::lexicon;
use crate::scene::{is_editable, is_static};
use crate::text::identifier_words;
use contract::Element;

/// Longer text is content, not the name of a field.
const FIELD_NAME: usize = 60;

/// True if the text speaks of a password, a one-time code or card details, in any language we cover.
pub fn names_secret(text: &str) -> bool {
    lexicon::PASSWORD.is_in(text) || lexicon::CODE_OR_CARD.is_in(text)
}

/// True if the text may be a secret itself: it speaks of one, or a card number stands in it. Such text is never kept.
pub fn holds_secret(text: &str) -> bool {
    names_secret(text) || entity::has_card_number(text)
}

/// True if the text is about signing in, as a button or a question may be. Where a page asks for a password, that part
/// belongs to the person.
pub fn speaks_of_signing_in(text: &str) -> bool {
    lexicon::SIGN_IN.is_in(text)
}

/// Mark such fields as secure and forget what they hold. Call this on everything that was read,
/// before it is remembered or shown to a model.
pub fn shield(elements: &mut [Element]) {
    for i in 0..elements.len() {
        if !elements[i].secure && is_secret(elements, i) {
            elements[i].secure = true;
            elements[i].value = None;
        }
    }
}

fn is_secret(elements: &[Element], i: usize) -> bool {
    let e = &elements[i];
    if !is_editable(&e.role) || is_static(&e.role) {
        return false;
    }
    let named = |s: &str| s.chars().count() <= FIELD_NAME && names_secret(s);
    named(&e.name)
        || e.identifier
            .as_deref()
            .is_some_and(|id| named(&identifier_words(id)))
        || label_before(elements, i).is_some_and(named)
}

/// The text just before a field without a name, which is how many pages label their fields.
pub(crate) fn label_before(elements: &[Element], i: usize) -> Option<&str> {
    let e = elements.get(i).filter(|e| e.name.trim().is_empty())?;
    let before = elements.get(i.checked_sub(1)?)?;
    (is_static(&before.role) && before.group == e.group).then_some(before.name.as_str())
}
