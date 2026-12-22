//! The pending close of a release milestone: a final bump declares the release's milestone
//! closed while GitHub keeps it open until the next sync, and `check` must not call that drift
//! while nothing but the release's bump issue is open in it.

use crate::domain::release::Version;
use crate::domain::release::issue::is_bump_issue;
use crate::domain::repo::{MilestoneDiff, MilestoneState};

/// An open issue or pull request of a milestone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestoneItem {
    /// Its title.
    pub title: String,
    /// Its body.
    pub body: String,
    /// Whether it is a pull request.
    pub pull_request: bool,
}

/// What a live milestone still has open.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MilestoneItems {
    /// The open items that were read.
    pub items: Vec<MilestoneItem>,
    /// How many open items there are beyond `items`.
    pub more: u64,
}

/// The one release milestone whose close may still be pending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingClose {
    /// The milestone title of the final release the checkout is at.
    pub milestone: String,
    /// That release's version, as its bump issue names it.
    pub version: Version,
    /// The title the bump issue is filed under.
    pub issue_title: String,
}

impl PendingClose {
    /// Whether `diff` is nothing but this milestone being declared closed and open on GitHub.
    #[must_use]
    pub fn matches(&self, diff: &MilestoneDiff) -> bool {
        matches!(
            diff,
            MilestoneDiff::Update { current, desired }
                if desired.title == self.milestone
                    && current.title == desired.title
                    && current.description == desired.description
                    && current.state == MilestoneState::Open
                    && desired.state == MilestoneState::Closed
        )
    }

    /// Whether what is still open allows the close to wait: nothing, or the bump issue alone.
    #[must_use]
    pub fn allows(&self, open: &MilestoneItems) -> bool {
        open.more == 0
            && match open.items.as_slice() {
                [] => true,
                [item] => {
                    !item.pull_request
                        && is_bump_issue(&self.version, &self.issue_title, &item.title, &item.body)
                }
                _ => false,
            }
    }
}
