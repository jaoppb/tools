//! The GitHub calls behind `tools release issue`: finding the open bump issue, filing it, and
//! completing its labels, milestone, parent and Project card.

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::{
    CreatedIssue, OpenIssue, ParentIssue, parse_created, parse_item_id, parse_open_issues,
    parse_parent, parse_status_field,
};
use crate::adapters::github::query;
use crate::adapters::github::runner::GhRunner;
use crate::adapters::github::target::Target;

/// The issue endpoints of one repository, reached through a `gh` runner.
#[derive(Debug, Clone)]
pub struct GhReleaseIssue {
    target: Target,
    runner: GhRunner,
}

impl GhReleaseIssue {
    /// The calls for `target`, through the installed `gh`.
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self {
            target,
            runner: GhRunner::default(),
        }
    }

    fn endpoint(&self, subpath: &str) -> String {
        format!("repos/{}/{subpath}", self.target.full_name())
    }

    /// Every open issue of the repository (pull requests excluded), every page.
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed or malformed request.
    pub fn open_issues(&self) -> Result<Vec<OpenIssue>, GhError> {
        let reply = self
            .runner
            .rest_get_pages(&self.endpoint("issues?state=open&per_page=100"))?;
        parse_open_issues(&reply)
    }

    /// The issue `number`, `None` when the repository has none.
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed or malformed request.
    pub fn issue(&self, number: u64) -> Result<Option<ParentIssue>, GhError> {
        match self
            .runner
            .rest_get(&self.endpoint(&format!("issues/{number}")))
        {
            Ok(reply) => parse_parent(&reply).map(Some),
            Err(GhError::Failed { reason })
                if reason.contains("404") || reason.contains("Not Found") =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Files the issue with its labels and milestone (by number).
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed or malformed request.
    pub fn create(
        &self,
        title: &str,
        body: &str,
        labels: &[String],
        milestone: u64,
    ) -> Result<CreatedIssue, GhError> {
        let payload = serde_json::json!({
            "title": title,
            "body": body,
            "labels": labels,
            "milestone": milestone,
        });
        let reply = self
            .runner
            .rest_post(&self.endpoint("issues"), &payload.to_string())?;
        parse_created(&reply)
    }

    /// Adds `labels` to the issue, keeping the ones it has.
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed request.
    pub fn add_labels(&self, number: u64, labels: &[String]) -> Result<(), GhError> {
        let payload = serde_json::json!({ "labels": labels });
        self.runner
            .rest_post(
                &self.endpoint(&format!("issues/{number}/labels")),
                &payload.to_string(),
            )
            .map(drop)
    }

    /// Puts the issue in the milestone `milestone` (its number).
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed request.
    pub fn set_milestone(&self, number: u64, milestone: u64) -> Result<(), GhError> {
        let payload = serde_json::json!({ "milestone": milestone });
        self.runner
            .rest_patch(
                &self.endpoint(&format!("issues/{number}")),
                &payload.to_string(),
            )
            .map(drop)
    }

    /// Makes the issue with REST id `child` a sub-issue of `parent`.
    ///
    /// # Errors
    ///
    /// Returns the [`GhError`] of a failed request.
    pub fn link_parent(&self, parent: u64, child: u64) -> Result<(), GhError> {
        let payload = serde_json::json!({ "sub_issue_id": child });
        self.runner
            .rest_post(
                &self.endpoint(&format!("issues/{parent}/sub_issues")),
                &payload.to_string(),
            )
            .map(drop)
    }

    /// Whether the issue has a card on the Project of the target.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::MissingProject`] without a Project, and the [`GhError`] of a failed
    /// or malformed request.
    pub fn has_card(&self, number: u64) -> Result<bool, GhError> {
        let project = self.target.required_project()?;
        let reply = self
            .runner
            .graphql(&query::item_of_issue(&self.target, number), &[])?;
        Ok(parse_item_id(&reply, project)?.is_some())
    }

    /// Puts the issue (by node id) on the Project of the target, with no Status.
    ///
    /// # Errors
    ///
    /// Returns [`GhError::MissingProject`] without a Project, and the [`GhError`] of a failed
    /// or malformed request.
    pub fn add_card(&self, node_id: &str) -> Result<(), GhError> {
        self.target.required_project()?;
        let reply = self
            .runner
            .graphql(&query::status_field(&self.target), &[])?;
        let project = parse_status_field(&reply)?;
        self.runner
            .graphql(
                query::ADD_PROJECT_ITEM,
                &[
                    format!("project={}", project.project()),
                    format!("content={node_id}"),
                ],
            )
            .map(drop)
    }
}
