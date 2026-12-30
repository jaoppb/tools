//! The use cases of `tools agents` and the ports they reach Herdr, the state file, the
//! forge and git through.

mod cleanup;
mod delivery;
mod failure;
mod finish;
mod overlap;
mod ports;
mod pull_request;
mod scratch;
mod send;
mod spawn;
mod status;

pub use cleanup::{CleanupReport, CleanupRequest, cleanup};
pub use delivery::{Delivery, DeliveryError, Waits, deliver};
pub use failure::Failure;
pub use finish::{FinishError, FinishRequest, Finished, finish};
pub use overlap::{Overlap, overlap};
pub use ports::{
    AgentInfo, AgentStatus, Checks, ForgeError, ForgePort, GitPort, GitPortError, HerdrError,
    HerdrPort, MergeMethod, Mergeable, PullRequest, PullRequestState, StateError, StatePort,
    Worktree,
};
pub use pull_request::{Gate, Merged, Verdict, check, merge};
pub use send::{SendError, Sent, send};
pub use spawn::{SpawnError, SpawnRequest, Spawned, spawn};
pub use status::{StatusError, StatusReport, TaskStatus, status};
