//! Every open issue has a milestone, and its title has the configured format.

use tools_core::domain::{Lifecycle, TreeIssue};

use crate::support::audit::{
    blocked_by, closed, epic, in_milestone, labels, lines, lines_with, story, survey,
};
use crate::support::number;

fn without_milestone(lifecycle: Lifecycle) -> TreeIssue {
    TreeIssue::new(number(10), lifecycle)
        .with_labels(labels(&["type:chore", "area:tooling"]))
        .with_parent(number(1))
}

#[test]
fn reports_an_open_issue_with_no_milestone() {
    let broken = survey(vec![epic(1), without_milestone(Lifecycle::Open)]);
    assert_eq!(lines(&broken), ["#10 no-milestone: no milestone"]);
    let repaired = survey(vec![epic(1), story(10, 1)]);
    assert!(lines(&repaired).is_empty());
}

#[test]
fn does_not_report_a_closed_issue_with_no_milestone() {
    let history = survey(vec![epic(1), without_milestone(Lifecycle::Closed)]);
    assert!(lines(&history).is_empty());
}

#[test]
fn reports_an_open_issue_with_a_milestone_that_is_not_a_release() {
    let broken = survey(vec![epic(1), in_milestone(story(10, 1), "backlog")]);
    assert_eq!(
        lines(&broken),
        ["#10 unreadable-milestone: milestone is not a release such as v0.1.0 or v0.2.0"]
    );
    let repaired = survey(vec![epic(1), in_milestone(story(10, 1), "v0.1.0")]);
    assert!(lines(&repaired).is_empty());
}

#[test]
fn does_not_report_a_closed_issue_with_a_milestone_that_is_not_a_release() {
    let history = in_milestone(closed(10, 1), "backlog");
    assert!(lines(&survey(vec![epic(1), history])).is_empty());
}

const ANY: &str = "any";
const PHASES: &str = "^(v1|Fase \\\\d+)$";

/// The findings under `builtin:cosmo` with `params.milestone_format = format`.
fn audit_with(format: &str, issues: Vec<TreeIssue>) -> Vec<String> {
    lines_with(
        &survey(issues),
        &format!("[workflow.params]\nmilestone_format = \"{format}\"\n"),
    )
}

#[test]
fn accepts_any_milestone_title_when_the_format_is_any() {
    let phase = in_milestone(
        story(10, 1),
        "Auditoria · Fase 2 — servidor, sessão e progresso",
    );
    assert!(audit_with(ANY, vec![epic(1), phase]).is_empty());
}

#[test]
fn still_requires_a_milestone_when_the_format_is_any() {
    let found = audit_with(ANY, vec![epic(1), without_milestone(Lifecycle::Open)]);
    assert_eq!(found, ["#10 no-milestone: no milestone"]);
}

#[test]
fn checks_the_title_against_a_pattern() {
    let format = PHASES;
    let good = in_milestone(story(10, 1), "Fase 2");
    let bad = in_milestone(story(11, 1), "backlog");
    let found = audit_with(format, vec![epic(1), good, bad]);
    assert_eq!(
        found,
        ["#11 invalid-milestone-format: milestone does not match the configured milestone_format"]
    );
}

#[test]
fn does_not_report_a_closed_issue_whose_title_misses_the_pattern() {
    let format = PHASES;
    let history = in_milestone(closed(10, 1), "backlog");
    assert!(audit_with(format, vec![epic(1), history]).is_empty());
}

#[test]
fn skips_release_ordering_for_non_semver_milestones() {
    let phase = in_milestone(story(10, 1), "Fase 2");
    let blocker = in_milestone(epic(11), "v9");
    let tree = vec![epic(1), blocked_by(phase, &[11]), blocker];
    assert!(audit_with(ANY, tree).is_empty());
}

#[test]
fn accepts_phase_milestones_with_the_release_rules_shadowed() {
    let shadows = "[workflow.params]\nmilestone_format = \"any\"\n\n[[workflow.audit]]\nid = \"parent-earlier-release\"\nwhen = 'false'\nmessage = \"off\"\n";
    let phase = in_milestone(story(10, 1), "Sprint 4");
    assert!(lines_with(&survey(vec![epic(1), phase]), shadows).is_empty());
}

#[test]
fn the_semver_default_ignores_a_pattern_only_rule() {
    let broken = survey(vec![epic(1), in_milestone(story(10, 1), "backlog")]);
    assert!(
        !lines(&broken)
            .iter()
            .any(|line| line.contains("invalid-milestone-format"))
    );
}

const BACKLOG: &str = "[workflow.params]\nbacklog_milestone = \"Backlog\"\n";

/// An epic in the backlog, so the stories under it are not later than their parent.
fn backlog_root() -> TreeIssue {
    in_milestone(epic(1), "Backlog")
}

/// The findings with `Backlog` declared as the unscheduled milestone.
fn with_backlog(issues: Vec<TreeIssue>) -> Vec<String> {
    lines_with(&survey(issues), BACKLOG)
}

#[test]
fn accepts_a_declared_backlog_milestone_next_to_semver_releases() {
    let release = in_milestone(story(10, 1), "v0.1.0");
    let backlog = in_milestone(story(11, 1), "Backlog");
    assert!(with_backlog(vec![backlog_root(), release, backlog]).is_empty());
}

#[test]
fn keeps_semver_checking_the_other_milestones_with_a_backlog() {
    let odd = in_milestone(story(10, 1), "Sprint 4");
    assert_eq!(
        with_backlog(vec![backlog_root(), odd]),
        ["#10 unreadable-milestone: milestone is not a release such as v0.1.0 or v0.2.0"]
    );
}

#[test]
fn a_backlog_title_is_rejected_when_none_is_declared() {
    let backlog = in_milestone(story(10, 1), "Backlog");
    assert_eq!(
        lines(&survey(vec![epic(1), backlog])),
        ["#10 unreadable-milestone: milestone is not a release such as v0.1.0 or v0.2.0"]
    );
}

#[test]
fn accepts_the_backlog_next_to_a_pattern_format() {
    let extra = format!("{BACKLOG}milestone_format = \"^v1$\"\n");
    let backlog = in_milestone(story(10, 1), "Backlog");
    let bad = in_milestone(story(11, 1), "Sprint");
    let found = lines_with(&survey(vec![backlog_root(), backlog, bad]), &extra);
    assert_eq!(
        found,
        ["#11 invalid-milestone-format: milestone does not match the configured milestone_format"]
    );
}

#[test]
fn flags_a_release_issue_blocked_by_a_backlog_issue() {
    let release = in_milestone(story(10, 1), "v0.1.0");
    let backlog = in_milestone(epic(11), "Backlog");
    let tree = vec![backlog_root(), blocked_by(release, &[11]), backlog];
    assert_eq!(
        with_backlog(tree),
        ["#11 blocks-earlier-release: blocks #10, which is in an earlier release"]
    );
}

#[test]
fn accepts_a_backlog_issue_blocked_by_a_release_issue() {
    let backlog = in_milestone(story(10, 1), "Backlog");
    let release = in_milestone(epic(11), "v0.1.0");
    let tree = vec![backlog_root(), blocked_by(backlog, &[11]), release];
    assert!(with_backlog(tree).is_empty());
}

#[test]
fn does_not_flag_one_backlog_issue_blocked_by_another() {
    let blocked = in_milestone(story(10, 1), "Backlog");
    let blocker = in_milestone(epic(11), "Backlog");
    let tree = vec![backlog_root(), blocked_by(blocked, &[11]), blocker];
    assert!(with_backlog(tree).is_empty());
}

#[test]
fn flags_a_backlog_child_under_a_release_parent_only() {
    let parent = in_milestone(epic(1), "v0.1.0");
    let child = in_milestone(story(10, 1), "Backlog");
    assert_eq!(
        with_backlog(vec![parent, child]),
        ["#10 parent-earlier-release: in a later release than its parent #1"]
    );
    let parent = in_milestone(epic(1), "Backlog");
    let child = in_milestone(story(10, 1), "v0.1.0");
    assert!(with_backlog(vec![parent, child]).is_empty());
}
