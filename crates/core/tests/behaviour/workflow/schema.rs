//! The `repo` root: an object with `name` and `branches`, where a bare `repo`
//! stays a shorthand for `repo.name`.

use tools_core::domain::{Branches, Repo};
use tools_core::workflow::Workflow;

use crate::support::snapshot;
use crate::workflow::support::{Remote, decision, evaluate};

/// The text of the explain trace of an open card #1 in the repository `app`
/// under `extends builtin:cosmo` plus this fact.
fn trace_with(fact: &str, branches: &[&str]) -> Result<String, String> {
    let toml =
        format!("[workflow]\nextends = \"builtin:cosmo\"\n[workflow.facts]\nprobe = '{fact}'\n");
    let workflow = Workflow::from_toml(&toml).map_err(|error| error.to_string())?;
    let card = crate::support::repo_card("app", 1, "Backlog");
    let names = branches.iter().map(|name| (*name).to_owned()).collect();
    let board = snapshot(vec![card], &[])
        .with_branches(Branches::new().with_repo(Repo::new("", "app"), names));
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    let issue = crate::support::repo_number("app", 1);
    Ok(decision(&evaluation, &issue).explain().to_string())
}

#[test]
fn a_bare_repo_is_still_the_name() {
    let text = trace_with("repo == \"app\"", &[]).expect("loads");
    assert!(text.contains("probe = true"), "{text}");
}

#[test]
fn repo_name_and_repo_branches_load_and_evaluate() {
    let text = trace_with(
        "repo.name == \"app\" && repo.branches.size() == 2 && \"b\" in repo.branches",
        &["a", "b"],
    )
    .expect("loads");
    assert!(text.contains("probe = true"), "{text}");
}

#[test]
fn a_bare_repo_inside_a_larger_expression_is_rewritten_each_time() {
    let text = trace_with(
        "repo == \"app\" && repo.startsWith(\"a\") && [repo].exists(r, r == \"app\")",
        &[],
    )
    .expect("loads");
    assert!(text.contains("probe = true"), "{text}");
}

#[test]
fn a_comprehension_variable_named_repo_is_not_rewritten() {
    let text = trace_with("[\"x\"].exists(repo, repo == \"x\")", &[]).expect("loads");
    assert!(text.contains("probe = true"), "{text}");
}

#[test]
fn a_pull_request_repo_field_is_untouched() {
    let text = trace_with("issue.prs.all(p, p.repo == repo)", &[]).expect("loads");
    assert!(text.contains("probe = true"), "{text}");
}

#[test]
fn explain_prints_the_expression_as_written() {
    let text = trace_with("repo == \"app\"", &[]).expect("loads");
    assert!(text.contains("probe"), "{text}");
    assert!(!text.contains("repo.name"), "{text}");
}

#[test]
fn an_unknown_member_of_repo_is_an_evaluation_error_not_a_load_error() {
    let text = trace_with("has(repo.nothing)", &[]).expect("loads");
    assert!(text.contains("probe = false"), "{text}");
}
