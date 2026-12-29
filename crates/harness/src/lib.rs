//! Runs a task: what the model sees, what it may do next, and when it is really finished.
//!
//! The harness never posts input. It asks `policy` for a [`policy::Permit`] and hands that to an
//! [`policy::Execute`]. Everything it knows about the Mac comes through [`contract::Perceive`].

mod ask;
mod codec;
mod context;
mod days;
#[cfg(feature = "dev")]
pub mod dev;
mod diff;
mod effects;
pub mod fastpath;
#[cfg(test)]
mod fixture;
mod grammar;
mod journal;
mod look;
mod loops;
mod scribe;
mod session;
mod snapshot;
mod times;
mod verify;
mod witness;
mod words;
mod world;

pub use journal::{Entry as JournalEntry, Event as JournalEvent};
pub use loops::Limits;
pub use session::{Config, Handle, Pace, spawn};
pub use snapshot::Budget;
pub use world::World;
