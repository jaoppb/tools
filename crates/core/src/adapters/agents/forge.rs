//! The pull request of a task branch, read with `gh`.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::adapters::github::runner::GhRunner;
use crate::application::agents::{Checks, ForgeError, ForgePort, PullRequest, PullRequestState};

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
            .map_err(|error| ForgeError(error.to_string()))?;
        parse(&printed).map_err(|error| ForgeError(format!("gh answered {error}")))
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
        url: pr.url,
        head: pr.head_ref_oid,
    }))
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
}
