//! The `started` rule: an assignee or a branch moves a card whose gate holds to
//! In progress, in both presets, and `start_signals` narrows it.

use std::time::Instant;

use tools_core::domain::{Assignees, Branches, Card, Lifecycle, LinkedBranches, Repo, Snapshot};
use tools_core::workflow::{RuleId, Workflow};

use crate::support::{blocked_by, closed_card, epic, number, open_card, snapshot, task_of};
use crate::workflow::support::{Remote, decision, evaluate, outside};

fn presets() -> Vec<Workflow> {
    ["builtin:cosmo", "builtin:tools"]
        .iter()
        .map(|preset| {
            Workflow::from_toml(&format!("[workflow]\nextends = \"{preset}\"\n"))
                .expect("the preset loads")
        })
        .collect()
}

fn with_signals(preset: &str, signals: &str) -> Workflow {
    Workflow::from_toml(&format!(
        "[workflow]\nextends = \"{preset}\"\n[workflow.params]\nstart_signals = {signals}\n"
    ))
    .expect("the param loads")
}

fn assigned(card: Card) -> Card {
    let facts = card
        .facts()
        .clone()
        .with_assignees(Assignees::new(vec!["jaoppb".to_owned()]));
    card.with_facts(facts)
}

fn linked(card: Card, branch: &str) -> Card {
    let facts = card
        .facts()
        .clone()
        .with_linked_branches(LinkedBranches::new(vec![branch.to_owned()]));
    card.with_facts(facts)
}

fn with_branches(board: Snapshot, repo: &str, names: &[&str]) -> Snapshot {
    let names = names.iter().map(|name| (*name).to_owned()).collect();
    board.with_branches(Branches::new().with_repo(Repo::new("", repo), names))
}

/// Where the card of `raw` goes and the rule that decided it, under every preset.
fn outcome(workflows: &[Workflow], board: &Snapshot, raw: u64) -> Vec<(String, String)> {
    workflows
        .iter()
        .map(|workflow| {
            let evaluation = evaluate(workflow, board, &Remote::default());
            let decided = decision(&evaluation, &number(raw));
            (
                decided.destination().to_string(),
                decided
                    .fired()
                    .map(RuleId::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .collect()
}

fn assert_all(workflows: &[Workflow], board: &Snapshot, raw: u64, status: &str, rule: &str) {
    for got in outcome(workflows, board, raw) {
        assert_eq!(got, (status.to_owned(), rule.to_owned()));
    }
}

#[test]
fn a_ready_card_with_an_assignee_goes_to_in_progress_by_started() {
    let board = snapshot(vec![assigned(open_card(1, "Ready"))], &[]);
    assert_all(&presets(), &board, 1, "In progress", "started");
}

#[test]
fn a_development_link_counts_whatever_the_branch_is_called() {
    let board = snapshot(vec![linked(open_card(1, "Ready"), "odd-name")], &[]);
    assert_all(&presets(), &board, 1, "In progress", "started");
}

#[test]
fn a_branch_named_type_slash_issue_counts() {
    let board = with_branches(snapshot(vec![open_card(1, "Ready")], &[]), "", &["feat/1"]);
    assert_all(&presets(), &board, 1, "In progress", "started");
}

#[test]
fn a_backlog_card_whose_gate_holds_goes_straight_to_in_progress() {
    let board = snapshot(vec![assigned(open_card(1, "Backlog"))], &[]);
    assert_all(&presets(), &board, 1, "In progress", "started");
}

#[test]
fn a_card_with_a_closed_gate_stays_in_backlog_even_with_an_assignee() {
    let blocked = assigned(blocked_by(open_card(1, "Backlog"), 9, Lifecycle::Open));
    let board = snapshot(vec![blocked], &[]);
    assert_all(&presets(), &board, 1, "Backlog", "gate-closed");
}

#[test]
fn a_card_with_an_assignee_and_an_open_pull_request_goes_to_review() {
    let board = snapshot(vec![assigned(open_card(1, "Ready"))], &[1]);
    assert_all(&presets(), &board, 1, "In review", "pull-request-open");
}

#[test]
fn a_branch_that_is_not_exactly_type_slash_issue_does_not_count() {
    for name in ["fix/1", "feat/10", "feat/1-v0.3", "feat/1/more", "xfeat/1"] {
        let board = with_branches(snapshot(vec![open_card(1, "Ready")], &[]), "", &[name]);
        assert_all(&presets(), &board, 1, "Ready", "gate-holds");
    }
}

#[test]
fn a_branch_of_another_repository_does_not_count() {
    let board = with_branches(
        snapshot(vec![open_card(1, "Ready")], &[]),
        "other",
        &["feat/1"],
    );
    assert_all(&presets(), &board, 1, "Ready", "gate-holds");
}

#[test]
fn start_signals_narrows_or_switches_off_the_rule() {
    for preset in ["builtin:cosmo", "builtin:tools"] {
        let only_branch = [with_signals(preset, "[\"branch\"]")];
        let only_assignee = [with_signals(preset, "[\"assignee\"]")];
        let none = [with_signals(preset, "[]")];
        let assignee = snapshot(vec![assigned(open_card(1, "Ready"))], &[]);
        let branch = with_branches(snapshot(vec![open_card(1, "Ready")], &[]), "", &["feat/1"]);
        assert_all(&only_branch, &assignee, 1, "Ready", "gate-holds");
        assert_all(&only_branch, &branch, 1, "In progress", "started");
        assert_all(&only_assignee, &branch, 1, "Ready", "gate-holds");
        assert_all(&only_assignee, &assignee, 1, "In progress", "started");
        assert_all(&none, &assignee, 1, "Ready", "gate-holds");
        assert_all(&none, &branch, 1, "Ready", "gate-holds");
    }
}

#[test]
fn a_started_card_that_lost_its_assignee_stays_in_progress() {
    let board = snapshot(vec![open_card(1, "In progress")], &[]);
    assert_all(&presets(), &board, 1, "In progress", "started-keeps-going");
}

#[test]
fn a_closed_card_is_done_whatever_its_assignee() {
    let board = snapshot(vec![assigned(closed_card(1, "Ready"))], &[]);
    assert_all(&presets(), &board, 1, "Done", "closed-is-done");
}

#[test]
fn an_epic_with_an_assignee_is_untouched_under_cosmo() {
    let board = snapshot(vec![assigned(epic(1, "Backlog"))], &[]);
    let cosmo = &presets()[..1];
    assert_all(cosmo, &board, 1, "Backlog", "epic-is-untouched");
}

#[test]
fn no_assignee_and_no_branch_changes_nothing() {
    let board = snapshot(
        vec![
            open_card(1, "Backlog"),
            open_card(2, "Ready"),
            task_of(open_card(3, "Backlog"), 1),
        ],
        &[],
    );
    let cosmo = &presets()[..1];
    assert_all(cosmo, &board, 1, "Ready", "gate-holds");
    assert_all(cosmo, &board, 2, "Ready", "gate-holds");
    assert_all(cosmo, &board, 3, "Backlog", "gate-closed");
}

#[test]
fn the_explain_trace_shows_the_facts_and_marks_started() {
    let board = snapshot(vec![assigned(open_card(1, "Ready"))], &[]);
    let evaluation = evaluate(&presets()[0], &board, &Remote::default());
    let text = decision(&evaluation, &number(1)).explain().to_string();
    assert!(text.contains("has_assignee = true"), "{text}");
    assert!(text.contains("has_branch = false"), "{text}");
    assert!(text.contains("work_started = true"), "{text}");
    assert!(
        text.contains("[FIRED      ] started: work_started"),
        "{text}"
    );
    assert!(text.contains("[not reached] gate-holds"), "{text}");
}

#[test]
fn a_parent_carries_its_assignees_and_branches() {
    let workflow = Workflow::from_toml(
        "[workflow]\nextends = \"builtin:cosmo\"\n[workflow.facts]\nparent_busy = 'issue.parent != null && issue.parent.assignees == [\"ann\"] && issue.parent.linked_branches == [\"feat/10\"]'\n",
    )
    .expect("a fact over the parent loads");
    let mut parent = outside(number(10), &["type:feat"]);
    parent.assignees = vec!["ann".to_owned()];
    parent.linked_branches = vec!["feat/10".to_owned()];
    let board = snapshot(vec![task_of(open_card(11, "Backlog"), 10)], &[]);
    let evaluation = evaluate(&workflow, &board, &Remote::default().with(parent));
    let text = decision(&evaluation, &number(11)).explain().to_string();
    assert!(text.contains("parent_busy = true"), "{text}");
}

#[test]
fn a_thousand_cards_with_a_hundred_branches_stay_fast() {
    let cards = (1..=1000_u64)
        .map(|raw| open_card(raw, "Backlog"))
        .collect();
    let names: Vec<String> = (0..100)
        .map(|index| format!("feat/{}", 5000 + index))
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let board = with_branches(snapshot(cards, &[]), "", &refs);
    let started = Instant::now();
    let evaluation = evaluate(&presets()[0], &board, &Remote::default());
    let elapsed = started.elapsed();
    assert_eq!(evaluation.iter().count(), 1000);
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}
