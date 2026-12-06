//! One page of the repository's pull requests, open, closed and merged, read as labelled items.
//!
//! A pull request carries its labels like an issue does, so the label migration rewrites them
//! through the same issue endpoint. They are read apart from the issues: the audit never sees them.

use serde::Deserialize;

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::issues::labels_of;
use crate::adapters::github::parse::issues::shapes::Names;
use crate::adapters::github::parse::{PageCursor, bad_reply};
use crate::domain::{IssueNumber, Lifecycle, Repo, TreeIssue};

/// The pull requests of one page, the cursor of the next page and how many pull requests the
/// repository says it has in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullLabelsPage {
    pulls: Vec<TreeIssue>,
    next: Option<String>,
    total: u64,
}

impl PullLabelsPage {
    /// The pull requests of this page: closed and merged ones are [`Lifecycle::Closed`].
    #[must_use]
    pub fn pulls(&self) -> &[TreeIssue] {
        &self.pulls
    }

    /// The cursor to pass for the next page, if there is one.
    #[must_use]
    pub fn next(&self) -> Option<&str> {
        self.next.as_deref()
    }

    /// How many pull requests the repository has, in any state.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.total
    }
}

#[derive(Debug, Deserialize)]
struct Reply {
    data: Answer,
}

#[derive(Debug, Deserialize)]
struct Answer {
    repository: Repository,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_requests: Pulls,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pulls {
    total_count: u64,
    page_info: PageCursor,
    nodes: Vec<Node>,
}

#[derive(Debug, Deserialize)]
struct Node {
    number: u64,
    state: String,
    labels: Names,
}

/// Reads one page of a repository's pull requests with their labels.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the answer is not the expected JSON or a pull request has
/// a state other than open, closed or merged, and [`GhError::Incomplete`] when a pull request has
/// more labels than the page returned.
pub fn parse_pull_labels(json: &str, repo: &Repo) -> Result<PullLabelsPage, GhError> {
    let reply: Reply = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let pulls = reply.data.repository.pull_requests;
    let next = pulls.page_info.next();
    let read = pulls
        .nodes
        .iter()
        .map(|node| {
            let number = IssueNumber::new(repo.clone(), node.number);
            let labels = labels_of(&number, &node.labels)?;
            Ok(TreeIssue::new(number, lifecycle_of(&node.state)?).with_labels(labels))
        })
        .collect::<Result<Vec<_>, GhError>>()?;
    Ok(PullLabelsPage {
        pulls: read,
        next,
        total: pulls.total_count,
    })
}

fn lifecycle_of(state: &str) -> Result<Lifecycle, GhError> {
    match state {
        "OPEN" => Ok(Lifecycle::Open),
        "CLOSED" | "MERGED" => Ok(Lifecycle::Closed),
        other => Err(GhError::BadReply {
            reason: format!("a pull request has the state {other:?}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(nodes: &str) -> String {
        format!(
            r#"{{"data":{{"repository":{{"pullRequests":{{"totalCount":3,
            "pageInfo":{{"hasNextPage":true,"endCursor":"c1"}},"nodes":{nodes}}}}}}}}}"#
        )
    }

    #[test]
    fn open_closed_and_merged_pull_requests_are_read_with_their_labels() {
        let json = page(
            r#"[
            {"number":1,"state":"OPEN","labels":{"totalCount":1,"nodes":[{"name":"bug"}]}},
            {"number":2,"state":"CLOSED","labels":{"totalCount":0,"nodes":[]}},
            {"number":3,"state":"MERGED","labels":{"totalCount":1,"nodes":[{"name":"docs"}]}}]"#,
        );
        let page = parse_pull_labels(&json, &Repo::new("o", "r")).unwrap();
        let closed: Vec<bool> = page.pulls().iter().map(TreeIssue::is_closed).collect();
        assert_eq!(closed, [false, true, true]);
        assert_eq!(page.total(), 3);
        assert_eq!(page.next(), Some("c1"));
        assert!(page.pulls()[0].labels().names().any(|name| name == "bug"));
    }

    #[test]
    fn more_labels_than_the_page_returned_fail_closed() {
        let json = page(
            r#"[{"number":9,"state":"OPEN","labels":{"totalCount":31,"nodes":[{"name":"a"}]}}]"#,
        );
        let error = parse_pull_labels(&json, &Repo::new("o", "r")).unwrap_err();
        assert!(matches!(error, GhError::Incomplete { .. }), "{error}");
        assert!(error.to_string().contains("1 of 31 labels"), "{error}");
    }

    #[test]
    fn an_unknown_state_is_a_bad_reply() {
        let json = page(r#"[{"number":9,"state":"DRAFT","labels":{"totalCount":0,"nodes":[]}}]"#);
        assert!(matches!(
            parse_pull_labels(&json, &Repo::new("o", "r")),
            Err(GhError::BadReply { .. })
        ));
    }
}
