//! Decides whether an input may happen. The only place a [`Permit`] can be made.
//!
//! One question decides: is this step final, and if so, did the person ask for it? Everything else runs. What a step does
//! is read from the real target, and what was asked for from the person's own words. The model's description of an action
//! is never consulted. See `docs/AUTONOMY.md`.

mod apps;
mod asked;
mod entity;
mod finding;
mod fit;
mod gate;
mod keys;
mod lexicon;
mod opinion;
mod origin;
mod permit;
mod place;
mod rules;
mod scene;
mod secret;
mod task;
mod text;
mod url;

pub use apps::{is_browser, is_lock_screen};
pub use entity::redact;
pub use finding::Until;
pub use fit::Unfit;
pub use gate::{AppRule, Aside, Context, Gate, GateError, HeadsUp, Verdict};
pub use permit::{Note, Permit};
pub use place::{Place, place_of};
pub use scene::{finds, is_address_line, only_moves_about, searches};
pub use secret::{holds_secret, names_secret, shield, speaks_of_signing_in};
pub use task::{
    asks_for_a_change, asks_for_leave, asks_to_create, asks_to_reach_others, asks_to_remove,
    boasts_of_sending, rules_something_out, says_it_was_sent_or_paid, takes_away, was_left_undone,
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
