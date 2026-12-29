//! The traits the harness runs on.

use contract::{ControlError, Draw, Guard, Perceive, Planner, keep::Shelf};
use policy::Execute;
use std::sync::Arc;
use tokio::task::JoinHandle;

#[derive(Clone)]
pub struct World {
    pub perceive: Arc<dyn Perceive>,
    pub execute: Arc<dyn Execute>,
    /// The epoch counter that `execute` checks too, and not another one.
    pub guard: Arc<dyn Guard>,
    pub planner: Arc<dyn Planner>,
    /// Draws over other apps.
    pub draw: Arc<dyn Draw>,
    /// What the person wants kept: memory and routines.
    pub shelf: Arc<dyn Shelf>,
}

pub(crate) type Blocking<T> = JoinHandle<Result<T, ControlError>>;

/// Accessibility calls block, sometimes for a long time, so they never run on an async thread.
pub(crate) fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ControlError> + Send + 'static,
) -> Blocking<T> {
    tokio::task::spawn_blocking(work)
}

pub(crate) fn joined<T>(
    result: Result<Result<T, ControlError>, tokio::task::JoinError>,
) -> Result<T, ControlError> {
    result.unwrap_or_else(|e| {
        tracing::error!(error = %e, "a blocking call failed");
        Err(ControlError::Failed {
            message: "an internal call failed".into(),
        })
    })
}
