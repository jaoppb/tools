//! The GraphQL requests, read from their files and filled in.

use tools_core::adapters::github::query;

#[test]
fn every_filled_query_has_no_placeholder_left() {
    let target = crate::support::fixture_target();
    let queries = [
        query::items(&target),
        query::pulls(&target),
        query::branches_for_repo(&target, &tools_core::domain::Repo::new("jaoppb", "cosmo")),
        query::issues(&target),
        query::parent_issue(
            &target,
            &tools_core::domain::Repo::new("jaoppb", "cosmo"),
            3,
        ),
        query::item_of_issue(&target, 20),
        query::status_field(&target),
        query::repo_labels(&target),
        query::repo_milestones(&target),
        query::project_settings(&target),
        query::repository_id(&target, &tools_core::domain::Repo::new("jaoppb", "tools")),
    ];
    assert!(queries.iter().all(|text| !text.contains('@')));
}

#[test]
fn a_filled_query_names_the_owner_and_the_project() {
    let target = crate::support::fixture_target();
    assert!(query::items(&target).contains("login: \"jaoppb\""));
    assert!(query::items(&target).contains("projectV2(number: 4)"));
    assert!(query::pulls(&target).contains("name: \"cosmo\""));
    assert!(query::item_of_issue(&target, 20).contains("issue(number: 20)"));
    for variable in ["$project", "$item", "$field", "$option"] {
        assert!(query::SET_STATUS.contains(variable));
    }
}

#[test]
fn the_three_issue_queries_ask_for_assignees_and_linked_branches() {
    let target = crate::support::fixture_target();
    let repo = tools_core::domain::Repo::new("jaoppb", "cosmo");
    for text in [
        query::items(&target),
        query::issues(&target),
        query::parent_issue(&target, &repo, 3),
    ] {
        assert!(
            text.contains("assignees(first: 10) { nodes { login } }"),
            "{text}"
        );
        assert!(
            text.contains("linkedBranches(first: 10) { nodes { ref { name } } }"),
            "{text}"
        );
    }
}

#[test]
fn the_branches_query_lists_heads_with_a_cursor() {
    let target = crate::support::fixture_target();
    let repo = tools_core::domain::Repo::new("jaoppb", "other");
    let text = query::branches_for_repo(&target, &repo);
    assert!(text.contains("refPrefix: \"refs/heads/\""));
    assert!(text.contains("after: $cursor"));
    assert!(text.contains("name: \"other\""));
}
