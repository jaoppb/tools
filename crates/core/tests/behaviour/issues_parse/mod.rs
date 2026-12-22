//! The repository-issues reply parser and the paging check, read against
//! recorded and hand-written replies.

use tools_core::adapters::github::parse::{IssuesPage, parse_issues};
use tools_core::adapters::github::{Gathered, GhError};
use tools_core::domain::{BlockedBy, IssueNumber, Lifecycle, Milestone, Repo, TreeIssue};

use crate::support::audit::labels;

fn cosmo_repo() -> Repo {
    Repo::new("jaoppb", "cosmo")
}

fn number(raw: u64) -> IssueNumber {
    IssueNumber::new(cosmo_repo(), raw)
}

const LIVE: &str = include_str!("../../fixtures/issues_live.json");
const EDGE: &str = include_str!("../../fixtures/issues_edge.json");
const FIRST_OF_TWO: &str = include_str!("../../fixtures/issues_first_of_two.json");
const LAST_OF_TWO: &str = include_str!("../../fixtures/issues_last_of_two.json");
const NEXT_PAGE: &str = include_str!("../../fixtures/issues_next_page.json");
const UNKNOWN_STATE: &str = include_str!("../../fixtures/issues_unknown_state.json");
const STARTED: &str = include_str!("../../fixtures/issues_started.json");
const TRUNCATED: &str = include_str!("../../fixtures/issues_truncated_blockers.json");

const RECORDED: &str = "the recorded reply parses";

fn page(json: &str) -> Result<IssuesPage, GhError> {
    parse_issues(json, &crate::support::fixture_target())
}

fn tooling(raw: u64, lifecycle: Lifecycle) -> TreeIssue {
    TreeIssue::new(number(raw), lifecycle)
        .with_labels(labels(&["type:chore", "area:tooling"]))
        .with_milestone(Milestone::new("v1"))
}

#[test]
fn a_page_of_issues_becomes_tree_issues() {
    let issues = page(LIVE).expect(RECORDED);
    let epic =
        tooling(98, Lifecycle::Open).with_labels(labels(&["epic", "type:chore", "area:tooling"]));
    let story = tooling(91, Lifecycle::Open)
        .with_parent(number(98))
        .with_blocked_by(BlockedBy::new(vec![number(92)]));
    assert_eq!(issues.issues().first(), Some(&epic));
    assert_eq!(issues.issues().get(1), Some(&story));
    assert_eq!(issues.total(), 3);
    assert_eq!(issues.next(), None);
}

#[test]
fn reads_a_closed_issue() {
    let closed = tooling(92, Lifecycle::Closed).with_parent(number(91));
    assert_eq!(page(LIVE).expect(RECORDED).issues().last(), Some(&closed));
}

#[test]
fn reads_an_issue_with_no_parent_and_no_milestone() {
    let bare = TreeIssue::new(number(40), Lifecycle::Open).with_labels(labels(&[]));
    assert_eq!(page(EDGE).expect(RECORDED).issues().first(), Some(&bare));
}

#[test]
fn retains_a_blocker_of_another_repository() {
    let issues = page(EDGE).expect(RECORDED);
    let other_repo = Repo::new("jaoppb", "other");
    let other_blocker = IssueNumber::new(other_repo, 7);
    let foreign = tooling(41, Lifecycle::Open)
        .with_parent(number(98))
        .with_blocked_by(BlockedBy::new(vec![other_blocker, number(91)]));
    assert_eq!(issues.issues().get(1), Some(&foreign));
}

#[test]
fn gives_the_cursor_of_the_next_page() {
    let issues = page(NEXT_PAGE).expect(RECORDED);
    assert!(issues.next().is_some());
    assert_eq!(issues.issues().len(), 3);
}

#[test]
fn refuses_a_reply_with_an_unknown_state() {
    let failure = page(UNKNOWN_STATE).expect_err("LOCKED is not a state");
    assert!(matches!(failure, GhError::BadReply { .. }));
}

#[test]
fn counts_a_null_blocker_as_unreadable_instead_of_failing() {
    let json = TRUNCATED.replace("\"totalCount\": 61,", "\"totalCount\": 2,").replace(
        "\"nodes\": [\n                {\n                  \"number\": 1,",
        "\"nodes\": [\n                null,\n                {\n                  \"number\": 1,",
    );
    assert_ne!(json, TRUNCATED, "the fixture was rewritten");
    let issues = page(&json).expect("a null blocker parses");
    assert_eq!(issues.issues().len(), 1);
    assert_eq!(issues.issues()[0].blockers_unreadable(), 1);
    assert_eq!(issues.issues()[0].blockers().count(), 1);
}

#[test]
fn refuses_an_issue_whose_blockers_were_cut_off() {
    let failure = page(TRUNCATED).expect_err("the blocker list is cut off");
    assert_eq!(
        failure.to_string(),
        "gh answered only part of the data: issue cosmo#12 has 1 of 61 blockers"
    );
}

#[test]
fn refuses_an_issue_whose_labels_were_cut_off() {
    let json = EDGE.replacen(
        "\"labels\": {\n              \"totalCount\": 0,",
        "\"labels\": {\n              \"totalCount\": 31,",
        1,
    );
    assert_ne!(json, EDGE, "the fixture was rewritten");
    let failure = page(&json).expect_err("the label list is cut off");
    assert!(
        failure.to_string().contains("has 0 of 31 labels"),
        "{failure}"
    );
}

#[test]
fn reads_closed_issues_with_their_labels() {
    let issues = page(EDGE).expect(RECORDED);
    assert!(issues.issues().iter().any(TreeIssue::is_closed));
}

#[test]
fn refuses_an_unreadable_reply() {
    let failure = page("not json").expect_err("not a reply");
    assert!(
        failure
            .to_string()
            .starts_with("cannot read the answer of gh: ")
    );
}

#[test]
fn reads_every_page_of_issues() {
    let tree = Gathered::default()
        .with(&page(FIRST_OF_TWO).expect(RECORDED))
        .with(&page(LAST_OF_TWO).expect(RECORDED))
        .into_tree()
        .expect("both pages together are every issue");
    assert_eq!(tree.iter().count(), 3);
}

#[test]
fn refuses_a_read_that_returned_fewer_issues_than_the_repository_has() {
    let failure = Gathered::default()
        .with(&page(NEXT_PAGE).expect(RECORDED))
        .into_tree()
        .expect_err("only the first page was read");
    assert_eq!(
        failure.to_string(),
        "gh answered only part of the data: read 3 of 74 issues"
    );
}

fn reply_with(title: &str, parent: &str, blockers: &str) -> String {
    format!(
        r#"{{"data":{{"repository":{{"issues":{{"totalCount":1,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{{"number":5,"title":"{title}","state":"OPEN","labels":{{"totalCount":0,"nodes":[]}},"milestone":null,"parent":{parent},"blockedBy":{{"totalCount":2,"nodes":{blockers}}}}}]}}}}}}}}"#
    )
}

#[test]
fn reads_the_title_the_parent_repository_and_the_state_of_each_blocker() {
    let json = reply_with(
        "Wire the bus",
        r#"{"number":2,"repository":{"nameWithOwner":"jaoppb/other"}}"#,
        r#"[{"number":7,"state":"CLOSED","repository":{"nameWithOwner":"gatuno-manga/api"}},{"number":8,"state":"OPEN","repository":{"nameWithOwner":"jaoppb/cosmo"}}]"#,
    );
    let parsed = page(&json).expect("the reply parses");
    let issue = &parsed.issues()[0];
    assert_eq!(issue.title(), "Wire the bus");
    assert_eq!(
        issue.parent(),
        Some(&IssueNumber::new(Repo::new("jaoppb", "other"), 2))
    );
    let open: Vec<_> = issue.open_blockers().cloned().collect();
    assert_eq!(
        open,
        vec![IssueNumber::new(Repo::new("jaoppb", "cosmo"), 8)]
    );
    assert_eq!(issue.blockers().count(), 2);
}

#[test]
fn reads_the_assignees_and_the_linked_branches_of_an_issue() {
    let issues = page(STARTED).expect(RECORDED);
    let first = &issues.issues()[0];
    assert_eq!(first.assignees().iter().collect::<Vec<_>>(), ["ann"]);
    // The link whose branch was deleted (`ref: null`) is dropped.
    assert_eq!(
        first.linked_branches().iter().collect::<Vec<_>>(),
        ["feat/401"]
    );
    assert_eq!(issues.issues()[1].assignees().iter().count(), 0);
}

#[test]
fn a_reply_without_the_keys_has_empty_assignees_and_links() {
    let issues = page(STARTED).expect(RECORDED);
    assert_eq!(issues.issues()[2].assignees().iter().count(), 0);
    assert_eq!(issues.issues()[2].linked_branches().iter().count(), 0);
    let recorded = page(LIVE).expect(RECORDED);
    assert!(
        recorded
            .issues()
            .iter()
            .all(|issue| issue.assignees().iter().count() == 0)
    );
}
