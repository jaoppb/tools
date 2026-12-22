//! The input of the engine: one issue as the fact schema sees it.

use std::collections::BTreeMap;
use std::fmt;

use crate::domain::{Card, Facts, IssueNumber, Links, Snapshot, StatusName};

/// A Project field value: a select option or a number.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    /// A single-select option name or text.
    Text(String),
    /// A number field.
    Number(i64),
}

/// Everything the schema exposes about one issue, before any rule runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
    /// The issue.
    pub number: IssueNumber,
    /// Whether the issue is closed.
    pub closed: bool,
    /// The board column; `None` when the issue is not a Project card.
    pub status: Option<StatusName>,
    /// The label names.
    pub labels: Vec<String>,
    /// The milestone title.
    pub milestone: Option<String>,
    /// The Project fields that are set. An unset field is absent.
    pub fields: BTreeMap<String, FieldValue>,
    /// The blockers and whether each is closed.
    pub blockers: Vec<(IssueNumber, bool)>,
    /// How many blockers the token could not read; each counts as open.
    pub blockers_unreadable: usize,
    /// The parent issue.
    pub parent: Option<IssueNumber>,
    /// The open pull requests that close the issue.
    pub prs: Vec<IssueNumber>,
    /// The logins of the assigned users.
    pub assignees: Vec<String>,
    /// The branches linked to the issue through GitHub's development links.
    pub linked_branches: Vec<String>,
    /// Every branch name of the issue's own repository; empty when the run
    /// did not read them.
    pub branches: Vec<String>,
    /// Whether the issue is a Project card; `None` when the run has no Project
    /// to ask or the issue was read on its own.
    pub in_project: Option<bool>,
}

impl Subject {
    /// The subject of a Project card.
    #[must_use]
    pub fn from_card(card: &Card, snapshot: &Snapshot) -> Self {
        Self {
            in_project: Some(true),
            ..Self::from_parts(
                card.number().clone(),
                card.is_closed(),
                Some(card.status().clone()),
                card.facts(),
                card.links(),
                snapshot.open_pulls_closing(card.number()),
            )
        }
        .with_branches(
            snapshot
                .branches_of(card.number().repo())
                .map(str::to_owned)
                .collect(),
        )
    }

    /// The subject of an issue from its facts and links: the one place that maps
    /// them onto the schema, for cards and for parents read on demand alike.
    #[must_use]
    pub fn from_parts(
        number: IssueNumber,
        closed: bool,
        status: Option<StatusName>,
        facts: &Facts,
        links: &Links,
        prs: Vec<IssueNumber>,
    ) -> Self {
        let mut fields = BTreeMap::new();
        if let Some(priority) = facts.priority_name() {
            fields.insert("Priority".to_owned(), FieldValue::Text(priority));
        }
        if let Some(points) = facts.effort_points() {
            fields.insert("Effort".to_owned(), FieldValue::Number(i64::from(points)));
        }
        Self {
            number,
            closed,
            status,
            labels: facts.labels().names().map(str::to_owned).collect(),
            milestone: facts.milestone_title(),
            fields,
            blockers: links
                .blockers()
                .iter()
                .map(|(number, closed)| (number.clone(), closed))
                .collect(),
            blockers_unreadable: links.blockers().unreadable(),
            parent: links.parent_number().cloned(),
            prs,
            assignees: facts.assignees().iter().map(str::to_owned).collect(),
            linked_branches: facts.linked_branches().iter().map(str::to_owned).collect(),
            branches: Vec::new(),
            in_project: None,
        }
    }

    /// This subject with the branch names of its own repository.
    #[must_use]
    pub fn with_branches(self, branches: Vec<String>) -> Self {
        Self { branches, ..self }
    }
}

/// Why a [`ParentResolver`] could not return an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The issue does not exist (deleted, transferred).
    NotFound,
    /// The token cannot read the repository the issue lives in.
    Forbidden,
    /// Anything else, a transient network failure included.
    Failed(String),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => out.write_str("not found"),
            Self::Forbidden => out.write_str("the token cannot read its repository"),
            Self::Failed(message) => out.write_str(message),
        }
    }
}

/// Fetches an issue that is not a Project card, on demand: a parent in another
/// repository or outside the Project. Only the parent chain is ever asked for.
///
/// # Contract
///
/// - Synchronous and object-safe: the engine holds a `&dyn ParentResolver`.
/// - The engine asks for each issue number at most once per run and caches the
///   answer, an error included, so an implementation needs no cache of its own
///   for a single run.
/// - Only issues on the parent chain of a card that the Project does not hold
///   are requested; never a subtree, never a child.
/// - Every [`ResolveError`] freezes the child that needed the parent (no status
///   change, a `Violation::ParentUnreadable` carrying the error) and, because a
///   frozen issue has no derived facts, its own children too. The engine never
///   retries: a transient failure costs that issue one run, and the next run
///   evaluates it again.
/// - Must not panic; report every failure as a [`ResolveError`].
pub trait ParentResolver {
    /// The subject of `number`.
    ///
    /// # Errors
    ///
    /// A [`ResolveError`] when the issue cannot be read.
    fn fetch(&self, number: &IssueNumber) -> Result<Subject, ResolveError>;
}
