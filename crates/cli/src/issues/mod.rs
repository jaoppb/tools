//! `tools issues check|migrate`: the issue workflow audit and the label migration.
//!
//! `check` runs the `[[workflow.audit]]` rules of the workflow. It exits with 0 when the issues
//! break no rule, none froze and no label migration is pending, with 1 otherwise, and with 2 when
//! the check could not run. `check --explain <issue>` prints one issue's audit trace and exits 0.
//! `migrate` rewrites the labels of every issue and pull request, open or closed.

pub mod cli;

use tools_core::adapters::github::{GhIssues, GhProject};
use tools_core::application::{
    Audit, AuditError, IssueMigrationMode, IssueMigrationOutcome, IssueMigrator, Report,
    RepositoryIssues,
};
use tools_core::domain::audit::survey::IssueTree;
use tools_core::workflow::AuditExplain;

use crate::Exit;
use cli::{Arguments, ResolvedCheck};

/// Runs `tools issues check|migrate`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the run cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    let resolved = arguments.resolve().map_err(Exit::failed)?;
    if arguments.is_migrate() {
        let gh_issues = GhIssues::new(resolved.target.clone());
        let issues = gh_issues.issues().map_err(Exit::failed)?;
        let tree = with_pulls(&gh_issues, &issues)?;
        let outcome = migrate(&gh_issues, &resolved, &tree, IssueMigrationMode::Apply)?;
        return Ok(Exit::new(outcome.to_string(), 0));
    }
    check(resolved, arguments.explain())
}

/// Issues read once, so the audit and the migration preview see the same snapshot.
struct Fetched(IssueTree);

impl RepositoryIssues for Fetched {
    fn issues(&self) -> Result<IssueTree, AuditError> {
        Ok(self.0.clone())
    }
}

/// The audit, followed by the label migrations `migrate` would write.
fn check(resolved: ResolvedCheck, explain: Option<&str>) -> Result<Exit, Exit> {
    let gh_issues = GhIssues::new(resolved.target.clone());
    let tree = gh_issues.issues().map_err(Exit::failed)?;
    let labelled = with_pulls(&gh_issues, &tree)?;
    let pending = migrate(
        &gh_issues,
        &resolved,
        &labelled,
        IssueMigrationMode::Preview,
    )?;
    let statuses = resolved.workflow.statuses().clone();
    let project = resolved
        .target
        .project()
        .map(|_| GhProject::with_statuses(resolved.target.clone(), statuses.clone()));
    let resolver = GhProject::with_statuses(resolved.target.clone(), statuses);
    let report = Audit::new(Fetched(tree), project, resolver, resolved.workflow)
        .run()
        .map_err(Exit::failed)?;
    if let Some(selector) = explain {
        return explained(&report, selector);
    }
    let mut text = report.to_string();
    let mut code = report.exit_code();
    if !pending.plan().is_empty() {
        text = format!("{}\n{pending}", text.trim_end());
        code = code.max(1);
    }
    Ok(Exit::new(text, code))
}

/// The audit trace of the issue `selector` names. Exit 0: it is a view, not a verdict.
fn explained(report: &Report, selector: &str) -> Result<Exit, Exit> {
    let matching: Vec<&AuditExplain> =
        report.explain(|number| crate::cli::selects(selector, number));
    match matching.as_slice() {
        [explain] => Ok(Exit::new(explain.to_string(), 0)),
        [] => Err(Exit::failed(format!(
            "{selector} is not an issue of the repository"
        ))),
        _ => Err(Exit::failed(format!(
            "{selector} is ambiguous: name it as repo#number"
        ))),
    }
}

/// Every issue and pull request of the repository, open or closed: the whole history the label
/// migration rewrites. Pull requests are not part of the audit, so the audit reads only issues.
fn with_pulls(gh_issues: &GhIssues, issues: &IssueTree) -> Result<IssueTree, Exit> {
    let pulls = gh_issues.pull_labels().map_err(Exit::failed)?;
    Ok(IssueTree::new(
        issues.iter().cloned().chain(pulls.into_issues()).collect(),
    ))
}

fn migrate(
    gh_issues: &GhIssues,
    resolved: &ResolvedCheck,
    tree: &IssueTree,
    mode: IssueMigrationMode,
) -> Result<IssueMigrationOutcome, Exit> {
    IssueMigrator::new(gh_issues, resolved.migrations.clone())
        .run(tree, mode)
        .map_err(Exit::failed)
}
