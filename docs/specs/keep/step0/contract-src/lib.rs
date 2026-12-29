//! Shared vocabulary between perception, planning, policy, execution and the UI.
//! This crate holds data and traits only. It performs no I/O.

pub mod action;
pub mod keep;
pub mod marks;
pub mod model;
pub mod screen;
pub mod ui;
pub mod voice;
pub mod words;
pub mod world;

pub use action::*;
pub use marks::*;
pub use model::*;
pub use screen::*;
pub use world::*;

/// Bumped by new user speech, takeover and stop. Work carrying an older epoch must be dropped.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Epoch(pub u64);
