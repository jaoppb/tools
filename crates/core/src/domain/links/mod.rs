//! How an issue relates to others: its blockers and its parent.

use crate::domain::issue::{IssueNumber, Lifecycle, Role};

/// An issue that must close before another one can be Ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocker {
    number: IssueNumber,
    lifecycle: Lifecycle,
}

impl Blocker {
    /// A blocker with this number and lifecycle. A blocker from another
    /// repository is built as open, so nothing is promoted by mistake.
    #[must_use]
    pub fn new(number: IssueNumber, lifecycle: Lifecycle) -> Self {
        Self { number, lifecycle }
    }

    /// The number of the blocking issue.
    #[must_use]
    pub const fn number(&self) -> &IssueNumber {
        &self.number
    }
}

/// The blockers of one issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blockers {
    known: Vec<Blocker>,
    unreadable: usize,
}

impl Blockers {
    /// The blockers of an issue.
    #[must_use]
    pub const fn new(blockers: Vec<Blocker>) -> Self {
        Self {
            known: blockers,
            unreadable: 0,
        }
    }

    /// These blockers plus `count` the token cannot read (GitHub answers
    /// `null` for them). Each counts as open, so the Ready gate fails closed.
    #[must_use]
    pub fn with_unreadable(self, count: usize) -> Self {
        Self {
            unreadable: count,
            ..self
        }
    }

    /// How many blockers could not be read.
    #[must_use]
    pub const fn unreadable(&self) -> usize {
        self.unreadable
    }

    /// The blockers: each issue number with whether it is closed.
    pub fn iter(&self) -> impl Iterator<Item = (&IssueNumber, bool)> {
        self.known
            .iter()
            .map(|blocker| (&blocker.number, blocker.lifecycle.is_closed()))
    }

    /// Whether every blocker is closed. No blockers counts as closed; a
    /// blocker that could not be read counts as open.
    #[must_use]
    pub fn all_closed(&self) -> bool {
        self.unreadable == 0
            && self
                .known
                .iter()
                .all(|blocker| blocker.lifecycle.is_closed())
    }
}

/// The parent of an issue and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parent {
    number: IssueNumber,
    role: Role,
}

impl Parent {
    /// A parent with this number and role.
    #[must_use]
    pub fn new(number: IssueNumber, role: Role) -> Self {
        Self { number, role }
    }
}

/// The blockers and the parent of one issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Links {
    blockers: Blockers,
    parent: Option<Parent>,
}

impl Links {
    /// Links with these blockers and no parent.
    #[must_use]
    pub const fn new(blockers: Blockers) -> Self {
        Self {
            blockers,
            parent: None,
        }
    }

    /// These links with a parent.
    #[must_use]
    pub fn with_parent(self, parent: Parent) -> Self {
        Self {
            parent: Some(parent),
            ..self
        }
    }

    /// Whether every blocker is closed.
    #[must_use]
    pub fn unblocked(&self) -> bool {
        self.blockers.all_closed()
    }

    /// The blockers.
    #[must_use]
    pub const fn blockers(&self) -> &Blockers {
        &self.blockers
    }

    /// The number of the parent issue, whatever it is.
    #[must_use]
    pub fn parent_number(&self) -> Option<&IssueNumber> {
        self.parent.as_ref().map(|parent| &parent.number)
    }

    /// The story this issue is a task of, if its parent is a story.
    #[must_use]
    pub fn story(&self) -> Option<&IssueNumber> {
        self.parent
            .as_ref()
            .filter(|parent| matches!(parent.role, Role::Story))
            .map(|parent| &parent.number)
    }
}
