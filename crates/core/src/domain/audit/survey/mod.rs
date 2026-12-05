//! The repository's issues, as the audit reads them.

pub mod issue;

use crate::domain::audit::survey::issue::TreeIssue;
use crate::domain::issue::IssueNumber;

/// Every issue of the repository, open and closed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IssueTree(Vec<TreeIssue>);

impl IssueTree {
    /// The issues of a repository.
    #[must_use]
    pub const fn new(issues: Vec<TreeIssue>) -> Self {
        Self(issues)
    }

    /// The issue with this number, if the repository has it.
    #[must_use]
    pub fn find(&self, number: &IssueNumber) -> Option<&TreeIssue> {
        self.0.iter().find(|issue| issue.number() == number)
    }

    /// The issues in the order they were read.
    pub fn iter(&self) -> impl Iterator<Item = &TreeIssue> {
        self.0.iter()
    }

    /// Consumes the tree, returning the issues.
    #[must_use]
    pub fn into_issues(self) -> Vec<TreeIssue> {
        self.0
    }
}

impl IntoIterator for IssueTree {
    type Item = TreeIssue;
    type IntoIter = std::vec::IntoIter<TreeIssue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
