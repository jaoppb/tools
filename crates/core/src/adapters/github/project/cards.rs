//! The real [`ProjectState`]: the Project read and written through `gh`.

use crate::adapters::github::cursor_fields;
use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::{
    StatusField, parse_branches, parse_item_id, parse_items, parse_pulls, parse_status_field,
    parse_subject,
};
use crate::adapters::github::query;
use crate::adapters::github::runner::GhRunner;
use crate::adapters::github::target::Target;
use crate::application::{ProjectState, SyncError};
use crate::domain::{
    Branches, Card, Cards, Closes, Closing, IssueNumber, Repo, Snapshot, StatusName, Statuses,
};
use crate::workflow::{ParentResolver, ResolveError, Subject};

/// Reads and writes one Project through a `gh` runner.
#[derive(Debug, Clone)]
pub struct GhProject {
    runner: GhRunner,
    target: Target,
    statuses: Statuses,
}

impl GhProject {
    /// A Project reached through the installed `gh` that is only read for its
    /// membership (the audit): any Status column is accepted.
    #[must_use]
    pub fn new(target: Target) -> Self {
        Self::with_runner(GhRunner::default(), target, Statuses::undeclared())
    }

    /// A Project reached through the installed `gh` whose Status columns are
    /// exactly `statuses`.
    #[must_use]
    pub fn with_statuses(target: Target, statuses: Statuses) -> Self {
        Self::with_runner(GhRunner::default(), target, statuses)
    }

    /// A Project reached through this runner.
    #[must_use]
    pub const fn with_runner(runner: GhRunner, target: Target, statuses: Statuses) -> Self {
        Self {
            runner,
            target,
            statuses,
        }
    }

    fn read(&self) -> Result<Snapshot, GhError> {
        self.target.required_project()?;
        let cards = self.cards_from(None, Vec::new())?;
        let closing = self.closing()?;
        let branches = self.branches()?;
        Ok(Snapshot::new(Cards::new(cards), Closing::new(closing)).with_branches(branches))
    }

    fn branches(&self) -> Result<Branches, GhError> {
        let mut all = Branches::new();
        for repo in self.target.repos() {
            let names = self.branches_for_repo(repo, None, Vec::new())?;
            all = all.with_repo(repo.clone(), names);
        }
        Ok(all)
    }

    fn branches_for_repo(
        &self,
        repo: &Repo,
        cursor: Option<&str>,
        mut names: Vec<String>,
    ) -> Result<Vec<String>, GhError> {
        let request = query::branches_for_repo(&self.target, repo);
        let reply = self.runner.graphql(&request, &cursor_fields(cursor))?;
        let page = parse_branches(&reply)?;
        names.extend_from_slice(page.names());
        match page.next() {
            Some(next) => self.branches_for_repo(repo, Some(next), names),
            None => Ok(names),
        }
    }

    fn cards_from(&self, cursor: Option<&str>, mut cards: Vec<Card>) -> Result<Vec<Card>, GhError> {
        let reply = self
            .runner
            .graphql(&query::items(&self.target), &cursor_fields(cursor))?;
        let page = parse_items(&reply, &self.target, &self.statuses)?;
        cards.extend_from_slice(page.cards());
        match page.next() {
            Some(next) => self.cards_from(Some(next), cards),
            None => Ok(cards),
        }
    }

    fn closing(&self) -> Result<Vec<Closes>, GhError> {
        let mut all_closing = Vec::new();
        for repo in self.target.repos() {
            let closing = self.closing_for_repo(repo, None, Vec::new())?;
            all_closing.extend(closing);
        }
        Ok(all_closing)
    }

    fn closing_for_repo(
        &self,
        repo: &Repo,
        cursor: Option<&str>,
        mut closing: Vec<Closes>,
    ) -> Result<Vec<Closes>, GhError> {
        let request = query::pulls_for_repo(&self.target, repo);
        let reply = self.runner.graphql(&request, &cursor_fields(cursor))?;
        let page = parse_pulls(&reply, repo)?;
        closing.extend_from_slice(page.closing());
        match page.next() {
            Some(next) => self.closing_for_repo(repo, Some(next), closing),
            None => Ok(closing),
        }
    }

    fn write(&self, number: IssueNumber, status: &StatusName) -> Result<(), GhError> {
        let item = self.item_id(number.clone())?;
        let field = self.status_field()?;
        let option = field
            .option(self.statuses.column_of(status))
            .ok_or_else(|| GhError::NoStatusOption {
                name: self.statuses.column_of(status).to_owned(),
                status: status.to_string(),
            })?;
        self.runner
            .graphql(query::SET_STATUS, &assignment(&field, &item, option))?;
        Ok(())
    }

    fn item_id(&self, number: IssueNumber) -> Result<String, GhError> {
        let project = self.target.required_project()?;
        let request = query::item_of_issue_for_repo(&self.target, number.repo(), number.value());
        let reply = self.runner.graphql(&request, &[])?;
        parse_item_id(&reply, project)?.ok_or(GhError::NoItem { number })
    }

    fn status_field(&self) -> Result<StatusField, GhError> {
        let reply = self
            .runner
            .graphql(&query::status_field(&self.target), &[])?;
        parse_status_field(&reply)
    }
}

fn assignment(field: &StatusField, item: &str, option: &str) -> Vec<String> {
    vec![
        format!("project={}", field.project()),
        format!("item={item}"),
        format!("field={}", field.field()),
        format!("option={option}"),
    ]
}

impl ProjectState for GhProject {
    fn snapshot(&self) -> Result<Snapshot, SyncError> {
        self.read().map_err(|error| SyncError::Read {
            reason: error.to_string(),
        })
    }

    fn set_status(&mut self, number: IssueNumber, status: &StatusName) -> Result<(), SyncError> {
        self.write(number.clone(), status)
            .map_err(|error| SyncError::Write {
                number,
                reason: error.to_string(),
            })
    }

    fn set_labels(&mut self, number: IssueNumber, labels: &[String]) -> Result<(), SyncError> {
        self.put_labels(&number, labels)
            .map_err(|error| SyncError::Labels {
                number,
                reason: error.to_string(),
            })
    }
}

impl GhProject {
    /// `PUT repos/<owner>/<repo>/issues/<n>/labels` with the whole set, in the
    /// repository the issue lives in.
    fn put_labels(&self, number: &IssueNumber, labels: &[String]) -> Result<(), GhError> {
        let repo = number.repo();
        let owner = if repo.owner().is_empty() {
            self.target.owner()
        } else {
            repo.owner()
        };
        let name = if repo.name().is_empty() {
            self.target.primary_repo()
        } else {
            repo.name()
        };
        let endpoint = format!("repos/{owner}/{name}/issues/{}/labels", number.value());
        let body = serde_json::json!({ "labels": labels }).to_string();
        self.runner.rest_put(&endpoint, &body)?;
        Ok(())
    }
}

impl ParentResolver for GhProject {
    /// Reads the issue from its own repository, wherever it lives. A repository
    /// GitHub will not resolve is one the token cannot read.
    fn fetch(&self, number: &IssueNumber) -> Result<Subject, ResolveError> {
        let request = query::parent_issue(&self.target, number.repo(), number.value());
        let reply = self
            .runner
            .graphql(&request, &[])
            .map_err(|error| classify(&error))?;
        parse_subject(&reply, number)
            .map_err(|error| ResolveError::Failed(error.to_string()))?
            .ok_or(ResolveError::NotFound)
    }
}

/// `gh` reports a repository the token cannot see as "Could not resolve to a
/// Repository" and a refused one as FORBIDDEN or "not accessible".
fn classify(error: &GhError) -> ResolveError {
    let text = error.to_string();
    let refused = [
        "Could not resolve to a Repository",
        "FORBIDDEN",
        "not accessible",
        "HTTP 403",
    ];
    if refused.iter().any(|marker| text.contains(marker)) {
        ResolveError::Forbidden
    } else {
        ResolveError::Failed(text)
    }
}
