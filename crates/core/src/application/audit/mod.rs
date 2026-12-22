//! The audit use case and the ports it reads the repository through: the
//! issues and the Project. The rules are the `[[workflow.audit]]` rules of the
//! workflow, evaluated by the engine.

use std::collections::BTreeMap;
use std::fmt;

use crate::application::{ProjectState, SyncError};
use crate::domain::{IssueNumber, IssueTree, Snapshot, TreeIssue};
use crate::workflow::{AuditExplain, Engine, IssueAudit, ParentResolver, Subject, Workflow};

/// Why an audit could not run.
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    /// The repository's issues could not be read.
    #[error("cannot read the issues of the repository: {reason}")]
    Issues {
        /// What went wrong, in the words of the adapter.
        reason: String,
    },
    /// The Project could not be read.
    #[error("cannot read the Project: {reason}")]
    Project {
        /// What went wrong, in the words of the adapter.
        reason: String,
    },
}

/// The repository's issues as the audit sees them.
///
/// It has no method that writes anything, so the audit cannot change an issue.
/// The method is synchronous for the reason the sync's port is.
pub trait RepositoryIssues {
    /// Reads every issue of the repository, open and closed, or fails. It never
    /// returns part of the data.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError::Issues`] when the issues cannot be read in full.
    fn issues(&self) -> Result<IssueTree, AuditError>;
}

/// What an audit found: one line per rule broken and per issue that froze.
#[derive(Debug, Clone)]
pub struct Report {
    lines: Vec<String>,
    issues: Vec<IssueAudit>,
}

impl Report {
    /// The report of these audited issues, sorted by issue number; each
    /// issue's findings stay in rule order.
    #[must_use]
    pub fn new(mut issues: Vec<IssueAudit>) -> Self {
        issues.sort_by(|first, second| first.number().cmp(second.number()));
        let lines = issues
            .iter()
            .flat_map(|issue| match issue.frozen() {
                Some(cause) => vec![format!("{} frozen: {cause}", issue.number())],
                None => issue.findings().iter().map(ToString::to_string).collect(),
            })
            .collect();
        Self { lines, issues }
    }

    /// One line per finding, in report order.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The exit code of the run: 0 when nothing was found and 1 otherwise.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        u8::from(!self.lines.is_empty())
    }

    /// The audits whose issue `wanted` selects.
    pub fn explain(&self, wanted: impl Fn(&IssueNumber) -> bool) -> Vec<&AuditExplain> {
        self.issues
            .iter()
            .filter(|issue| wanted(issue.number()))
            .map(IssueAudit::explain)
            .collect()
    }
}

/// Two reports are equal when they print the same lines.
impl PartialEq for Report {
    fn eq(&self, other: &Self) -> bool {
        self.lines == other.lines
    }
}

impl Eq for Report {}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.lines.is_empty() {
            return writeln!(formatter, "no violations found");
        }
        for line in &self.lines {
            writeln!(formatter, "{line}")?;
        }
        match self.lines.len() {
            1 => writeln!(formatter, "1 violation"),
            count => writeln!(formatter, "{count} violations"),
        }
    }
}

/// Reads the repository and the Project, runs the audit rules and reports.
#[derive(Debug)]
pub struct Audit<I, P, R> {
    issues: I,
    project: Option<P>,
    resolver: R,
    workflow: Workflow,
}

impl<I: RepositoryIssues, P: ProjectState, R: ParentResolver> Audit<I, P, R> {
    /// An audit over these sources under this workflow. `resolver` reads the
    /// parents the issues do not hold. Without a Project, `issue.in_project`
    /// is `null`.
    #[must_use]
    pub const fn new(issues: I, project: Option<P>, resolver: R, workflow: Workflow) -> Self {
        Self {
            issues,
            project,
            resolver,
            workflow,
        }
    }

    /// Reads every source and reports every rule broken. It writes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when the issues or the Project cannot be read.
    pub fn run(&self) -> Result<Report, AuditError> {
        let tree = self.issues.issues()?;
        let snapshot = self
            .project
            .as_ref()
            .map(|project| project.snapshot().map_err(project_failure))
            .transpose()?;
        let subjects = subjects(&tree, snapshot.as_ref());
        let audit = Engine::new(&self.workflow, &self.resolver).audit(&subjects);
        Ok(Report::new(audit.iter().cloned().collect()))
    }
}

/// Every issue as the engine sees it: structure from the issue, and status,
/// fields and pull requests from its card when the Project has one. A blocker
/// the issues do not hold counts as open.
fn subjects(tree: &IssueTree, snapshot: Option<&Snapshot>) -> Vec<Subject> {
    let closed: BTreeMap<&IssueNumber, bool> = tree
        .iter()
        .map(|issue| (issue.number(), issue.is_closed()))
        .collect();
    tree.iter()
        .map(|issue| {
            let card = snapshot.and_then(|snapshot| snapshot.card(issue.number()));
            let base = match (card, snapshot) {
                (Some(card), Some(snapshot)) => Subject::from_card(card, snapshot),
                _ => Subject::from_parts(
                    issue.number().clone(),
                    issue.is_closed(),
                    None,
                    &crate::domain::Facts::default(),
                    &crate::domain::Links::default(),
                    Vec::new(),
                ),
            };
            subject_of(issue, base, &closed, snapshot.map(|_| card.is_some()))
        })
        .collect()
}

fn subject_of(
    issue: &TreeIssue,
    base: Subject,
    closed: &BTreeMap<&IssueNumber, bool>,
    in_project: Option<bool>,
) -> Subject {
    Subject {
        number: issue.number().clone(),
        closed: issue.is_closed(),
        labels: issue.labels().names().map(str::to_owned).collect(),
        milestone: issue.milestone().map(ToString::to_string),
        blockers: issue
            .blockers()
            .map(|blocker| {
                (
                    blocker.clone(),
                    closed.get(blocker).copied().unwrap_or(false),
                )
            })
            .collect(),
        blockers_unreadable: issue.blockers_unreadable(),
        parent: issue.parent().cloned(),
        assignees: issue.assignees().iter().map(str::to_owned).collect(),
        linked_branches: issue.linked_branches().iter().map(str::to_owned).collect(),
        in_project,
        ..base
    }
}

fn project_failure(error: SyncError) -> AuditError {
    let reason = match error {
        SyncError::Read { reason } => reason,
        other @ (SyncError::Write { .. } | SyncError::Labels { .. }) => other.to_string(),
    };
    AuditError::Project { reason }
}
