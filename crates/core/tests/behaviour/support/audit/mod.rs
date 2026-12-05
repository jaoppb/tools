//! Builders for the issue trees the audit tests need, audited by the engine
//! under `builtin:cosmo` unless a test adds to the `[workflow]` block.

use tools_core::adapters::memory::{MemoryIssues, MemoryProject};
use tools_core::application::Audit;
use tools_core::domain::{
    BlockedBy, Card, Cards, Closing, Effort, Facts, IssueNumber, IssueTree, Label, Labels,
    Lifecycle, Milestone, Priority, Snapshot, Standing, Surface, Text, TextItem, TreeIssue,
};
use tools_core::workflow::Workflow;

use crate::support::{number, status_name};

/// Labels with these names.
#[must_use]
pub fn labels(names: &[&str]) -> Labels {
    Labels::new(names.iter().map(|name| Label::new(name)).collect())
}

fn complete(raw: u64, lifecycle: Lifecycle) -> TreeIssue {
    TreeIssue::new(number(raw), lifecycle)
        .with_labels(labels(&["type:chore", "area:tooling"]))
        .with_milestone(Milestone::new("v1"))
}

/// An open epic in `v1` with no parent.
#[must_use]
pub fn epic(raw: u64) -> TreeIssue {
    complete(raw, Lifecycle::Open).with_labels(labels(&["epic", "type:chore", "area:tooling"]))
}

/// An open issue in `v1` under this parent.
#[must_use]
pub fn story(raw: u64, parent: u64) -> TreeIssue {
    complete(raw, Lifecycle::Open).with_parent(number(parent))
}

/// A closed issue in `v1` under this parent.
#[must_use]
pub fn closed(raw: u64, parent: u64) -> TreeIssue {
    complete(raw, Lifecycle::Closed).with_parent(number(parent))
}

/// This issue with exactly these labels.
#[must_use]
pub fn labelled(issue: TreeIssue, names: &[&str]) -> TreeIssue {
    issue.with_labels(labels(names))
}

/// This issue in the milestone with this title.
#[must_use]
pub fn in_milestone(issue: TreeIssue, title: &str) -> TreeIssue {
    issue.with_milestone(Milestone::new(title))
}

/// This issue blocked by these issues.
#[must_use]
pub fn blocked_by(issue: TreeIssue, blockers: &[u64]) -> TreeIssue {
    let numbers: Vec<IssueNumber> = blockers.iter().map(|raw| number(*raw)).collect();
    issue.with_blocked_by(BlockedBy::new(numbers))
}

/// The repository's issues and which of them are Project cards.
#[derive(Debug, Clone)]
pub struct Survey {
    issues: Vec<TreeIssue>,
    members: Vec<IssueNumber>,
}

/// A survey of these issues, every one of them a Project item.
#[must_use]
pub fn survey(issues: Vec<TreeIssue>) -> Survey {
    let members = issues.iter().map(TreeIssue::number).cloned().collect();
    Survey { issues, members }
}

/// A survey of these issues where only these numbers are Project items.
#[must_use]
pub fn survey_with_members(issues: Vec<TreeIssue>, members: &[u64]) -> Survey {
    let members = members.iter().map(|raw| number(*raw)).collect();
    Survey { issues, members }
}

/// The survey's Project: a Backlog card with a Priority and an Effort for
/// every member, so only the rules a test is about fire.
fn project(survey: &Survey) -> MemoryProject {
    let cards = survey
        .members
        .iter()
        .map(|member| {
            Card::new(
                member.clone(),
                Standing::new(status_name("Backlog"), Lifecycle::Open),
            )
            .with_facts(
                Facts::new(Labels::default())
                    .with_priority(Priority::new("P1"))
                    .with_effort(Effort::new(1)),
            )
        })
        .collect();
    MemoryProject::new(Snapshot::new(Cards::new(cards), Closing::default()))
}

/// `builtin:cosmo` with `extra` appended to the `[workflow]` block.
#[must_use]
pub fn cosmo_with(extra: &str) -> Workflow {
    Workflow::from_toml(&format!("[workflow]\nextends = \"builtin:cosmo\"\n{extra}"))
        .unwrap_or_else(|error| panic!("{error}\n{extra}"))
}

/// The findings of a survey under `builtin:cosmo`, one printed line each.
#[must_use]
pub fn lines(survey: &Survey) -> Vec<String> {
    lines_under(survey, cosmo_with(""))
}

/// The findings of a survey under `builtin:cosmo` plus `extra`.
#[must_use]
pub fn lines_with(survey: &Survey, extra: &str) -> Vec<String> {
    lines_under(survey, cosmo_with(extra))
}

/// The findings of a survey under this workflow. A parent outside the
/// survey cannot be read.
#[must_use]
pub fn lines_under(survey: &Survey, workflow: Workflow) -> Vec<String> {
    let project = project(survey);
    Audit::new(
        MemoryIssues::new(IssueTree::new(survey.issues.clone())),
        Some(project.clone()),
        project,
        workflow,
    )
    .run()
    .expect("the in-memory sources answer")
    .lines()
    .to_vec()
}

/// A text on the issue or pull request with this number.
#[must_use]
pub fn text(raw: u64, surface: Surface, words: &str) -> TextItem {
    TextItem::new(number(raw), surface, Text::new(words))
}
