//! Reading repository state via GraphQL and REST API, and updating via REST API (rulesets included).

use crate::adapters::github::cursor_fields;
use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::{
    OpenItems, parse_open_items, parse_patched_settings, parse_repo_bypass_counts,
    parse_repo_labels, parse_repo_milestones, parse_repo_ruleset, parse_repo_ruleset_ids,
    parse_repo_settings, parse_seen_settings,
};
use crate::adapters::github::query;
use crate::adapters::github::runner::GhRunner;
use crate::adapters::github::target::Target;
use crate::application::repo::{RepoPort, RepoSyncError};
use crate::domain::repo::{
    BypassRead, LabelDiff, MilestoneDiff, MilestoneItem, MilestoneItems, RepoLabel, RepoMilestone,
    RepoMilestoneSpec, RepoRuleset, RepoRulesetSpec, RepoSettings, RepoSpec, RepoState,
    RulesetDiff, SeenSettings, SettingDiff,
};
use serde::Serialize;

mod ruleset;

/// Communicates with GitHub GraphQL and REST APIs for repository management.
#[derive(Debug, Clone)]
pub struct GhRepo {
    target: Target,
    runner: GhRunner,
}

impl GhRepo {
    /// A new adapter for `target` using default runner.
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self {
            target,
            runner: GhRunner::default(),
        }
    }

    /// A new adapter with a specific runner (useful for tests).
    #[must_use]
    pub const fn with_runner(target: Target, runner: GhRunner) -> Self {
        Self { target, runner }
    }

    /// The target of this adapter.
    #[must_use]
    pub const fn target(&self) -> &Target {
        &self.target
    }

    fn repo_endpoint(&self, subpath: &str) -> String {
        if subpath.is_empty() {
            format!("repos/{}", self.target.full_name())
        } else {
            format!("repos/{}/{subpath}", self.target.full_name())
        }
    }

    fn label_endpoint(&self, name: &str) -> String {
        let encoded_name = percent_encode_path_segment(name);
        self.repo_endpoint(&format!("labels/{encoded_name}"))
    }

    fn milestone_endpoint(&self, number: u64) -> String {
        self.repo_endpoint(&format!("milestones/{number}"))
    }

    fn get_settings(&self) -> Result<RepoSettings, GhError> {
        parse_repo_settings(&self.query_settings()?)
    }

    fn query_settings(&self) -> Result<String, GhError> {
        // GraphQL, not `GET /repos/{owner}/{repo}`: REST leaves the merge settings out for a
        // caller without push access.
        self.runner
            .graphql(&query::repo_settings(&self.target), &[])
    }

    fn get_labels(&self) -> Result<Vec<RepoLabel>, GhError> {
        let request = query::repo_labels(&self.target);
        paginate(&self.runner, &request, |reply| {
            let page = parse_repo_labels(reply)?;
            Ok(page.into_parts())
        })
    }

    fn get_milestones(&self) -> Result<Vec<RepoMilestone>, GhError> {
        let request = query::repo_milestones(&self.target);
        paginate(&self.runner, &request, |reply| {
            let page = parse_repo_milestones(reply)?;
            Ok(page.into_parts())
        })
    }

    /// What the milestone titled `title` still has open (issues, then pull requests), `None`
    /// when the repository has no such milestone, open or closed.
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed or malformed request.
    pub fn open_items(&self, title: &str) -> Result<Option<OpenItems>, GhError> {
        let request = query::repo_milestones(&self.target);
        let all = paginate(&self.runner, &request, |reply| {
            Ok(parse_open_items(reply)?.into_parts())
        })?;
        Ok(all.into_iter().find(|milestone| milestone.title == title))
    }

    fn ruleset_endpoint(&self, id: u64) -> String {
        self.repo_endpoint(&format!("rulesets/{id}"))
    }

    /// Reads every repository-level ruleset (organisation rulesets are skipped), one call per
    /// ruleset since the list endpoint carries no rules.
    fn get_rulesets(&self) -> Result<Vec<RepoRuleset>, GhError> {
        let list = self
            .runner
            .rest_get_pages(&self.repo_endpoint("rulesets?includes_parents=false"))?;
        let mut rulesets: Vec<RepoRuleset> = parse_repo_ruleset_ids(&list)?
            .into_iter()
            .map(|id| parse_repo_ruleset(&self.runner.rest_get(&self.ruleset_endpoint(id))?))
            .collect::<Result<_, _>>()?;
        if rulesets
            .iter()
            .any(|ruleset| ruleset.bypass_read == BypassRead::Unread)
        {
            self.count_hidden_bypass_actors(&mut rulesets)?;
        }
        Ok(rulesets)
    }

    /// REST leaves `bypass_actors` out for a caller who cannot write the ruleset; GraphQL still
    /// says how many there are.
    fn count_hidden_bypass_actors(&self, rulesets: &mut [RepoRuleset]) -> Result<(), GhError> {
        let request = query::repo_bypass_counts(&self.target);
        let counts = paginate(&self.runner, &request, parse_repo_bypass_counts)?;
        for ruleset in rulesets
            .iter_mut()
            .filter(|ruleset| ruleset.bypass_read == BypassRead::Unread)
        {
            if let Some((_, count)) = counts.iter().find(|(id, _)| *id == ruleset.id) {
                ruleset.bypass_read = BypassRead::Counted(*count);
            }
        }
        Ok(())
    }
}

impl RepoPort for GhRepo {
    fn get_state(&self, spec: &RepoSpec) -> Result<RepoState, RepoSyncError> {
        let settings = spec
            .settings
            .as_ref()
            .map(|_| self.get_settings())
            .transpose()
            .map_err(|err| {
                RepoSyncError::Read(format!("failed to read repository settings: {err}"))
            })?;

        let labels = spec
            .labels
            .as_ref()
            .map(|_| self.get_labels())
            .transpose()
            .map_err(|err| RepoSyncError::Read(err.to_string()))?;

        let milestones = spec
            .milestones
            .as_ref()
            .map(|_| self.get_milestones())
            .transpose()
            .map_err(|err| RepoSyncError::Read(err.to_string()))?;

        let rulesets = spec
            .rulesets
            .as_ref()
            .map(|_| self.get_rulesets())
            .transpose()
            .map_err(|err| RepoSyncError::Read(err.to_string()))?;

        Ok(RepoState {
            settings,
            labels,
            milestones,
            rulesets,
        })
    }

    fn update_settings(&self, settings: &[SettingDiff]) -> Result<SeenSettings, RepoSyncError> {
        let endpoint = self.repo_endpoint("");
        let payload = settings_patch_payload(settings);
        self.runner
            .rest_patch(&endpoint, &payload)
            .and_then(|reply| parse_patched_settings(&reply))
            .map_err(|err| {
                RepoSyncError::Write(format!("failed to update repository settings: {err}"))
            })
    }

    fn read_settings(&self) -> Result<SeenSettings, RepoSyncError> {
        self.query_settings()
            .and_then(|reply| parse_seen_settings(&reply))
            .map_err(|err| {
                RepoSyncError::Read(format!(
                    "failed to verify the repository settings after writing them: {err}"
                ))
            })
    }

    fn label_usage(&self, name: &str) -> Result<usize, RepoSyncError> {
        let search = label_usage_search(&self.target.full_name(), name);
        let endpoint = format!(
            "search/issues?per_page=1&q={}",
            percent_encode_path_segment(&search)
        );
        let reply = self.runner.rest_get(&endpoint).map_err(|err| {
            RepoSyncError::Read(format!(
                "failed to count the issues and pull requests labelled '{name}': {err}"
            ))
        })?;
        parse_search_total(&reply).map_err(|reason| {
            RepoSyncError::Read(format!(
                "failed to count the issues and pull requests labelled '{name}': {reason}"
            ))
        })
    }

    fn apply_label(&self, diff: &LabelDiff) -> Result<(), RepoSyncError> {
        match diff {
            LabelDiff::Create(label) => self.create_label(label),
            LabelDiff::Update { current, desired } => self.update_label(&current.name, desired),
            LabelDiff::Delete { name, .. } => self.delete_label(name),
            LabelDiff::Unmanaged { .. } => Ok(()),
        }
    }

    fn milestone_items(&self, title: &str) -> Result<MilestoneItems, RepoSyncError> {
        let found = self.open_items(title).map_err(|err| {
            RepoSyncError::Read(format!(
                "failed to read what is open in milestone '{title}': {err}"
            ))
        })?;
        let milestone = found.ok_or_else(|| {
            RepoSyncError::Read(format!("milestone '{title}' is not on GitHub any more"))
        })?;
        Ok(MilestoneItems {
            items: milestone
                .items
                .into_iter()
                .map(|item| MilestoneItem {
                    title: item.title,
                    body: item.body,
                    pull_request: item.pull_request,
                })
                .collect(),
            more: milestone.more,
        })
    }

    fn apply_milestone(&self, diff: &MilestoneDiff) -> Result<(), RepoSyncError> {
        match diff {
            MilestoneDiff::Create(milestone) => self.create_milestone(milestone),
            MilestoneDiff::Update { current, desired } => {
                self.update_milestone(current.number, desired)
            }
            MilestoneDiff::Delete { number, .. } => self.delete_milestone(*number),
            MilestoneDiff::Unmanaged { .. } => Ok(()),
        }
    }

    fn apply_ruleset(&self, diff: &RulesetDiff) -> Result<(), RepoSyncError> {
        match diff {
            RulesetDiff::Create(spec) => self.create_ruleset(spec),
            RulesetDiff::Update { id, desired, .. } => self.update_ruleset(*id, desired),
            RulesetDiff::Delete { id, name, .. } => self.delete_ruleset(*id, name),
            RulesetDiff::Unmanaged { .. } | RulesetDiff::UnmodeledRules { .. } => Ok(()),
        }
    }
}

impl GhRepo {
    fn create_ruleset(&self, spec: &RepoRulesetSpec) -> Result<(), RepoSyncError> {
        let payload = ruleset::create_payload(spec).to_string();
        self.runner
            .rest_post(&self.repo_endpoint("rulesets"), &payload)
            .map_err(|err| {
                RepoSyncError::Write(format!("failed to create ruleset '{}': {err}", spec.name))
            })?;
        Ok(())
    }

    /// Re-reads the ruleset so the PUT keeps what `tools.toml` does not model.
    fn update_ruleset(&self, id: u64, spec: &RepoRulesetSpec) -> Result<(), RepoSyncError> {
        let endpoint = self.ruleset_endpoint(id);
        let fail = |err: String| {
            RepoSyncError::Write(format!("failed to update ruleset '{}': {err}", spec.name))
        };
        let live = self
            .runner
            .rest_get(&endpoint)
            .map_err(|err| fail(err.to_string()))?;
        let live: serde_json::Value =
            serde_json::from_str(&live).map_err(|err| fail(err.to_string()))?;
        let payload = ruleset::update_payload(&live, spec).to_string();
        self.runner
            .rest_put(&endpoint, &payload)
            .map_err(|err| fail(err.to_string()))?;
        Ok(())
    }

    fn delete_ruleset(&self, id: u64, name: &str) -> Result<(), RepoSyncError> {
        self.runner
            .rest_delete(&self.ruleset_endpoint(id))
            .map_err(|err| {
                RepoSyncError::Write(format!("failed to delete ruleset '{name}': {err}"))
            })?;
        Ok(())
    }

    fn create_label(&self, label: &RepoLabel) -> Result<(), RepoSyncError> {
        let endpoint = self.repo_endpoint("labels");
        let payload = serde_json::to_string(&LabelPayload::from(label)).map_err(|error| {
            RepoSyncError::Write(format!(
                "failed to serialize label '{}': {error}",
                label.name
            ))
        })?;
        self.runner.rest_post(&endpoint, &payload).map_err(|err| {
            RepoSyncError::Write(format!("failed to create label '{}': {err}", label.name))
        })?;
        Ok(())
    }

    fn update_label(&self, current_name: &str, label: &RepoLabel) -> Result<(), RepoSyncError> {
        let endpoint = self.label_endpoint(current_name);
        let payload = serde_json::json!({
            "new_name": label.name,
            "color": label.color,
            "description": label.description,
        });
        self.runner
            .rest_patch(&endpoint, &payload.to_string())
            .map_err(|err| {
                RepoSyncError::Write(format!("failed to update label '{}': {err}", label.name))
            })?;
        Ok(())
    }

    fn delete_label(&self, name: &str) -> Result<(), RepoSyncError> {
        let endpoint = self.label_endpoint(name);
        self.runner.rest_delete(&endpoint).map_err(|err| {
            RepoSyncError::Write(format!("failed to delete label '{name}': {err}"))
        })?;
        Ok(())
    }

    fn create_milestone(&self, milestone: &RepoMilestoneSpec) -> Result<(), RepoSyncError> {
        let endpoint = self.repo_endpoint("milestones");
        let payload =
            serde_json::to_string(&MilestonePayload::from(milestone)).map_err(|error| {
                RepoSyncError::Write(format!(
                    "failed to serialize milestone '{}': {error}",
                    milestone.title
                ))
            })?;
        self.runner.rest_post(&endpoint, &payload).map_err(|err| {
            RepoSyncError::Write(format!(
                "failed to create milestone '{}': {err}",
                milestone.title
            ))
        })?;
        Ok(())
    }

    fn update_milestone(
        &self,
        number: u64,
        milestone: &RepoMilestoneSpec,
    ) -> Result<(), RepoSyncError> {
        let endpoint = self.milestone_endpoint(number);
        let payload =
            serde_json::to_string(&MilestonePayload::from(milestone)).map_err(|error| {
                RepoSyncError::Write(format!(
                    "failed to serialize milestone '{}': {error}",
                    milestone.title
                ))
            })?;
        self.runner.rest_patch(&endpoint, &payload).map_err(|err| {
            RepoSyncError::Write(format!(
                "failed to update milestone '{}': {err}",
                milestone.title
            ))
        })?;
        Ok(())
    }

    fn delete_milestone(&self, number: u64) -> Result<(), RepoSyncError> {
        let endpoint = self.milestone_endpoint(number);
        self.runner.rest_delete(&endpoint).map_err(|err| {
            RepoSyncError::Write(format!("failed to delete milestone {number}: {err}"))
        })?;
        Ok(())
    }
}

/// The body GitHub expects when creating a label.
#[derive(Serialize)]
struct LabelPayload<'a> {
    name: &'a str,
    color: &'a str,
    description: &'a str,
}

impl<'a> From<&'a RepoLabel> for LabelPayload<'a> {
    fn from(label: &'a RepoLabel) -> Self {
        Self {
            name: &label.name,
            color: &label.color,
            description: &label.description,
        }
    }
}

/// The body GitHub expects when creating or updating a milestone.
#[derive(Serialize)]
struct MilestonePayload<'a> {
    title: &'a str,
    description: &'a str,
    state: String,
}

impl<'a> From<&'a RepoMilestoneSpec> for MilestonePayload<'a> {
    fn from(milestone: &'a RepoMilestoneSpec) -> Self {
        Self {
            title: &milestone.title,
            description: &milestone.description,
            state: milestone.state.to_string(),
        }
    }
}

fn settings_patch_payload(diffs: &[SettingDiff]) -> String {
    let mut map = serde_json::Map::new();
    for diff in diffs {
        match diff {
            SettingDiff::AllowMergeCommit { desired, .. } => {
                map.insert("allow_merge_commit".into(), (*desired).into());
            }
            SettingDiff::AllowSquashMerge { desired, .. } => {
                map.insert("allow_squash_merge".into(), (*desired).into());
            }
            SettingDiff::AllowRebaseMerge { desired, .. } => {
                map.insert("allow_rebase_merge".into(), (*desired).into());
            }
            SettingDiff::DeleteBranchOnMerge { desired, .. } => {
                map.insert("delete_branch_on_merge".into(), (*desired).into());
            }
            SettingDiff::MergeCommitTitle { desired, .. } => {
                map.insert("merge_commit_title".into(), desired.to_string().into());
            }
            SettingDiff::MergeCommitMessage { desired, .. } => {
                map.insert("merge_commit_message".into(), desired.to_string().into());
            }
        }
    }
    serde_json::Value::Object(map).to_string()
}

/// The `total_count` of a search reply.
fn parse_search_total(reply: &str) -> Result<usize, String> {
    let value: serde_json::Value = serde_json::from_str(reply).map_err(|err| err.to_string())?;
    value
        .get("total_count")
        .and_then(serde_json::Value::as_u64)
        .and_then(|count| usize::try_from(count).ok())
        .ok_or_else(|| "the search reply has no total_count".to_owned())
}

fn percent_encode_path_segment(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

/// The search that counts every issue and pull request of the repository carrying `label`,
/// open or closed: no `state:` qualifier, so the delete guard sees the whole history.
fn label_usage_search(repository: &str, label: &str) -> String {
    format!("repo:{repository} label:\"{label}\"")
}

#[cfg(test)]
mod label_usage_tests {
    use super::label_usage_search;

    #[test]
    fn the_label_usage_search_does_not_filter_on_state() {
        let search = label_usage_search("o/r", "type:bug");
        assert_eq!(search, "repo:o/r label:\"type:bug\"");
        assert!(!search.contains("state:"));
    }
}

fn paginate<T>(
    runner: &GhRunner,
    query: &str,
    mut extract_page: impl FnMut(&str) -> Result<(Option<String>, Vec<T>), GhError>,
) -> Result<Vec<T>, GhError> {
    let mut items = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let reply = runner.graphql(query, &cursor_fields(cursor.as_deref()))?;
        let (next_cursor, page_items) = extract_page(&reply)?;
        items.extend(page_items);
        if let Some(next) = next_cursor {
            cursor = Some(next);
        } else {
            break;
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::repo::{MergeCommitMessage, MergeCommitTitle};

    // The strings below are what the former `#[derive(Serialize)]` on the domain types produced;
    // the wire format must not change with the types.
    #[test]
    fn label_payload_matches_the_wire_format() {
        let label = RepoLabel::new("type:feat", "#1D76DB", "New \"feature\"");
        assert_eq!(
            serde_json::to_string(&LabelPayload::from(&label)).unwrap(),
            r#"{"name":"type:feat","color":"1d76db","description":"New \"feature\""}"#
        );
    }

    #[test]
    fn milestone_payload_matches_the_wire_format() {
        let open = RepoMilestoneSpec {
            title: "v1".into(),
            description: "Stable".into(),
            state: crate::domain::repo::MilestoneState::Open,
        };
        let closed = RepoMilestoneSpec {
            state: crate::domain::repo::MilestoneState::Closed,
            ..open.clone()
        };
        assert_eq!(
            serde_json::to_string(&MilestonePayload::from(&open)).unwrap(),
            r#"{"title":"v1","description":"Stable","state":"open"}"#
        );
        assert_eq!(
            serde_json::to_string(&MilestonePayload::from(&closed)).unwrap(),
            r#"{"title":"v1","description":"Stable","state":"closed"}"#
        );
    }

    #[test]
    fn the_search_total_is_read_from_the_reply() {
        assert_eq!(
            parse_search_total(r#"{"total_count": 7, "items": []}"#),
            Ok(7)
        );
        assert!(parse_search_total(r#"{"items": []}"#).is_err());
        assert!(parse_search_total("not json").is_err());
    }

    #[test]
    fn percent_encodes_spaces_and_special_characters() {
        assert_eq!(
            percent_encode_path_segment("good first issue"),
            "good%20first%20issue"
        );
        assert_eq!(percent_encode_path_segment("type:feat"), "type%3Afeat");
        assert_eq!(
            percent_encode_path_segment("simple-name_1.0"),
            "simple-name_1.0"
        );
    }

    #[test]
    fn settings_patch_payload_serializes_only_differing_fields() {
        let diffs = vec![
            SettingDiff::AllowSquashMerge {
                current: true,
                desired: false,
            },
            SettingDiff::DeleteBranchOnMerge {
                current: false,
                desired: true,
            },
            SettingDiff::MergeCommitTitle {
                current: MergeCommitTitle::MergeMessage,
                desired: MergeCommitTitle::PrTitle,
            },
            SettingDiff::MergeCommitMessage {
                current: MergeCommitMessage::PrTitle,
                desired: MergeCommitMessage::PrBody,
            },
        ];

        let payload_str = settings_patch_payload(&diffs);
        let payload: serde_json::Value = serde_json::from_str(&payload_str).unwrap();
        assert_eq!(payload["allow_squash_merge"], false);
        assert_eq!(payload["delete_branch_on_merge"], true);
        assert_eq!(payload["merge_commit_title"], "PR_TITLE");
        assert_eq!(payload["merge_commit_message"], "PR_BODY");
        assert!(payload.get("allow_merge_commit").is_none());
    }
}
