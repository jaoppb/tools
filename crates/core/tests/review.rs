//! The plan pillar of `tools review`: Markdown to snapshot, and the semantic diff of snapshots.
#![cfg(feature = "review")]

use tools_core::adapters::review::plan::{
    ExtractError, extract, snapshot_from_json, snapshot_to_json,
};
use tools_core::domain::review::plan::{IssueChange, PlanDiff, PlanIssue, PlanSnapshot};

const ORIGINAL: &str = include_str!("fixtures/review/issue_162.md");
const RESTYLED: &str = include_str!("fixtures/review/issue_162_restyled.md");

fn plan(body: &str) -> PlanSnapshot {
    PlanSnapshot::new([extract("162", body).expect("the body has the sections")])
}

fn changed_fields(old: &str, new: &str) -> Vec<&'static str> {
    let diff = PlanDiff::between(&plan(old), &plan(new));
    match diff.issues.first() {
        Some((_, IssueChange::Changed(fields))) => fields.iter().map(|f| f.field).collect(),
        _ => Vec::new(),
    }
}

fn edited(from: &str, to: &str) -> String {
    assert!(ORIGINAL.contains(from), "the fixture lacks `{from}`");
    ORIGINAL.replacen(from, to, 1)
}

#[test]
fn the_fixture_is_read_into_every_field() {
    let issue = extract("162", ORIGINAL).expect("parses");
    assert_eq!(issue.acceptance_criteria.len(), 4);
    assert_eq!(issue.non_goals.len(), 2);
    assert!(issue.dependencies.is_empty());
    assert!(issue.touched_files.contains("docs/spikes/review-engine.md"));
    assert!(issue.scope.contains("review-plan/v1"));
}

#[test]
fn a_prose_only_edit_reports_zero_changes() {
    let diff = PlanDiff::between(&plan(ORIGINAL), &plan(RESTYLED));
    assert!(!diff.is_changed(), "{diff}");
}

#[test]
fn a_reworded_non_goal_is_a_non_goals_change() {
    let new = edited(
        "Asking authors to write JSON.",
        "Asking authors to write TOML.",
    );
    assert_eq!(changed_fields(ORIGINAL, &new), ["non_goals"]);
}

#[test]
fn an_extended_acceptance_criterion_is_an_acceptance_change() {
    let new = edited(
        "report zero changes in a test",
        "report zero changes in two tests",
    );
    assert_eq!(changed_fields(ORIGINAL, &new), ["acceptance_criteria"]);
}

#[test]
fn a_new_dependency_is_a_dependencies_change_and_an_edge() {
    let new = edited("None.", "#150");
    assert_eq!(changed_fields(ORIGINAL, &new), ["dependencies"]);
    let diff = PlanDiff::between(&plan(ORIGINAL), &plan(&new));
    assert_eq!(diff.edges_added, [("162".to_owned(), "150".to_owned())]);
}

#[test]
fn a_new_touched_path_is_a_touched_files_change() {
    let new = edited(
        "- `docs/spikes/review-engine.md`",
        "- `docs/spikes/review-engine.md`\n- `docs/x.md`",
    );
    assert_eq!(changed_fields(ORIGINAL, &new), ["touched_files"]);
}

#[test]
fn a_reworded_description_is_a_scope_change() {
    let new = edited("the plan/spec pillar", "the plan pillar");
    assert_eq!(changed_fields(ORIGINAL, &new), ["scope"]);
}

#[test]
fn a_missing_required_section_is_named() {
    let body = ORIGINAL.replace("### Dependencies", "### Needs");
    assert_eq!(
        extract("1", &body),
        Err(ExtractError::Missing("Dependencies"))
    );
}

#[test]
fn a_duplicate_section_is_an_error() {
    let body = format!("{ORIGINAL}\n### Non-goals\n\n- again\n");
    assert_eq!(
        extract("1", &body),
        Err(ExtractError::Duplicate("Non-goals"))
    );
}

#[test]
fn optional_sections_default_to_empty() {
    let body =
        "### Description\n\nx\n\n### Dependencies\n\nNone\n\n### Definition of Done\n\n- [ ] y\n";
    let issue = extract("7", body).expect("parses");
    assert!(issue.non_goals.is_empty() && issue.grill_decisions.is_empty());
    assert!(issue.touched_files.is_empty());
}

#[test]
fn dependencies_read_hash_bare_and_cross_repo_numbers() {
    let body = "### Description\n\nx\n\n### Dependencies\n\n- #12\n- 13, o/r#14.\n\n### Definition of Done\n\n- y\n";
    let issue = extract("7", body).expect("parses");
    let found: Vec<&str> = issue.dependencies.iter().map(String::as_str).collect();
    assert_eq!(found, ["#12", "#13", "o/r#14"]);
}

#[test]
fn a_snapshot_survives_json() {
    let snapshot = PlanSnapshot::new([extract("162", ORIGINAL).expect("parses")]);
    let json = snapshot_to_json(&snapshot).expect("serialises");
    assert!(json.contains("\"schema\": \"review-plan/v1\""));
    assert_eq!(snapshot_from_json(&json).expect("reads"), snapshot);
}

#[test]
fn another_schema_is_refused() {
    let error = snapshot_from_json(r#"{"schema":"x/v2","issues":[]}"#).expect_err("refused");
    assert!(error.to_string().contains("x/v2"));
}

#[test]
fn a_plan_cycle_is_reported() {
    let issue = |id: &str, dep: &str| PlanIssue {
        id: id.to_owned(),
        dependencies: [format!("#{dep}")].into(),
        ..PlanIssue::default()
    };
    let new = PlanSnapshot::new([issue("1", "2"), issue("2", "1")]);
    let diff = PlanDiff::between(&PlanSnapshot::default(), &new);
    assert_eq!(diff.cycles.len(), 1);
}
