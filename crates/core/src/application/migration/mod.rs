//! Issue label migration application service and port.

use std::collections::BTreeMap;
use std::fmt;

use crate::domain::audit::survey::IssueTree;
use crate::domain::issue::IssueNumber;
use crate::domain::issue::migration::IssueMigrationPlan;

/// Migration execution mode: preview changes or apply them to GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueMigrationMode {
    /// Preview label differences without mutating remote state.
    Preview,
    /// Apply label updates to GitHub issues.
    Apply,
}

/// Why issue migration failed.
#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    /// An issue's labels could not be updated.
    #[error("cannot update labels on {issue}: {reason}{}", resume_hint(*.applied))]
    Update {
        /// The issue or pull request coordinate.
        issue: IssueNumber,
        /// What went wrong.
        reason: String,
        /// How many items were already rewritten before this failure. The port reports 0; the
        /// migrator fills it in.
        applied: usize,
    },
}

fn resume_hint(applied: usize) -> String {
    if applied == 0 {
        String::new()
    } else {
        format!("; {applied} already rewritten, run `tools issues migrate` again to resume")
    }
}

/// Port for mutating issue labels on GitHub.
pub trait IssueMigrationPort {
    /// Sets all labels of an issue, replacing any existing labels.
    ///
    /// # Errors
    ///
    /// Returns [`MigrationError::Update`] if the mutation fails.
    fn set_labels(&self, issue: &IssueNumber, labels: &[String]) -> Result<(), MigrationError>;
}

impl<T: IssueMigrationPort> IssueMigrationPort for &T {
    fn set_labels(&self, issue: &IssueNumber, labels: &[String]) -> Result<(), MigrationError> {
        (**self).set_labels(issue, labels)
    }
}

/// Outcome of running issue label migration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueMigrationOutcome {
    mode: IssueMigrationMode,
    plan: IssueMigrationPlan,
}

impl IssueMigrationOutcome {
    /// Creates a new outcome.
    #[must_use]
    pub const fn new(mode: IssueMigrationMode, plan: IssueMigrationPlan) -> Self {
        Self { mode, plan }
    }

    /// The migration execution mode.
    #[must_use]
    pub const fn mode(&self) -> IssueMigrationMode {
        self.mode
    }

    /// The migration plan.
    #[must_use]
    pub const fn plan(&self) -> &IssueMigrationPlan {
        &self.plan
    }
}

impl fmt::Display for IssueMigrationOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.plan.is_empty() {
            return write!(
                f,
                "All issues and pull requests already match the configured label taxonomy."
            );
        }

        let count = self.plan.len();
        let issues_str = if count == 1 { "item" } else { "items" };

        match self.mode {
            IssueMigrationMode::Preview => {
                writeln!(f, "Label migration plan ({count} {issues_str} to update):")?;
                for action in self.plan.actions() {
                    writeln!(f, "  {action}")?;
                }
                write!(f, "Run `tools issues migrate` to execute these changes.")
            }
            IssueMigrationMode::Apply => {
                writeln!(f, "Applied label migrations to {count} {issues_str}:")?;
                for action in self.plan.actions() {
                    writeln!(f, "  {action}")?;
                }
                Ok(())
            }
        }
    }
}

/// Orchestrates issue label migration across a tree of issues.
pub struct IssueMigrator<P> {
    port: P,
    migrations: BTreeMap<String, String>,
}

impl<P: IssueMigrationPort> IssueMigrator<P> {
    /// Creates a new migrator.
    #[must_use]
    pub const fn new(port: P, migrations: BTreeMap<String, String>) -> Self {
        Self { port, migrations }
    }

    /// Evaluates issues and applies migrations if running in Apply mode.
    ///
    /// # Errors
    ///
    /// Returns [`MigrationError`] if updating an issue's labels fails.
    pub fn run(
        &self,
        issues: &IssueTree,
        mode: IssueMigrationMode,
    ) -> Result<IssueMigrationOutcome, MigrationError> {
        let plan = IssueMigrationPlan::build(issues.iter(), &self.migrations);

        if mode == IssueMigrationMode::Apply {
            for (applied, action) in plan.actions().iter().enumerate() {
                self.port
                    .set_labels(action.issue(), action.target_labels())
                    .map_err(|error| match error {
                        MigrationError::Update { issue, reason, .. } => MigrationError::Update {
                            issue,
                            reason,
                            applied,
                        },
                    })?;
            }
        }

        Ok(IssueMigrationOutcome::new(mode, plan))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::TreeIssue;
    use crate::domain::facts::Labels;
    use crate::domain::issue::{IssueNumber, Lifecycle};
    use crate::domain::repo::Repo;
    use std::sync::Mutex;

    struct MockPort {
        calls: Mutex<Vec<(IssueNumber, Vec<String>)>>,
    }

    impl MockPort {
        fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
            }
        }

        fn recorded_calls(&self) -> Vec<(IssueNumber, Vec<String>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl IssueMigrationPort for MockPort {
        fn set_labels(&self, issue: &IssueNumber, labels: &[String]) -> Result<(), MigrationError> {
            self.calls
                .lock()
                .unwrap()
                .push((issue.clone(), labels.to_vec()));
            Ok(())
        }
    }

    fn make_tree() -> IssueTree {
        let num1 = IssueNumber::new(Repo::new("org", "web"), 1);
        let labels1 = Labels::from_names(["bug", "area:web"]);
        let issue1 = TreeIssue::new(num1, Lifecycle::Open).with_labels(labels1);

        let num2 = IssueNumber::new(Repo::new("org", "api"), 2);
        let labels2 = Labels::from_names(["type:feat", "area:api"]);
        let issue2 = TreeIssue::new(num2, Lifecycle::Open).with_labels(labels2);

        IssueTree::new(vec![issue1, issue2])
    }

    #[test]
    fn preview_does_not_mutate_port() {
        let port = MockPort::new();
        let mut migrations = BTreeMap::new();
        migrations.insert("bug".to_string(), "type:fix".to_string());

        let migrator = IssueMigrator::new(&port, migrations);
        let tree = make_tree();
        let outcome = migrator.run(&tree, IssueMigrationMode::Preview).unwrap();

        assert_eq!(outcome.mode(), IssueMigrationMode::Preview);
        assert_eq!(outcome.plan().len(), 1);
        assert!(port.recorded_calls().is_empty());
        assert!(outcome.to_string().contains("tools issues migrate"));
    }

    #[test]
    fn apply_updates_labels_via_port() {
        let port = MockPort::new();
        let mut migrations = BTreeMap::new();
        migrations.insert("bug".to_string(), "type:fix".to_string());

        let migrator = IssueMigrator::new(&port, migrations);
        let tree = make_tree();
        let outcome = migrator.run(&tree, IssueMigrationMode::Apply).unwrap();

        assert_eq!(outcome.mode(), IssueMigrationMode::Apply);
        let calls = port.recorded_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0.to_string(), "web#1");
        assert_eq!(calls[0].1, vec!["area:web", "type:fix"]);
        assert!(outcome.to_string().contains("Applied label migrations"));
    }

    fn closed_tree() -> IssueTree {
        let issue = |n, lifecycle| {
            TreeIssue::new(IssueNumber::new(Repo::new("org", "web"), n), lifecycle)
                .with_labels(Labels::from_names(["bug"]))
        };
        IssueTree::new(vec![
            issue(1, Lifecycle::Open),
            issue(2, Lifecycle::Closed),
            issue(3, Lifecycle::Closed),
        ])
    }

    #[test]
    fn closed_issues_and_pull_requests_are_rewritten_like_open_ones() {
        let port = MockPort::new();
        let migrations = BTreeMap::from([("bug".to_string(), "type:fix".to_string())]);
        let outcome = IssueMigrator::new(&port, migrations)
            .run(&closed_tree(), IssueMigrationMode::Apply)
            .unwrap();
        assert_eq!(outcome.plan().len(), 3);
        let written: Vec<String> = port
            .recorded_calls()
            .iter()
            .map(|(issue, _)| issue.to_string())
            .collect();
        assert_eq!(written, ["web#1", "web#2", "web#3"]);
    }

    struct FailsOn(u64, MockPort);

    impl IssueMigrationPort for FailsOn {
        fn set_labels(&self, issue: &IssueNumber, labels: &[String]) -> Result<(), MigrationError> {
            if issue.value() == self.0 {
                return Err(MigrationError::Update {
                    issue: issue.clone(),
                    reason: "rate limit exceeded".to_string(),
                    applied: 0,
                });
            }
            self.1.set_labels(issue, labels)
        }
    }

    #[test]
    fn a_failed_write_stops_and_reports_how_many_were_already_rewritten() {
        let port = FailsOn(3, MockPort::new());
        let migrations = BTreeMap::from([("bug".to_string(), "type:fix".to_string())]);
        let error = IssueMigrator::new(&port, migrations)
            .run(&closed_tree(), IssueMigrationMode::Apply)
            .unwrap_err();
        assert_eq!(port.1.recorded_calls().len(), 2);
        let message = error.to_string();
        assert!(message.contains("web#3"), "{message}");
        assert!(message.contains("2 already rewritten"), "{message}");
        assert!(
            message.contains("run `tools issues migrate` again"),
            "{message}"
        );
    }
}
