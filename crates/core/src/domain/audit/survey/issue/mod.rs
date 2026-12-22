//! One issue of the repository, with what the audit reads of it.

use crate::domain::facts::{Assignees, Labels, LinkedBranches, Milestone};
use crate::domain::issue::{IssueNumber, Lifecycle};

/// The issues that block an issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockedBy {
    numbers: Vec<IssueNumber>,
    closed: Vec<IssueNumber>,
    unreadable: usize,
}

impl BlockedBy {
    /// The blockers of an issue.
    #[must_use]
    pub const fn new(blockers: Vec<IssueNumber>) -> Self {
        Self {
            numbers: blockers,
            closed: Vec::new(),
            unreadable: 0,
        }
    }

    /// These blockers, of which `closed` are closed (completed or not planned).
    #[must_use]
    pub fn with_closed(self, closed: Vec<IssueNumber>) -> Self {
        Self { closed, ..self }
    }

    /// These blockers plus `count` the token cannot read; each counts as open.
    #[must_use]
    pub fn with_unreadable(self, count: usize) -> Self {
        Self {
            unreadable: count,
            ..self
        }
    }
}

/// Where an issue sits in the tree: its release, its parent and its blockers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placement {
    milestone: Option<Milestone>,
    parent: Option<IssueNumber>,
    blocked_by: BlockedBy,
}

/// One issue of the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeIssue {
    number: IssueNumber,
    title: String,
    lifecycle: Lifecycle,
    labels: Labels,
    placement: Placement,
    assignees: Assignees,
    linked_branches: LinkedBranches,
}

impl TreeIssue {
    /// An issue with this number and lifecycle, no labels and no placement.
    #[must_use]
    pub fn new(number: IssueNumber, lifecycle: Lifecycle) -> Self {
        Self {
            number,
            title: String::new(),
            lifecycle,
            labels: Labels::default(),
            placement: Placement::default(),
            assignees: Assignees::default(),
            linked_branches: LinkedBranches::default(),
        }
    }

    /// This issue assigned to these users.
    #[must_use]
    pub fn with_assignees(self, assignees: Assignees) -> Self {
        Self { assignees, ..self }
    }

    /// This issue with these branches linked to it.
    #[must_use]
    pub fn with_linked_branches(self, linked_branches: LinkedBranches) -> Self {
        Self {
            linked_branches,
            ..self
        }
    }

    /// The users the issue is assigned to.
    #[must_use]
    pub const fn assignees(&self) -> &Assignees {
        &self.assignees
    }

    /// The branches linked to the issue.
    #[must_use]
    pub const fn linked_branches(&self) -> &LinkedBranches {
        &self.linked_branches
    }

    /// This issue with this title.
    #[must_use]
    pub fn with_title(self, title: &str) -> Self {
        Self {
            title: title.to_owned(),
            ..self
        }
    }

    /// This issue with these labels.
    #[must_use]
    pub fn with_labels(self, labels: Labels) -> Self {
        Self { labels, ..self }
    }

    /// This issue in this milestone.
    #[must_use]
    pub fn with_milestone(self, milestone: Milestone) -> Self {
        let placement = Placement {
            milestone: Some(milestone),
            ..self.placement
        };
        Self { placement, ..self }
    }

    /// This issue under this parent.
    #[must_use]
    pub fn with_parent(self, parent: IssueNumber) -> Self {
        let placement = Placement {
            parent: Some(parent),
            ..self.placement
        };
        Self { placement, ..self }
    }

    /// This issue blocked by these issues.
    #[must_use]
    pub fn with_blocked_by(self, blockers: BlockedBy) -> Self {
        let placement = Placement {
            blocked_by: blockers,
            ..self.placement
        };
        Self { placement, ..self }
    }

    /// The issue number.
    #[must_use]
    pub const fn number(&self) -> &IssueNumber {
        &self.number
    }

    /// The title of the issue; empty when it was not read.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The labels of the issue.
    #[must_use]
    pub const fn labels(&self) -> &Labels {
        &self.labels
    }

    /// Whether the issue is closed.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.lifecycle.is_closed()
    }

    /// The milestone of the issue, if it has one.
    #[must_use]
    pub const fn milestone(&self) -> Option<&Milestone> {
        self.placement.milestone.as_ref()
    }

    /// The parent, if the issue has one.
    #[must_use]
    pub fn parent(&self) -> Option<&IssueNumber> {
        self.placement.parent.as_ref()
    }

    /// The issues that block this one.
    pub fn blockers(&self) -> impl Iterator<Item = &IssueNumber> + '_ {
        self.placement.blocked_by.numbers.iter()
    }

    /// The blockers that are still open.
    pub fn open_blockers(&self) -> impl Iterator<Item = &IssueNumber> + '_ {
        let blocked_by = &self.placement.blocked_by;
        blocked_by
            .numbers
            .iter()
            .filter(|number| !blocked_by.closed.contains(number))
    }

    /// How many blockers the token could not read.
    #[must_use]
    pub const fn blockers_unreadable(&self) -> usize {
        self.placement.blocked_by.unreadable
    }
}
