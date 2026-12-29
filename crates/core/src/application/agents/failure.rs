//! Why `pr`, `cleanup` and `overlap` stop.

use crate::domain::agents::{Run, Task};

use super::ports::{ForgeError, GitPortError, HerdrError, StateError};

/// A verb that refused, or could not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// The verb will not do what was asked.
    #[error("{0}")]
    Refused(String),
    /// The task is not in the run.
    #[error("task {0} is not in the run")]
    UnknownTask(u64),
    /// Herdr failed.
    #[error(transparent)]
    Herdr(#[from] HerdrError),
    /// The forge failed.
    #[error(transparent)]
    Forge(#[from] ForgeError),
    /// Git failed.
    #[error(transparent)]
    Git(#[from] GitPortError),
    /// The state cannot be read or written.
    #[error(transparent)]
    State(#[from] StateError),
}

/// Task `id` of `run`.
pub(super) fn task_of(run: &Run, id: u64) -> Result<&Task, Failure> {
    run.task(id).ok_or(Failure::UnknownTask(id))
}

/// The branch the run's work merges into.
pub(super) fn base_of(run: &Run) -> &str {
    run.base.as_deref().unwrap_or("main")
}
