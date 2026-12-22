//! The replies of the REST calls behind `tools release issue`: the open issues, one issue, and
//! the issue just created.

use serde::Deserialize;

use super::bad_reply;
use crate::adapters::github::error::GhError;

/// The milestone an issue is in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IssueMilestone {
    /// The milestone number.
    pub number: u64,
    /// The milestone title.
    pub title: String,
}

/// An open issue, as far as the bump issue lookup reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenIssue {
    /// The REST id, which links a sub-issue.
    pub id: u64,
    /// The GraphQL node id, which adds a Project card.
    pub node_id: String,
    /// The issue number.
    pub number: u64,
    /// The title.
    pub title: String,
    /// The body, empty when it has none.
    pub body: String,
    /// The label names.
    pub labels: Vec<String>,
    /// The milestone, when it has one.
    pub milestone: Option<IssueMilestone>,
    /// The number of the parent issue, when it is a sub-issue.
    pub parent: Option<u64>,
    /// The web address.
    pub url: String,
}

#[derive(Debug, Deserialize)]
struct Label {
    name: String,
}

#[derive(Debug, Deserialize)]
struct Raw {
    id: u64,
    node_id: String,
    number: u64,
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    labels: Vec<Label>,
    #[serde(default)]
    milestone: Option<IssueMilestone>,
    #[serde(default)]
    parent_issue_url: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    pull_request: Option<serde_json::Value>,
}

impl Raw {
    fn into_issue(self) -> OpenIssue {
        OpenIssue {
            id: self.id,
            node_id: self.node_id,
            number: self.number,
            title: self.title,
            body: self.body.unwrap_or_default(),
            labels: self.labels.into_iter().map(|label| label.name).collect(),
            milestone: self.milestone,
            parent: self.parent_issue_url.as_deref().and_then(trailing_number),
            url: self.html_url,
        }
    }
}

fn trailing_number(url: &str) -> Option<u64> {
    url.rsplit('/').next()?.parse().ok()
}

/// Reads `gh api --paginate --slurp` of the repository's issues: the open issues, without the
/// pull requests the endpoint also lists.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_open_issues(json: &str) -> Result<Vec<OpenIssue>, GhError> {
    let pages: Vec<Vec<Raw>> = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    Ok(pages
        .into_iter()
        .flatten()
        .filter(|raw| raw.pull_request.is_none())
        .filter(|raw| raw.state.as_deref().is_none_or(|state| state == "open"))
        .map(Raw::into_issue)
        .collect())
}

/// One issue looked up as a parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentIssue {
    /// The REST id.
    pub id: u64,
    /// The issue number.
    pub number: u64,
    /// Whether it is open.
    pub open: bool,
    /// Whether it is a pull request.
    pub pull_request: bool,
}

/// Reads one issue as a parent candidate.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_parent(json: &str) -> Result<ParentIssue, GhError> {
    let raw: Raw = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    Ok(ParentIssue {
        id: raw.id,
        number: raw.number,
        open: raw.state.as_deref() == Some("open"),
        pull_request: raw.pull_request.is_some(),
    })
}

/// The issue just created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedIssue {
    /// The REST id.
    pub id: u64,
    /// The GraphQL node id.
    pub node_id: String,
    /// The issue number.
    pub number: u64,
    /// The web address.
    pub url: String,
}

/// Reads the reply of creating an issue.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_created(json: &str) -> Result<CreatedIssue, GhError> {
    let raw: Raw = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    Ok(CreatedIssue {
        id: raw.id,
        node_id: raw.node_id,
        number: raw.number,
        url: raw.html_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_issues_skip_pull_requests_and_read_labels_milestone_and_parent() {
        let json = r#"[[
          {"id":1,"node_id":"I_1","number":4,"title":"a","body":null,"state":"open",
           "labels":[{"name":"x"},{"name":"y"}],"milestone":{"number":3,"title":"v1.0.0"},
           "parent_issue_url":"https://api.github.com/repos/o/n/issues/2","html_url":"https://github.com/o/n/issues/4"},
          {"id":2,"node_id":"PR_2","number":5,"title":"pr","state":"open","pull_request":{}}
        ],[
          {"id":3,"node_id":"I_3","number":6,"title":"b","body":"text","state":"open"}
        ]]"#;
        let issues = parse_open_issues(json).unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].number, 4);
        assert_eq!(issues[0].body, "");
        assert_eq!(issues[0].labels, ["x", "y"]);
        assert_eq!(issues[0].milestone.as_ref().unwrap().number, 3);
        assert_eq!(issues[0].parent, Some(2));
        assert_eq!(issues[0].url, "https://github.com/o/n/issues/4");
        assert_eq!((issues[1].number, issues[1].parent), (6, None));
        assert!(parse_open_issues("{}").is_err());
    }

    #[test]
    fn a_parent_reports_its_state_and_kind() {
        let open = parse_parent(r#"{"id":9,"node_id":"n","number":2,"title":"t","state":"open"}"#)
            .unwrap();
        assert!(open.open && !open.pull_request);
        let closed = parse_parent(
            r#"{"id":9,"node_id":"n","number":2,"title":"t","state":"closed","pull_request":{}}"#,
        )
        .unwrap();
        assert!(!closed.open && closed.pull_request);
    }

    #[test]
    fn a_created_issue_reports_its_ids() {
        let created = parse_created(
            r#"{"id":9,"node_id":"I_9","number":12,"title":"t","html_url":"https://github.com/o/n/issues/12"}"#,
        )
        .unwrap();
        assert_eq!((created.id, created.number), (9, 12));
        assert_eq!(created.node_id, "I_9");
    }
}
