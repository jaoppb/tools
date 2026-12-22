//! One page of the repository's labels or milestones, its settings and rulesets.

use serde::Deserialize;

mod open_items;
mod ruleset;
pub use open_items::{OpenItem, OpenItems, OpenItemsPage, parse_open_items};
#[cfg(test)]
pub(crate) use ruleset::MAIN as RULESET_FIXTURE;
pub use ruleset::{parse_repo_ruleset, parse_repo_ruleset_ids};

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::{PageCursor, bad_reply};
use crate::domain::repo::{
    MergeCommitMessage, MergeCommitTitle, MilestoneState, RepoLabel, RepoMilestone, RepoSettings,
    SeenSettings,
};

/// One page of repository labels, with the cursor of the next page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoLabelsPage {
    labels: Vec<RepoLabel>,
    next: Option<String>,
}

impl RepoLabelsPage {
    /// Takes the labels of this page.
    #[must_use]
    pub fn into_labels(self) -> Vec<RepoLabel> {
        self.labels
    }

    /// The cursor to pass for the next page, if there is one.
    #[must_use]
    pub fn next(&self) -> Option<&str> {
        self.next.as_deref()
    }

    /// Takes the next cursor and labels of this page.
    #[must_use]
    pub fn into_parts(self) -> (Option<String>, Vec<RepoLabel>) {
        (self.next, self.labels)
    }
}

/// One page of repository milestones, with the cursor of the next page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoMilestonesPage {
    milestones: Vec<RepoMilestone>,
    next: Option<String>,
}

impl RepoMilestonesPage {
    /// Takes the milestones of this page.
    #[must_use]
    pub fn into_milestones(self) -> Vec<RepoMilestone> {
        self.milestones
    }

    /// The cursor to pass for the next page, if there is one.
    #[must_use]
    pub fn next(&self) -> Option<&str> {
        self.next.as_deref()
    }

    /// Takes the next cursor and milestones of this page.
    #[must_use]
    pub fn into_parts(self) -> (Option<String>, Vec<RepoMilestone>) {
        (self.next, self.milestones)
    }
}

#[derive(Debug, Deserialize)]
struct GraphqlReply<T> {
    data: RepositoryReply<T>,
}

#[derive(Debug, Deserialize)]
struct RepositoryReply<T> {
    repository: T,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connection<T> {
    page_info: PageCursor,
    nodes: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct LabelsField {
    labels: Connection<LabelNode>,
}

#[derive(Debug, Deserialize)]
struct LabelNode {
    name: String,
    color: String,
    description: Option<String>,
}

/// Reads one page of repository labels.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_repo_labels(json: &str) -> Result<RepoLabelsPage, GhError> {
    let reply: GraphqlReply<LabelsField> =
        serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let conn = reply.data.repository.labels;
    let next = conn.page_info.next();
    let labels = conn
        .nodes
        .into_iter()
        .map(|node| RepoLabel::new(node.name, &node.color, node.description.unwrap_or_default()))
        .collect();
    Ok(RepoLabelsPage { labels, next })
}

#[derive(Debug, Deserialize)]
struct MilestonesField {
    milestones: Connection<MilestoneNode>,
}

#[derive(Debug, Deserialize)]
struct MilestoneNode {
    number: u64,
    title: String,
    description: Option<String>,
    state: String,
}

/// Reads one page of repository milestones.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed or contains an unknown state.
pub fn parse_repo_milestones(json: &str) -> Result<RepoMilestonesPage, GhError> {
    let reply: GraphqlReply<MilestonesField> =
        serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let conn = reply.data.repository.milestones;
    let next = conn.page_info.next();
    let mut milestones = Vec::with_capacity(conn.nodes.len());
    for node in conn.nodes {
        let state = match node.state.to_ascii_lowercase().as_str() {
            "open" => MilestoneState::Open,
            "closed" => MilestoneState::Closed,
            other => {
                return Err(GhError::BadReply {
                    reason: format!("unknown milestone state: {other}"),
                });
            }
        };
        milestones.push(RepoMilestone {
            number: node.number,
            title: node.title,
            description: node.description.unwrap_or_default(),
            state,
        });
    }
    Ok(RepoMilestonesPage { milestones, next })
}

#[derive(Debug, Deserialize)]
struct SettingsReply {
    data: SettingsData,
}

#[derive(Debug, Deserialize)]
struct SettingsData {
    repository: RepoSettingsRaw,
}

/// The merge settings as GraphQL answers them; a value GitHub withholds is `None`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoSettingsRaw {
    #[serde(default)]
    merge_commit_allowed: Option<bool>,
    #[serde(default)]
    squash_merge_allowed: Option<bool>,
    #[serde(default)]
    rebase_merge_allowed: Option<bool>,
    #[serde(default)]
    delete_branch_on_merge: Option<bool>,
    #[serde(default)]
    merge_commit_title: Option<WireMergeCommitTitle>,
    #[serde(default)]
    merge_commit_message: Option<WireMergeCommitMessage>,
}

/// The spelling GitHub uses for the merge commit title.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum WireMergeCommitTitle {
    PrTitle,
    MergeMessage,
}

impl From<WireMergeCommitTitle> for MergeCommitTitle {
    fn from(wire: WireMergeCommitTitle) -> Self {
        match wire {
            WireMergeCommitTitle::PrTitle => Self::PrTitle,
            WireMergeCommitTitle::MergeMessage => Self::MergeMessage,
        }
    }
}

/// The spelling GitHub uses for the merge commit message.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum WireMergeCommitMessage {
    PrBody,
    PrTitle,
    Blank,
}

impl From<WireMergeCommitMessage> for MergeCommitMessage {
    fn from(wire: WireMergeCommitMessage) -> Self {
        match wire {
            WireMergeCommitMessage::PrBody => Self::PrBody,
            WireMergeCommitMessage::PrTitle => Self::PrTitle,
            WireMergeCommitMessage::Blank => Self::Blank,
        }
    }
}

/// The merge settings as REST answers a `PATCH` of the repository.
#[derive(Debug, Deserialize)]
struct PatchedSettingsRaw {
    #[serde(default)]
    allow_merge_commit: Option<bool>,
    #[serde(default)]
    allow_squash_merge: Option<bool>,
    #[serde(default)]
    allow_rebase_merge: Option<bool>,
    #[serde(default)]
    delete_branch_on_merge: Option<bool>,
    #[serde(default)]
    merge_commit_title: Option<WireMergeCommitTitle>,
    #[serde(default)]
    merge_commit_message: Option<WireMergeCommitMessage>,
}

/// Reads the settings the reply to a settings `PATCH` shows.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_patched_settings(json: &str) -> Result<SeenSettings, GhError> {
    let raw: PatchedSettingsRaw = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    Ok(SeenSettings {
        allow_merge_commit: raw.allow_merge_commit,
        allow_squash_merge: raw.allow_squash_merge,
        allow_rebase_merge: raw.allow_rebase_merge,
        delete_branch_on_merge: raw.delete_branch_on_merge,
        merge_commit_title: raw.merge_commit_title.map(Into::into),
        merge_commit_message: raw.merge_commit_message.map(Into::into),
    })
}

/// Reads the settings the GraphQL reply shows, leaving out what GitHub withholds.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_seen_settings(json: &str) -> Result<SeenSettings, GhError> {
    let reply: SettingsReply = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let raw = reply.data.repository;
    Ok(SeenSettings {
        allow_merge_commit: raw.merge_commit_allowed,
        allow_squash_merge: raw.squash_merge_allowed,
        allow_rebase_merge: raw.rebase_merge_allowed,
        delete_branch_on_merge: raw.delete_branch_on_merge,
        merge_commit_title: raw.merge_commit_title.map(Into::into),
        merge_commit_message: raw.merge_commit_message.map(Into::into),
    })
}

/// Parses the repository settings from the GraphQL reply.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed, and
/// [`GhError::UnreadableSettings`] naming every setting the reply does not carry: an unread
/// setting is never taken to hold its default.
pub fn parse_repo_settings(json: &str) -> Result<RepoSettings, GhError> {
    let seen = parse_seen_settings(json)?;
    let mut unreadable = Vec::new();
    let mut note = |read: bool, field: &'static str| {
        if !read {
            unreadable.push(field);
        }
    };
    note(seen.allow_merge_commit.is_some(), "allow_merge_commit");
    note(seen.allow_squash_merge.is_some(), "allow_squash_merge");
    note(seen.allow_rebase_merge.is_some(), "allow_rebase_merge");
    note(
        seen.delete_branch_on_merge.is_some(),
        "delete_branch_on_merge",
    );
    note(seen.merge_commit_title.is_some(), "merge_commit_title");
    note(seen.merge_commit_message.is_some(), "merge_commit_message");
    match (
        seen.allow_merge_commit,
        seen.allow_squash_merge,
        seen.allow_rebase_merge,
        seen.delete_branch_on_merge,
        seen.merge_commit_title,
        seen.merge_commit_message,
    ) {
        (
            Some(allow_merge_commit),
            Some(allow_squash_merge),
            Some(allow_rebase_merge),
            Some(delete_branch_on_merge),
            Some(merge_commit_title),
            Some(merge_commit_message),
        ) => Ok(RepoSettings {
            allow_merge_commit,
            allow_squash_merge,
            allow_rebase_merge,
            delete_branch_on_merge,
            merge_commit_title,
            merge_commit_message,
        }),
        _ => Err(GhError::UnreadableSettings {
            fields: unreadable.join(", "),
        }),
    }
}

#[derive(Debug, Deserialize)]
struct BypassReply {
    data: BypassData,
}

#[derive(Debug, Deserialize)]
struct BypassData {
    repository: BypassRepository,
}

#[derive(Debug, Deserialize)]
struct BypassRepository {
    rulesets: BypassConnection,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BypassConnection {
    page_info: PageCursor,
    nodes: Vec<BypassNode>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BypassNode {
    database_id: u64,
    bypass_actors: BypassTotal,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BypassTotal {
    total_count: usize,
}

/// The next cursor, and `(ruleset id, bypass actor count)` per ruleset of one page.
pub type BypassCountsPage = (Option<String>, Vec<(u64, usize)>);

/// Parses one page of the bypass actor counts.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_repo_bypass_counts(json: &str) -> Result<BypassCountsPage, GhError> {
    let reply: BypassReply = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let page = reply.data.repository.rulesets;
    let next = page.page_info.next();
    let counts = page
        .nodes
        .into_iter()
        .map(|node| (node.database_id, node.bypass_actors.total_count))
        .collect();
    Ok((next, counts))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_reply(repository: &str) -> Result<RepoSettings, GhError> {
        parse_repo_settings(&format!(r#"{{"data":{{"repository":{repository}}}}}"#))
    }

    #[test]
    fn parses_repo_settings() {
        let settings = settings_reply(
            r#"{"mergeCommitAllowed":false,"squashMergeAllowed":true,"rebaseMergeAllowed":true,
                "deleteBranchOnMerge":false,"mergeCommitTitle":"MERGE_MESSAGE","mergeCommitMessage":"BLANK"}"#,
        )
        .expect("every setting is present");
        assert!(!settings.allow_merge_commit);
        assert!(settings.allow_squash_merge);
        assert!(settings.allow_rebase_merge);
        assert!(!settings.delete_branch_on_merge);
        assert_eq!(settings.merge_commit_title, MergeCommitTitle::MergeMessage);
        assert_eq!(settings.merge_commit_message, MergeCommitMessage::Blank);
    }

    #[test]
    fn a_withheld_setting_is_an_error_naming_it_not_a_default() {
        let text = settings_reply(r#"{"mergeCommitAllowed":true,"mergeCommitTitle":null}"#)
            .expect_err("five settings are withheld")
            .to_string();
        for field in [
            "allow_squash_merge",
            "allow_rebase_merge",
            "delete_branch_on_merge",
            "merge_commit_title",
            "merge_commit_message",
        ] {
            assert!(text.contains(field), "{text}");
        }
        assert!(!text.contains("allow_merge_commit"), "{text}");
        assert!(text.contains("push access"), "{text}");
    }

    #[test]
    fn parses_labels_graphql_response() {
        let json = r##"{
            "data": {
                "repository": {
                    "labels": {
                        "pageInfo": {
                            "hasNextPage": false,
                            "endCursor": null
                        },
                        "nodes": [
                            {
                                "name": "type:feat",
                                "color": "1d76db",
                                "description": "New feature"
                            },
                            {
                                "name": "area:core",
                                "color": "#2EA44F",
                                "description": null
                            }
                        ]
                    }
                }
            }
        }"##;

        let page = parse_repo_labels(json).unwrap();
        assert_eq!(page.next(), None);
        assert_eq!(page.labels.len(), 2);
        assert_eq!(page.labels[0].name, "type:feat");
        assert_eq!(page.labels[0].color, "1d76db");
        assert_eq!(page.labels[0].description, "New feature");
        assert_eq!(page.labels[1].name, "area:core");
        assert_eq!(page.labels[1].color, "2ea44f");
        assert_eq!(page.labels[1].description, "");
    }

    #[test]
    fn parses_milestones_graphql_response_with_case_insensitivity() {
        let json = r##"{
            "data": {
                "repository": {
                    "milestones": {
                        "pageInfo": {
                            "hasNextPage": true,
                            "endCursor": "cursor123"
                        },
                        "nodes": [
                            {
                                "number": 1,
                                "title": "v0",
                                "description": "Bootstrap",
                                "state": "OPEN"
                            },
                            {
                                "number": 2,
                                "title": "v1",
                                "description": null,
                                "state": "closed"
                            }
                        ]
                    }
                }
            }
        }"##;

        let page = parse_repo_milestones(json).unwrap();
        assert_eq!(page.next(), Some("cursor123"));
        assert_eq!(page.milestones.len(), 2);
        assert_eq!(page.milestones[0].number, 1);
        assert_eq!(page.milestones[0].title, "v0");
        assert_eq!(page.milestones[0].description, "Bootstrap");
        assert_eq!(page.milestones[0].state, MilestoneState::Open);
        assert_eq!(page.milestones[1].number, 2);
        assert_eq!(page.milestones[1].title, "v1");
        assert_eq!(page.milestones[1].description, "");
        assert_eq!(page.milestones[1].state, MilestoneState::Closed);
    }

    #[test]
    fn errors_on_invalid_milestone_state() {
        let json = r##"{
            "data": {
                "repository": {
                    "milestones": {
                        "pageInfo": {
                            "hasNextPage": false,
                            "endCursor": null
                        },
                        "nodes": [
                            {
                                "number": 1,
                                "title": "v0",
                                "description": null,
                                "state": "UNKNOWN_STATE"
                            }
                        ]
                    }
                }
            }
        }"##;

        let err = parse_repo_milestones(json).unwrap_err();
        assert!(matches!(err, GhError::BadReply { .. }));
    }
}
