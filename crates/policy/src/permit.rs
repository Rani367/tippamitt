use crate::lexicon::{INVITEE, RECIPIENT};
use crate::text::normalise;
use contract::{Epoch, Input};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// Proof that policy allowed one exact input. The executor accepts nothing else.
///
/// Fields are private and there is no public constructor, so no other crate can make one.
/// It is neither `Clone` nor deserialisable, and executing it consumes it.
///
/// ```compile_fail
/// let p = policy::Permit { input: todo!(), epoch: todo!(), digest: todo!(), note: todo!() };
/// ```
#[derive(Debug)]
pub struct Permit {
    input: Box<Input>,
    epoch: Epoch,
    digest: [u8; 32],
    note: Note,
}

/// What is known about a permitted input, for an honest report of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// It may reach other people or cost money, so it must not be done twice.
    pub goes_out: bool,
    /// What goes along with it, such as the text of a letter.
    pub details: Vec<(String, String)>,
    /// The details tell it from others of its kind. Two photos can both be liked with nothing else on the page to tell
    /// them apart, and nobody wants the same order placed twice.
    pub(crate) is_one_of_a_kind: bool,
    /// Words for somebody, which are the same letter even if a few of them differ.
    pub(crate) is_letter: bool,
}

impl Note {
    /// Says enough to tell one letter from another.
    pub(crate) fn is_recognisable(&self) -> bool {
        let has_details = self.details.iter().any(|(_, v)| !v.trim().is_empty());
        self.goes_out && self.is_one_of_a_kind && has_details
    }

    /// Whether this is the same thing once more, for the same people and in nearly the same words. A planner that has lost
    /// the thread writes "10 minutes" where it wrote "ten minutes" before.
    pub(crate) fn repeats(&self, other: &Self) -> bool {
        let is_like = |((name, a), (other_name, b)): (&(String, String), &(String, String))| {
            // Two groups that share most of their names are still not the same people.
            let is_text = !RECIPIENT.is_in(name) && !INVITEE.is_in(name);
            name == other_name && (a == b || (self.is_letter && is_text && is_reworded(a, b)))
        };
        self.goes_out == other.goes_out
            && self.is_one_of_a_kind == other.is_one_of_a_kind
            && self.details.len() == other.details.len()
            && self.details.iter().zip(&other.details).all(is_like)
    }
}

/// Two sentences that share most of their words. Names and short answers are only the same if they are equal, and another
/// number, such as an hour or a room, makes it another message. A number that only one of them has may be written out in the other.
fn is_reworded(a: &str, b: &str) -> bool {
    const SHORTEST: usize = 4;
    let (a, b) = (normalise(a), normalise(b));
    let (a, b): (HashSet<&str>, HashSet<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    let has_number_of_its_own = |a: &HashSet<&str>, b: &HashSet<&str>| {
        let is_number = |w: &&&str| w.chars().any(|c| c.is_ascii_digit());
        a.difference(b).any(|w| is_number(&w))
    };
    if has_number_of_its_own(&a, &b) && has_number_of_its_own(&b, &a) {
        return false;
    }
    let (shared, all) = (a.intersection(&b).count(), a.union(&b).count());
    a.len().min(b.len()) >= SHORTEST && shared * 5 >= all * 3
}

impl Permit {
    pub(crate) fn issue(input: Input, epoch: Epoch, note: Note) -> Self {
        let digest = digest(&input, epoch);
        Self {
            input: Box::new(input),
            epoch,
            digest,
            note,
        }
    }

    pub fn note(&self) -> &Note {
        &self.note
    }

    /// What it allows. Only for looking at: doing it takes the permit itself.
    pub fn input(&self) -> &Input {
        &self.input
    }

    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// Matches the approval the person saw. Any change to target or content changes it.
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }

    /// Consume the permit to act once.
    pub fn redeem(self) -> (Input, Epoch) {
        (*self.input, self.epoch)
    }
}

/// Binds an approval to one input in one epoch.
pub(crate) fn digest(input: &Input, epoch: Epoch) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(epoch.0.to_le_bytes());
    match serde_json::to_vec(input) {
        Ok(bytes) => h.update(bytes),
        // Cannot happen for `Input` today. The debug form still covers every field.
        Err(_) => h.update(format!("{input:?}")),
    }
    h.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_changes_with_content_and_epoch() {
        let app = |name: &str| contract::AppInfo {
            bundle_id: format!("test.{name}"),
            name: name.into(),
            pid: 1,
        };
        let key = |k: &str| Input::Key {
            app: app("Notes"),
            keys: k.into(),
        };
        let base = digest(&key("cmd+s"), Epoch(1));
        assert_eq!(base, digest(&key("cmd+s"), Epoch(1)));
        assert_ne!(base, digest(&key("cmd+w"), Epoch(1)));
        assert_ne!(base, digest(&key("cmd+s"), Epoch(2)));
        assert_eq!(
            Permit::issue(key("cmd+s"), Epoch(1), Note::default()).digest(),
            base
        );
        let elsewhere = Input::Key {
            app: app("Mail"),
            keys: "cmd+s".into(),
        };
        assert_ne!(base, digest(&elsewhere, Epoch(1)), "another app");
    }
}
