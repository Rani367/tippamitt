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
mod ending;
pub mod fastpath;
#[cfg(test)]
mod fixture;
mod forms;
mod grammar;
mod heed;
mod journal;
mod lesson;
mod look;
mod loops;
mod made;
mod memory;
mod myself;
mod route;
mod routine;
mod scribe;
mod session;
mod share;
mod snapshot;
mod talk;
mod times;
mod tongues;
mod verify;
mod witness;
mod words;
mod world;

pub use context::Asked;
pub use journal::{Entry as JournalEntry, Event as JournalEvent};
pub use loops::Limits;
pub use memory::{LONGEST_INSTRUCTIONS, LONGEST_NOTE, refusal};
pub use routine::{fill, label};
pub use session::{Config, Handle, Pace, spawn};
pub use snapshot::Budget;
pub use world::World;
