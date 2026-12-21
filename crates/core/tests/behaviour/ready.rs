//! The startable-task rule over a fixture graph: an epic (1) holding a story (10) holding
//! leaves, plus a second epic (2) with its own story and leaves.

use tools_core::domain::ready::{Readiness, ReadyError, Reason, Verdict};
use tools_core::domain::{BlockedBy, IssueNumber, IssueTree, Lifecycle, Milestone, TreeIssue};

use crate::support::audit::labels;
use crate::support::{number, repo_number};

const DESIGN: &str = "type:design";

fn open(raw: u64, parent: Option<u64>) -> TreeIssue {
    let issue = TreeIssue::new(number(raw), Lifecycle::Open)
        .with_title(&format!("issue {raw}"))
        .with_labels(labels(&["type:feat"]))
        .with_milestone(Milestone::new("v0.5.0"));
    parent.map_or(issue.clone(), |parent| issue.with_parent(number(parent)))
}

fn blocked(issue: TreeIssue, open: &[IssueNumber], closed: &[IssueNumber]) -> TreeIssue {
    let all: Vec<IssueNumber> = open.iter().chain(closed).cloned().collect();
    issue.with_blocked_by(BlockedBy::new(all).with_closed(closed.to_vec()))
}

fn ready(issues: Vec<TreeIssue>) -> Vec<u64> {
    let tree = IssueTree::new(issues);
    Readiness::new(&tree, DESIGN)
        .ready_in("v0.5.0")
        .expect("the graph is complete")
        .iter()
        .map(|issue| issue.number().value())
        .collect()
}

#[test]
fn lists_a_leaf_with_no_blocker_and_not_its_parents() {
    assert_eq!(
        ready(vec![open(1, None), open(10, Some(1)), open(100, Some(10))]),
        vec![100]
    );
}

#[test]
fn a_leaf_with_its_own_open_blocker_is_held() {
    let leaf = blocked(open(100, Some(10)), &[number(101)], &[]);
    let issues = vec![open(10, None), leaf, open(101, Some(10))];
    assert_eq!(ready(issues), vec![101]);
}

#[test]
fn a_leaf_whose_story_is_blocked_is_held() {
    let story = blocked(open(10, Some(1)), &[number(50)], &[]);
    let issues = vec![open(1, None), story, open(100, Some(10)), open(50, None)];
    assert_eq!(ready(issues), vec![50]);
}

#[test]
fn a_leaf_whose_epic_is_blocked_is_held() {
    let epic = blocked(open(1, None), &[number(50)], &[]);
    let issues = vec![epic, open(10, Some(1)), open(100, Some(10)), open(50, None)];
    assert_eq!(ready(issues), vec![50]);
}

#[test]
fn a_blocker_in_another_repository_counts_while_it_is_open() {
    let foreign = repo_number("api", 9);
    let leaf = blocked(open(100, None), std::slice::from_ref(&foreign), &[]);
    assert!(ready(vec![leaf]).is_empty());
}

#[test]
fn a_closed_blocker_does_not_block() {
    let leaf = blocked(open(100, None), &[], &[repo_number("api", 9), number(3)]);
    assert_eq!(ready(vec![leaf]), vec![100]);
}

#[test]
fn a_design_leaf_ignores_its_blocked_epic_but_not_its_own_blocker() {
    let epic = blocked(open(1, None), &[number(50)], &[]);
    let design = open(100, Some(1)).with_labels(labels(&[DESIGN]));
    assert_eq!(ready(vec![epic.clone(), design.clone()]), vec![100]);

    let own = blocked(design, &[number(50)], &[]);
    assert!(ready(vec![epic, own]).is_empty());
}

#[test]
fn a_blocker_the_token_cannot_read_counts_as_open() {
    let leaf = open(100, None).with_blocked_by(BlockedBy::new(vec![]).with_unreadable(1));
    assert!(ready(vec![leaf]).is_empty());
}

#[test]
fn only_the_milestone_asked_for_is_listed() {
    let other = open(200, None).with_milestone(Milestone::new("v0.6.0"));
    assert_eq!(ready(vec![open(100, None), other]), vec![100]);
}

#[test]
fn says_which_ancestor_carries_each_blocker() {
    let epic = blocked(open(1, None), &[number(50)], &[]);
    let tree = IssueTree::new(vec![
        epic,
        open(10, Some(1)),
        open(100, Some(10)),
        open(50, None),
    ]);
    let verdict = Readiness::new(&tree, DESIGN)
        .verdict_of(&number(100))
        .expect("known issue");
    assert_eq!(
        verdict,
        Verdict::Held(vec![Reason::Blocker {
            blocker: number(50),
            carrier: number(1),
        }])
    );
}

#[test]
fn says_a_story_with_open_sub_issues_is_not_a_leaf() {
    let tree = IssueTree::new(vec![open(10, None), open(100, Some(10))]);
    let verdict = Readiness::new(&tree, DESIGN)
        .verdict_of(&number(10))
        .expect("known issue");
    assert_eq!(
        verdict,
        Verdict::Held(vec![Reason::OpenSubIssues(vec![number(100)])])
    );
}

#[test]
fn fails_when_an_ancestor_lies_outside_the_issues_read() {
    let tree = IssueTree::new(vec![open(100, Some(10))]);
    let failure = Readiness::new(&tree, DESIGN)
        .verdict_of(&number(100))
        .expect_err("the story was not read");
    assert!(matches!(failure, ReadyError::AncestorOutsideTree { .. }));
}

#[test]
fn a_parent_cycle_does_not_loop() {
    let tree = IssueTree::new(vec![open(1, Some(2)), open(2, Some(1))]);
    assert!(Readiness::new(&tree, DESIGN).verdict_of(&number(1)).is_ok());
}

const REPOSITORY: &str = "[github.repository]\nowner = \"o\"\nname = \"r\"\n";

#[test]
fn the_design_label_defaults_and_is_configurable_without_a_workflow_block() {
    use tools_core::config::load_from_str;
    let bare = load_from_str(REPOSITORY).expect("a file without [workflow] loads");
    assert_eq!(bare.design_label(), "type:design");

    let custom = format!(
        "{REPOSITORY}[workflow]\nextends = \"builtin:tools\"\n[workflow.ready]\ndesign_label = \"kind:design\"\n"
    );
    let config = load_from_str(&custom).expect("[workflow.ready] loads");
    assert_eq!(config.design_label(), "kind:design");
    assert!(config.workflow().expect("compiles").is_some());
}

#[test]
fn lists_the_startable_issues_of_an_unscheduled_milestone_by_title() {
    let tree = IssueTree::new(vec![
        open(10, None).with_milestone(Milestone::new("Backlog")),
        open(11, None),
    ]);
    let listed: Vec<u64> = Readiness::new(&tree, DESIGN)
        .ready_in("Backlog")
        .expect("the graph is complete")
        .iter()
        .map(|issue| issue.number().value())
        .collect();
    assert_eq!(listed, vec![10]);
}
