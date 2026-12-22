//! Reading what `gh` printed. Every function here is pure: it takes text and
//! returns domain values, so it is tested without `gh`.

pub mod branches;
pub mod issues;
pub mod items;
pub mod pull_labels;
pub mod pulls;
pub mod release_issue;
pub mod repo;
pub mod settings;
pub mod texts;
pub mod write;

use crate::adapters::github::error::GhError;
use crate::domain::{Assignees, LinkedBranches, Repo};

pub use crate::adapters::github::parse::branches::{BranchesPage, parse_branches};
pub use crate::adapters::github::parse::issues::{IssuesPage, parse_issues, parse_issues_for};
pub use crate::adapters::github::parse::items::{ItemsPage, parse_items, parse_subject};
pub use crate::adapters::github::parse::pull_labels::{PullLabelsPage, parse_pull_labels};
pub use crate::adapters::github::parse::pulls::{PullsPage, parse_pulls};
pub use crate::adapters::github::parse::release_issue::{
    CreatedIssue, IssueMilestone, OpenIssue, ParentIssue, parse_created, parse_open_issues,
    parse_parent,
};
pub use crate::adapters::github::parse::repo::{
    OpenItem, OpenItems, OpenItemsPage, RepoLabelsPage, RepoMilestonesPage, parse_open_items,
    parse_patched_settings, parse_repo_bypass_counts, parse_repo_labels, parse_repo_milestones,
    parse_repo_ruleset, parse_repo_ruleset_ids, parse_repo_settings, parse_seen_settings,
};
pub use crate::adapters::github::parse::settings::{
    parse_created_project, parse_owner_projects, parse_project_settings, parse_projects_owner,
    parse_repository_id,
};
pub use crate::adapters::github::parse::texts::{
    CutOff, ParsedTextsPage, Tail, TextsPage, parse_issue_page, parse_issue_texts,
    parse_item_comments, parse_pull_page, parse_pull_review_threads, parse_pull_texts,
    parse_thread_comments,
};
pub use crate::adapters::github::parse::write::{StatusField, parse_item_id, parse_status_field};

/// Wraps a JSON failure as an unreadable answer.
pub(crate) fn bad_reply(error: &serde_json::Error) -> GhError {
    GhError::BadReply {
        reason: error.to_string(),
    }
}

/// GraphQL's `pageInfo`. `hasNextPage` is kept as a JSON value and matched
/// where it is read, so no boolean crosses a function boundary.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageCursor {
    has_next_page: serde_json::Value,
    end_cursor: Option<String>,
}

impl PageCursor {
    /// The cursor of the next page, if there is one.
    pub(crate) fn next(&self) -> Option<String> {
        match self.has_next_page {
            serde_json::Value::Bool(true) => self.end_cursor.clone(),
            _ => None,
        }
    }
}

/// GraphQL's `{ repository { nameWithOwner } }` reference.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RepositoryRef {
    pub(crate) name_with_owner: String,
}

impl RepositoryRef {
    /// Parses the repository coordinate from `owner/repo`.
    pub(crate) fn to_repo(&self) -> Option<Repo> {
        Repo::parse(&self.name_with_owner)
    }

    /// Resolves the coordinate or falls back to `default`.
    pub(crate) fn resolve_or(&self, default: &Repo) -> Repo {
        self.to_repo().unwrap_or_else(|| default.clone())
    }
}

/// GraphQL's `assignees { nodes { login } }`.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct AssigneeNodes {
    nodes: Vec<Assignee>,
}

#[derive(Debug, serde::Deserialize)]
struct Assignee {
    login: String,
}

impl AssigneeNodes {
    /// The logins of an issue; none when the reply did not ask.
    pub(crate) fn read(nodes: Option<&Self>) -> Assignees {
        Assignees::new(
            nodes
                .into_iter()
                .flat_map(|assignees| &assignees.nodes)
                .map(|assignee| assignee.login.clone())
                .collect(),
        )
    }
}

/// GraphQL's `linkedBranches { nodes { ref { name } } }`.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct LinkedBranchNodes {
    nodes: Vec<LinkedBranch>,
}

#[derive(Debug, serde::Deserialize)]
struct LinkedBranch {
    /// `null` for a link whose branch was deleted.
    #[serde(rename = "ref")]
    branch: Option<BranchRef>,
}

#[derive(Debug, serde::Deserialize)]
struct BranchRef {
    name: String,
}

impl LinkedBranchNodes {
    /// The branch names of an issue's development links, without the deleted
    /// ones; none when the reply did not ask.
    pub(crate) fn read(nodes: Option<&Self>) -> LinkedBranches {
        LinkedBranches::new(
            nodes
                .into_iter()
                .flat_map(|linked| &linked.nodes)
                .filter_map(|link| link.branch.as_ref())
                .map(|branch| branch.name.clone())
                .collect(),
        )
    }
}
