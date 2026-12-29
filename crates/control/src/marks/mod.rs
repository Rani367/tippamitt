//! Lines and notes over other apps, which stay with what they belong to. They only show something, and never touch what
//! is under them.

mod follow;
pub(crate) mod ink;
pub(crate) mod paint;
mod place;
pub(crate) mod scene;

pub use follow::Board;
pub use paint::Words;
pub use scene::Placed;
