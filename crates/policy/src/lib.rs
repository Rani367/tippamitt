//! Decides whether an input may happen. The only place a [`Permit`] can be made.
//!
//! Risk is the maximum of what the rules say about the real target, its surroundings and the
//! person's own words. The model's description of an action is never consulted.

mod apps;
mod entity;
mod finding;
mod gate;
mod keys;
mod lexicon;
mod origin;
mod permit;
mod place;
mod rules;
mod scene;
mod secret;
mod task;
mod text;
mod url;

pub use entity::redact;
pub use gate::{AppRule, Context, Gate, GateError, Verdict};
pub use permit::Permit;
pub use place::{Place, place_of};
pub use scene::{finds, only_moves_about};
pub use secret::{names_secret, shield, speaks_of_signing_in};
pub use task::{
    asks_for_a_change, asks_to_reach_others, asks_to_remove, boasts_of_sending, reaches_others,
    rules_something_out, says_it_was_sent_or_paid, takes_away, was_left_undone,
};
pub use text::{clean, normalise, shorten};
pub use url::leads_to;

use contract::{ControlError, Effect};

/// Implemented by `control` for the real Mac and by fakes in tests.
pub trait Execute: Send + Sync {
    /// Checks the epoch again just before every posted event, then reads the result back.
    fn execute(&self, permit: Permit) -> Result<Effect, ControlError>;
    /// Release every held key and mouse button. Safe to call at any time.
    fn release_all(&self);
}
