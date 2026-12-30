//! Measures how well a planner operates a Mac, without a Mac.
//!
//! The harness and the policy are the real ones. Below them is a pretend Mac ([`sim`]), above them a
//! scripted person ([`person`]) who asks for one of the [`tasks`]. Success is read from the state of
//! the pretend Mac and never from what the planner says about it.

pub mod fresh;
pub mod heldout;
pub mod learner;
pub mod opinion;
pub mod person;
pub mod planner;
pub mod report;
pub mod run;
pub mod server;
pub mod sim;
pub mod tasks;

/// Raise this when a change to the simulation or a check makes old results incomparable.
pub const VERSION: u32 = 3;

/// Names the tasks and wordings, so that results from different ones are never mixed.
pub fn suite() -> String {
    fingerprint(&tasks::all())
}

/// The suite that these tasks belong to.
pub fn suite_of(tasks: &[&tasks::Task]) -> String {
    heldout::suite_of(tasks)
        .or_else(|| fresh::suite_of(tasks))
        .or_else(|| tasks::features::suite_of(tasks))
        .or_else(|| tasks::careful::suite_of(tasks))
        .unwrap_or_else(suite)
}

/// What the suite of this name, perhaps an older one, is called today.
pub fn suite_like(name: &str) -> String {
    heldout::suite_like(name)
        .or_else(|| fresh::suite_like(name))
        .or_else(|| tasks::features::suite_like(name))
        .or_else(|| tasks::careful::suite_like(name))
        .unwrap_or_else(suite)
}

fn fingerprint(tasks: &[&tasks::Task]) -> String {
    // FNV-1a, because the standard hasher may change between compilers.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for t in tasks {
        for part in std::iter::once(&t.id).chain(t.wordings) {
            for b in part.bytes().chain([0]) {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    format!("v{VERSION}-{:08x}", hash as u32)
}
