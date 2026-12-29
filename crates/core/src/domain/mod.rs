//! The rules of the issue lifecycle, over a snapshot of the Project.
//!
//! This layer imports only `std`: it never sees `gh`, JSON, TOML or the network.

pub mod actions;
#[cfg(feature = "agents")]
pub mod agents;
pub mod architecture;
pub mod audit;
pub mod card;
pub mod design;
pub mod facts;
pub mod issue;
pub mod links;
pub mod project;
pub mod ready;
pub mod release;
pub mod repo;
#[cfg(feature = "review")]
pub mod review;
pub mod snapshot;

pub use crate::domain::audit::{
    BlockedBy, IssueTree, Placement, Surface, Text, TextItem, Texts, TreeIssue,
};
pub use crate::domain::card::{Card, Cards, Standing};
pub use crate::domain::facts::{
    Assignees, Effort, Facts, Label, Labels, LinkedBranches, Milestone, Priority,
};
pub use crate::domain::issue::{
    IssueMigrationAction, IssueMigrationPlan, IssueNumber, Lifecycle, Role, StatusName, Statuses,
    StatusesError, UnknownStatus,
};
pub use crate::domain::links::{Blocker, Blockers, Links, Parent};
pub use crate::domain::repo::{
    DeleteReason, LabelDiff, MilestoneDiff, MilestoneState, Repo, RepoLabel, RepoLabelsSpec,
    RepoMilestone, RepoMilestoneSpec, RepoMilestonesSpec, RepoPlan, RepoPlanError, RepoSettings,
    RepoSpec, RepoState, SettingDiff,
};
pub use crate::domain::snapshot::{Branches, Closes, Closing, Snapshot};
