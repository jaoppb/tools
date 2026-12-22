//! One page of a repository's branches, read into their names.

use serde::Deserialize;

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::{PageCursor, bad_reply};

/// The branch names of one page and the next cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchesPage {
    names: Vec<String>,
    next: Option<String>,
}

impl BranchesPage {
    /// The branch names of this page, without `refs/heads/`.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The cursor to pass for the next page, if there is one.
    #[must_use]
    pub fn next(&self) -> Option<&str> {
        self.next.as_deref()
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
struct Repository {
    refs: Refs,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Refs {
    page_info: PageCursor,
    nodes: Vec<Named>,
}

#[derive(Debug, Deserialize)]
struct Named {
    name: String,
}

/// Reads one page of a repository's branches.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the answer is not the expected JSON.
pub fn parse_branches(json: &str) -> Result<BranchesPage, GhError> {
    let reply: Reply = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let refs = reply.data.repository.refs;
    Ok(BranchesPage {
        next: refs.page_info.next(),
        names: refs.nodes.into_iter().map(|branch| branch.name).collect(),
    })
}
