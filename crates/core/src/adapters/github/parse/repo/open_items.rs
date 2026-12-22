//! The open issues and pull requests of each milestone, from the same query as the milestones.

use serde::Deserialize;

use super::{Connection, GraphqlReply};
use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::bad_reply;

/// An open issue or pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenItem {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its body; empty for a pull request, whose body is not read.
    pub body: String,
    /// Whether it is a pull request.
    pub pull_request: bool,
}

/// What a milestone still has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenItems {
    /// The milestone number.
    pub number: u64,
    /// The milestone title.
    pub title: String,
    /// Whether the milestone is closed.
    pub closed: bool,
    /// The first open issues, then the first open pull requests.
    pub items: Vec<OpenItem>,
    /// How many open items there are beyond `items`.
    pub more: u64,
}

/// One page of milestones with their open items, and the next cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenItemsPage {
    milestones: Vec<OpenItems>,
    next: Option<String>,
}

impl OpenItemsPage {
    /// Takes the next cursor and milestones of this page.
    #[must_use]
    pub fn into_parts(self) -> (Option<String>, Vec<OpenItems>) {
        (self.next, self.milestones)
    }
}

#[derive(Debug, Deserialize)]
struct MilestonesField {
    milestones: Connection<Node>,
}

#[derive(Debug, Deserialize)]
struct Node {
    number: u64,
    title: String,
    state: String,
    issues: Listed,
    #[serde(rename = "pullRequests")]
    pull_requests: Listed,
}

#[derive(Debug, Deserialize)]
struct Listed {
    #[serde(rename = "totalCount")]
    total: u64,
    nodes: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    number: u64,
    title: String,
    #[serde(default)]
    body: Option<String>,
}

/// Reads one page of milestones with their open issues and pull requests.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_open_items(json: &str) -> Result<OpenItemsPage, GhError> {
    let reply: GraphqlReply<MilestonesField> =
        serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let conn = reply.data.repository.milestones;
    let next = conn.page_info.next();
    let milestones = conn
        .nodes
        .into_iter()
        .map(|node| {
            let total = node.issues.total + node.pull_requests.total;
            let items: Vec<OpenItem> = node
                .issues
                .nodes
                .into_iter()
                .map(|entry| (entry, false))
                .chain(
                    node.pull_requests
                        .nodes
                        .into_iter()
                        .map(|entry| (entry, true)),
                )
                .map(|(entry, pull_request)| OpenItem {
                    number: entry.number,
                    title: entry.title,
                    body: entry.body.unwrap_or_default(),
                    pull_request,
                })
                .collect();
            let more = total.saturating_sub(items.len() as u64);
            OpenItems {
                number: node.number,
                title: node.title,
                closed: node.state.eq_ignore_ascii_case("closed"),
                items,
                more,
            }
        })
        .collect();
    Ok(OpenItemsPage { milestones, next })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_open_issues_and_pull_requests_and_counts_the_rest() {
        let json = r#"{"data":{"repository":{"milestones":{
            "pageInfo":{"hasNextPage":false,"endCursor":null},
            "nodes":[
              {"number":1,"title":"v1.0.0","description":"","state":"OPEN",
               "issues":{"totalCount":22,"nodes":[{"number":5,"title":"a","body":"text"}]},
               "pullRequests":{"totalCount":1,"nodes":[{"number":9,"title":"b"}]}},
              {"number":2,"title":"v2","description":null,"state":"CLOSED",
               "issues":{"totalCount":0,"nodes":[]},
               "pullRequests":{"totalCount":0,"nodes":[]}}]}}}}"#;
        let (next, milestones) = parse_open_items(json).unwrap().into_parts();
        assert_eq!(next, None);
        assert_eq!(milestones[0].title, "v1.0.0");
        assert_eq!(milestones[0].number, 1);
        assert!(!milestones[0].closed);
        assert!(milestones[1].closed);
        assert_eq!(milestones[1].number, 2);
        assert_eq!(
            milestones[0].items,
            vec![
                OpenItem {
                    number: 5,
                    title: "a".into(),
                    body: "text".into(),
                    pull_request: false,
                },
                OpenItem {
                    number: 9,
                    title: "b".into(),
                    body: String::new(),
                    pull_request: true,
                }
            ]
        );
        assert_eq!(milestones[0].more, 21);
        assert!(milestones[1].items.is_empty());
    }

    #[test]
    fn a_reply_without_the_open_items_is_a_bad_reply() {
        let json = r#"{"data":{"repository":{"milestones":{
            "pageInfo":{"hasNextPage":false,"endCursor":null},
            "nodes":[{"number":1,"title":"v1","state":"OPEN"}]}}}}"#;
        assert!(parse_open_items(json).is_err());
    }
}
