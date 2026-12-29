//! The pull request of a task branch, read with `gh`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::adapters::github::runner::GhRunner;
use crate::application::agents::{
    Checks, ForgeError, ForgePort, MergeMethod, Mergeable, PullRequest, PullRequestState,
};

/// `gh`, run in the repository at a directory.
#[derive(Debug)]
pub struct GhForge {
    runner: GhRunner,
    directory: PathBuf,
}

impl GhForge {
    /// Reads pull requests with `runner` from the repository in `directory`.
    #[must_use]
    pub fn new(runner: GhRunner, directory: &Path) -> Self {
        Self {
            runner,
            directory: directory.to_path_buf(),
        }
    }
}

impl ForgePort for GhForge {
    fn pull_request(&self, branch: &str) -> Result<Option<PullRequest>, ForgeError> {
        let printed = self
            .runner
            .pr_of_branch(&self.directory, branch)
            .map_err(failed)?;
        parse(&printed).map_err(answered)
    }

    fn merged_heads(&self, branch: &str, base: &str) -> Result<Vec<String>, ForgeError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Head {
            head_ref_oid: String,
        }
        let printed = self
            .runner
            .pr_merged(&self.directory, branch, base)
            .map_err(failed)?;
        let heads: Vec<Head> = serde_json::from_str(&printed).map_err(answered)?;
        Ok(heads.into_iter().map(|head| head.head_ref_oid).collect())
    }

    fn contained(&self, base: &str, sha: &str) -> Result<bool, ForgeError> {
        match self.runner.commits_ahead(&self.directory, base, sha) {
            Ok(ahead) => Ok(ahead.trim() == "0"),
            // A commit that was never pushed.
            Err(error) if error.to_string().contains("HTTP 404") => Ok(false),
            Err(error) => Err(failed(error)),
        }
    }

    fn merge_method(&self) -> Result<MergeMethod, ForgeError> {
        let printed = self
            .runner
            .merge_settings(&self.directory)
            .map_err(failed)?;
        let allowed: Allowed = serde_json::from_str(&printed).map_err(answered)?;
        allowed
            .method()
            .ok_or_else(|| ForgeError("the repository allows no merge method".to_owned()))
    }

    fn merge(&self, url: &str, method: MergeMethod, head: &str) -> Result<(), ForgeError> {
        self.runner
            .pr_merge(&self.directory, url, method.name(), head)
            .map_err(failed)
    }

    fn issue_open(&self, issue: u64) -> Result<bool, ForgeError> {
        let state = self
            .runner
            .issue_state(&self.directory, issue)
            .map_err(failed)?;
        Ok(state != "CLOSED")
    }

    fn open_pull_request(
        &self,
        base: &str,
        branch: &str,
        title: &str,
        body: &str,
    ) -> Result<String, ForgeError> {
        let printed = self
            .runner
            .pr_open(&self.directory, base, branch, title, body)
            .map_err(failed)?;
        // `gh` may print notices before the URL, which comes last.
        Ok(printed.lines().last().unwrap_or_default().trim().to_owned())
    }

    fn edit_pull_request(
        &self,
        branch: &str,
        title: Option<&str>,
        body: &str,
    ) -> Result<(), ForgeError> {
        self.runner
            .pr_rewrite(&self.directory, branch, title, body)
            .map_err(failed)
    }
}

fn failed(error: impl std::fmt::Display) -> ForgeError {
    ForgeError(error.to_string())
}

fn answered(error: serde_json::Error) -> ForgeError {
    ForgeError(format!("gh answered {error}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_field_names, reason = "the field names are GitHub's")]
struct Allowed {
    merge_commit_allowed: bool,
    squash_merge_allowed: bool,
    rebase_merge_allowed: bool,
}

impl Allowed {
    const fn method(&self) -> Option<MergeMethod> {
        if self.merge_commit_allowed {
            Some(MergeMethod::Merge)
        } else if self.squash_merge_allowed {
            Some(MergeMethod::Squash)
        } else if self.rebase_merge_allowed {
            Some(MergeMethod::Rebase)
        } else {
            None
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePr {
    url: String,
    state: String,
    head_ref_oid: String,
    #[serde(default)]
    status_check_rollup: Option<Vec<WireCheck>>,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    mergeable: Option<String>,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    base_ref_name: String,
    #[serde(default)]
    closing_issues_references: Vec<WireIssue>,
}

#[derive(Deserialize)]
struct WireIssue {
    number: u64,
    url: String,
}

/// A check run carries `status` and `conclusion`; a commit status carries `state`.
#[derive(Deserialize)]
struct WireCheck {
    status: Option<String>,
    conclusion: Option<String>,
    state: Option<String>,
}

fn parse(printed: &str) -> Result<Option<PullRequest>, serde_json::Error> {
    let listed: Vec<WirePr> = serde_json::from_str(printed)?;
    Ok(listed.into_iter().next().map(|pr| PullRequest {
        checks: checks(&pr.status_check_rollup.unwrap_or_default()),
        state: match pr.state.as_str() {
            "MERGED" => PullRequestState::Merged,
            "CLOSED" => PullRequestState::Closed,
            _ => PullRequestState::Open,
        },
        draft: pr.is_draft,
        mergeable: match pr.mergeable.as_deref() {
            Some("MERGEABLE") => Mergeable::Yes,
            Some("CONFLICTING") => Mergeable::Conflicting,
            _ => Mergeable::Unknown,
        },
        changes_requested: pr.review_decision.as_deref() == Some("CHANGES_REQUESTED"),
        base: pr.base_ref_name,
        closes: closes(&pr.url, &pr.closing_issues_references),
        url: pr.url,
        head: pr.head_ref_oid,
    }))
}

/// The closed issues that live in the repository of the pull request at `url`.
fn closes(url: &str, listed: &[WireIssue]) -> Vec<u64> {
    let repository = url.split_once("/pull/").map_or(url, |(found, _)| found);
    let here = format!("{repository}/issues/");
    listed
        .iter()
        .filter(|issue| issue.url.starts_with(&here))
        .map(|issue| issue.number)
        .collect()
}

fn checks(listed: &[WireCheck]) -> Checks {
    let mut pending = false;
    for check in listed {
        let result = match (&check.state, &check.status) {
            (Some(state), _) => Some(state.as_str()),
            (None, Some(status)) if status == "COMPLETED" => check.conclusion.as_deref(),
            _ => None,
        };
        match result {
            Some("SUCCESS" | "NEUTRAL" | "SKIPPED") => {}
            Some("PENDING" | "EXPECTED") | None => pending = true,
            Some(_) => return Checks::Failed,
        }
    }
    match (listed.is_empty(), pending) {
        (true, _) => Checks::None,
        (false, true) => Checks::Pending,
        (false, false) => Checks::Passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_check_outweighs_pending_and_passed_ones() {
        let found = parse(
            r#"[{"url":"u","state":"OPEN","headRefOid":"abc","statusCheckRollup":[
                {"status":"IN_PROGRESS","conclusion":""},
                {"status":"COMPLETED","conclusion":"FAILURE"},
                {"state":"SUCCESS"}]}]"#,
        )
        .expect("parses");

        assert_eq!(found.expect("one pull request").checks, Checks::Failed);
    }

    #[test]
    fn unfinished_checks_are_pending_and_no_pull_request_is_none() {
        let found = parse(
            r#"[{"url":"u","state":"MERGED","headRefOid":"abc","statusCheckRollup":[
                {"status":"QUEUED","conclusion":""}]}]"#,
        )
        .expect("parses")
        .expect("one pull request");

        assert_eq!(found.checks, Checks::Pending);
        assert_eq!(found.state, PullRequestState::Merged);
        assert_eq!(parse("[]").expect("parses"), None);
    }

    #[test]
    fn an_issue_of_another_repository_is_not_closed_here() {
        let found = parse(
            r#"[{"url":"https://h/o/r/pull/9","state":"OPEN","headRefOid":"abc",
                "isDraft":true,"mergeable":"CONFLICTING","reviewDecision":"CHANGES_REQUESTED",
                "baseRefName":"main","closingIssuesReferences":[
                {"number":1,"url":"https://h/o/r/issues/1"},
                {"number":2,"url":"https://h/o/other/issues/2"}]}]"#,
        )
        .expect("parses")
        .expect("one pull request");

        assert_eq!(found.closes, [1]);
        assert!(found.draft && found.changes_requested);
        assert_eq!(found.mergeable, Mergeable::Conflicting);
        assert_eq!(found.base, "main");
    }

    #[test]
    fn the_merge_method_prefers_a_merge_commit_then_squash() {
        let allowed = |merge, squash, rebase| Allowed {
            merge_commit_allowed: merge,
            squash_merge_allowed: squash,
            rebase_merge_allowed: rebase,
        };
        assert_eq!(allowed(true, true, true).method(), Some(MergeMethod::Merge));
        assert_eq!(
            allowed(false, true, true).method(),
            Some(MergeMethod::Squash)
        );
        assert_eq!(
            allowed(false, false, true).method(),
            Some(MergeMethod::Rebase)
        );
        assert_eq!(allowed(false, false, false).method(), None);
    }
}
