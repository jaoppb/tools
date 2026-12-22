//! The read-only picture of the Project that the rules look at.

use std::collections::BTreeMap;

use crate::domain::card::{Card, Cards};
use crate::domain::issue::{IssueNumber, StatusName};
use crate::domain::repo::Repo;

/// The branch names of each repository the run reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Branches(BTreeMap<Repo, Vec<String>>);

impl Branches {
    /// No branches known.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// These branches with the names `names` for `repo`.
    #[must_use]
    pub fn with_repo(mut self, repo: Repo, names: Vec<String>) -> Self {
        self.0.insert(repo, names);
        self
    }

    /// The branch names of `repo`; empty for a repository that was not read.
    pub fn of(&self, repo: &Repo) -> impl Iterator<Item = &str> {
        self.0.get(repo).into_iter().flatten().map(String::as_str)
    }
}

/// An open pull request and the issue it closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closes {
    pull: IssueNumber,
    issue: IssueNumber,
}

impl Closes {
    /// The open pull request `pull` closes `issue`.
    #[must_use]
    pub const fn new(pull: IssueNumber, issue: IssueNumber) -> Self {
        Self { pull, issue }
    }

    /// The pull request.
    #[must_use]
    pub const fn pull(&self) -> &IssueNumber {
        &self.pull
    }

    /// The issue it closes.
    #[must_use]
    pub const fn issue(&self) -> &IssueNumber {
        &self.issue
    }
}

/// The open pull requests and the issues they close.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Closing(Vec<Closes>);

impl Closing {
    /// The closing references of the open pull requests.
    #[must_use]
    pub const fn new(references: Vec<Closes>) -> Self {
        Self(references)
    }

    /// The open pull requests that close this issue.
    pub fn pulls_of<'a>(&'a self, issue: &'a IssueNumber) -> impl Iterator<Item = &'a IssueNumber> {
        self.0
            .iter()
            .filter(move |closes| closes.issue == *issue)
            .map(|closes| &closes.pull)
    }
}

/// The cards of the Project and the issues that open pull requests close.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    cards: Cards,
    closing: Closing,
    branches: Branches,
}

impl Snapshot {
    /// A snapshot of these cards and closing references.
    #[must_use]
    pub const fn new(cards: Cards, closing: Closing) -> Self {
        Self {
            cards,
            closing,
            branches: Branches::new(),
        }
    }

    /// This snapshot with the branch names of the repositories.
    #[must_use]
    pub fn with_branches(self, branches: Branches) -> Self {
        Self { branches, ..self }
    }

    /// The branch names of the repository `repo`.
    pub fn branches_of(&self, repo: &Repo) -> impl Iterator<Item = &str> {
        self.branches.of(repo)
    }

    /// The cards in Project order.
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter()
    }

    /// The card of this issue, if the Project has it.
    #[must_use]
    pub fn card(&self, number: &IssueNumber) -> Option<&Card> {
        self.cards.find(number)
    }

    /// The open pull requests that close this issue.
    #[must_use]
    pub fn open_pulls_closing(&self, number: &IssueNumber) -> Vec<IssueNumber> {
        self.closing.pulls_of(number).cloned().collect()
    }

    /// This snapshot with the card of `number` moved to `status`.
    #[must_use]
    pub fn with_status(self, number: &IssueNumber, status: &StatusName) -> Self {
        Self {
            cards: self.cards.with_status(number, status),
            ..self
        }
    }

    /// This snapshot with the card of `number` holding exactly `labels`.
    #[must_use]
    pub fn with_labels(self, number: &IssueNumber, labels: &[String]) -> Self {
        Self {
            cards: self.cards.with_labels(number, labels),
            ..self
        }
    }
}
