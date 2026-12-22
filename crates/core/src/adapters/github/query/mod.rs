//! The GraphQL requests, with the Project and repository filled in.
//!
//! Each request lives in its own `.graphql` file in this directory and is read
//! at build time. The functions here only fill in the placeholders.

use crate::adapters::github::target::Target;
use crate::domain::Repo;

const ITEMS: &str = include_str!("items.graphql");
const ISSUES: &str = include_str!("issues.graphql");
const BRANCHES: &str = include_str!("branches.graphql");
const PULLS: &str = include_str!("pulls.graphql");
const PULL_LABELS: &str = include_str!("pull_labels.graphql");
const TEXTS_ISSUES: &str = include_str!("texts_issues.graphql");
const TEXTS_PULLS: &str = include_str!("texts_pulls.graphql");
const TEXT_ISSUE_COMMENTS: &str = include_str!("text_issue_comments.graphql");
const TEXT_PULL_COMMENTS: &str = include_str!("text_pull_comments.graphql");
const TEXT_PULL_REVIEWS: &str = include_str!("text_pull_reviews.graphql");
const TEXT_PULL_THREADS: &str = include_str!("text_pull_threads.graphql");
const TEXT_THREAD_COMMENTS: &str = include_str!("text_thread_comments.graphql");
const PARENT_ISSUE: &str = include_str!("parent_issue.graphql");
const ITEM_OF_ISSUE: &str = include_str!("item_of_issue.graphql");
const STATUS_FIELD: &str = include_str!("status_field.graphql");
const REPO_LABELS: &str = include_str!("repo_labels.graphql");
const REPO_MILESTONES: &str = include_str!("repo_milestones.graphql");
const REPO_SETTINGS: &str = include_str!("repo_settings.graphql");
const REPO_BYPASS_COUNTS: &str = include_str!("repo_bypass_counts.graphql");
const PROJECT_SETTINGS: &str = include_str!("project_settings.graphql");
const REPOSITORY_ID: &str = include_str!("repository_id.graphql");
const OWNER_PROJECTS: &str = include_str!("owner_projects.graphql");

/// The mutation that links a repository to a Project. It takes two variables: `project` and
/// `repository`.
pub const LINK_PROJECT: &str = include_str!("link_project.graphql");

/// The mutation that creates a Project. It takes two variables: `owner` and `title`.
pub const CREATE_PROJECT: &str = include_str!("create_project.graphql");

/// The mutation that makes a Project public or private. It takes one JSON variable: `input`.
pub const SET_PROJECT_VISIBILITY: &str = include_str!("set_project_visibility.graphql");

/// The mutation that creates a Project field. It takes one JSON variable: `input`.
pub const CREATE_PROJECT_FIELD: &str = include_str!("create_project_field.graphql");

/// The mutation that updates a Project field. It takes one JSON variable: `input`.
pub const UPDATE_PROJECT_FIELD: &str = include_str!("update_project_field.graphql");

/// The mutation that deletes a Project field. It takes one variable: `field`.
pub const DELETE_PROJECT_FIELD: &str = include_str!("delete_project_field.graphql");

/// The mutation that updates the Project V2 title. It takes two variables:
/// `project` and `title`.
pub const UPDATE_PROJECT_TITLE: &str = include_str!("update_project_title.graphql");

/// The mutation that adds an issue to a Project. It takes two variables: `project` and
/// `content` (the issue's node id).
pub const ADD_PROJECT_ITEM: &str = include_str!("add_project_item.graphql");

/// The mutation that sets one single-select field. It takes four variables:
/// `project`, `item`, `field` and `option`.
pub const SET_STATUS: &str = include_str!("set_status.graphql");

fn fill_for_repo(template: &str, target: &Target, repo: &Repo) -> String {
    let owner = if repo.owner().is_empty() {
        target.owner()
    } else {
        repo.owner()
    };
    let project_str = target
        .project()
        .map_or_else(String::new, |num| num.to_string());
    template
        .replace("@OWNER@", owner)
        .replace("@REPOSITORY@", repo.name())
        .replace("@PROJECT@", &project_str)
}

fn fill(template: &str, target: &Target) -> String {
    let repo = target
        .primary_repo_coord()
        .cloned()
        .unwrap_or_else(|| Repo::new(target.owner(), target.repository()));
    fill_for_repo(template, target, &repo)
}

/// One page of the Project's items, with their issues.
#[must_use]
pub fn items(target: &Target) -> String {
    fill(ITEMS, target)
}

/// One page of a specific repository's branch names.
#[must_use]
pub fn branches_for_repo(target: &Target, repo: &Repo) -> String {
    fill_for_repo(BRANCHES, target, repo)
}

/// One page of the repository's issues, open and closed.
#[must_use]
pub fn issues(target: &Target) -> String {
    fill(ISSUES, target)
}

/// One page of a specific repository's issues, open and closed.
#[must_use]
pub fn issues_for_repo(target: &Target, repo: &Repo) -> String {
    fill_for_repo(ISSUES, target, repo)
}

/// One page of a specific repository's pull requests, open, closed and merged, with their labels.
#[must_use]
pub fn pull_labels_for_repo(target: &Target, repo: &Repo) -> String {
    fill_for_repo(PULL_LABELS, target, repo)
}

/// One page of the open pull requests and the issues they close.
#[must_use]
pub fn pulls(target: &Target) -> String {
    fill(PULLS, target)
}

/// One page of a specific repository's open pull requests and the issues they close.
#[must_use]
pub fn pulls_for_repo(target: &Target, repo: &Repo) -> String {
    fill_for_repo(PULLS, target, repo)
}

/// One page of the repository's issues with their title, body and comments.
#[must_use]
pub fn texts_issues(target: &Target) -> String {
    fill(TEXTS_ISSUES, target)
}

/// One page of a specific repository's issues with their title, body and comments.
#[must_use]
pub fn texts_issues_for_repo(target: &Target, repo: &Repo) -> String {
    fill_for_repo(TEXTS_ISSUES, target, repo)
}

/// One page of the repository's pull requests, open, closed and merged, with
/// their title, body, comments, reviews and review threads.
#[must_use]
pub fn texts_pulls(target: &Target) -> String {
    fill(TEXTS_PULLS, target)
}

/// One page of a specific repository's pull requests.
#[must_use]
pub fn texts_pulls_for_repo(target: &Target, repo: &Repo) -> String {
    fill_for_repo(TEXTS_PULLS, target, repo)
}

/// The Project items of one issue in a specific repository.
#[must_use]
pub fn item_of_issue_for_repo(target: &Target, repo: &Repo, number: u64) -> String {
    fill_for_repo(ITEM_OF_ISSUE, target, repo).replace("@NUMBER@", &number.to_string())
}

/// The Project items of one issue in the primary repository.
#[must_use]
pub fn item_of_issue(target: &Target, number: u64) -> String {
    let repo = target
        .primary_repo_coord()
        .cloned()
        .unwrap_or_else(|| Repo::new(target.owner(), target.repository()));
    item_of_issue_for_repo(target, &repo, number)
}

/// One issue, wherever it lives, with what the sync reads of it.
#[must_use]
pub fn parent_issue(target: &Target, repo: &Repo, number: u64) -> String {
    fill_for_repo(PARENT_ISSUE, target, repo).replace("@NUMBER@", &number.to_string())
}

/// The Project id and the Status field with its options.
#[must_use]
pub fn status_field(target: &Target) -> String {
    fill(STATUS_FIELD, target)
}

/// One page of repository labels.
#[must_use]
pub fn repo_labels(target: &Target) -> String {
    fill(REPO_LABELS, target)
}

/// One page of repository milestones.
#[must_use]
pub fn repo_milestones(target: &Target) -> String {
    fill(REPO_MILESTONES, target)
}

/// The merge and branch settings of the repository.
#[must_use]
pub fn repo_settings(target: &Target) -> String {
    fill(REPO_SETTINGS, target)
}

/// One page of the repository rulesets with how many actors may bypass each.
#[must_use]
pub fn repo_bypass_counts(target: &Target) -> String {
    fill(REPO_BYPASS_COUNTS, target)
}

/// The Project settings: title, fields, views, workflows and linked repositories.
#[must_use]
pub fn project_settings(target: &Target) -> String {
    fill(PROJECT_SETTINGS, target)
}

/// The node id of the owner of `target` and its Projects.
#[must_use]
pub fn owner_projects(target: &Target) -> String {
    fill(OWNER_PROJECTS, target)
}

/// The node id of `repo`.
#[must_use]
pub fn repository_id(target: &Target, repo: &Repo) -> String {
    fill_for_repo(REPOSITORY_ID, target, repo)
}

/// Additional comments of one issue.
#[must_use]
pub fn text_issue_comments_for_repo(target: &Target, repo: &Repo, number: u64) -> String {
    fill_for_repo(TEXT_ISSUE_COMMENTS, target, repo).replace("@NUMBER@", &number.to_string())
}

/// Additional comments of one pull request.
#[must_use]
pub fn text_pull_comments_for_repo(target: &Target, repo: &Repo, number: u64) -> String {
    fill_for_repo(TEXT_PULL_COMMENTS, target, repo).replace("@NUMBER@", &number.to_string())
}

/// Additional reviews of one pull request.
#[must_use]
pub fn text_pull_reviews_for_repo(target: &Target, repo: &Repo, number: u64) -> String {
    fill_for_repo(TEXT_PULL_REVIEWS, target, repo).replace("@NUMBER@", &number.to_string())
}

/// Additional review threads of one pull request.
#[must_use]
pub fn text_pull_threads_for_repo(target: &Target, repo: &Repo, number: u64) -> String {
    fill_for_repo(TEXT_PULL_THREADS, target, repo).replace("@NUMBER@", &number.to_string())
}

/// Additional comments of one review thread.
#[must_use]
pub const fn text_thread_comments() -> &'static str {
    TEXT_THREAD_COMMENTS
}
