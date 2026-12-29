//! `finish`: push a worker's branch, open or update its pull request and send `[DONE]`.

use crate::domain::agents::{Kind, Message, Refusal, Run, Task, closing};

use super::delivery::Waits;
use super::failure::{Failure, base_of, task_of};
use super::ports::{ForgePort, GitPort, HerdrPort, PullRequest, PullRequestState, StatePort};
use super::send::{SendError, Sent, send};

/// What `finish` is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishRequest {
    /// The task.
    pub task: u64,
    /// The pull request title; required to open one.
    pub title: Option<String>,
    /// The pull request body.
    pub body: Option<String>,
    /// The observed check and test results.
    pub checks: Option<String>,
    /// The agent or pane to report to, when not the coordinator the run records.
    pub to: Option<String>,
    /// The task's worktree, where `finish` runs.
    pub worktree: String,
}

/// A finished task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// The pull request.
    pub url: String,
    /// The head that was pushed.
    pub head: String,
    /// Whether the pull request was opened now.
    pub opened: bool,
    /// The `[DONE]` that was sent.
    pub sent: Sent,
}

/// Why `finish` stopped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FinishError {
    /// Before or while pushing and opening the pull request.
    #[error(transparent)]
    Verb(#[from] Failure),
    /// Required options are absent or blank.
    #[error("finish is missing {}; nothing was pushed", .0.join(", "))]
    Missing(Vec<&'static str>),
    /// The message cannot be built.
    #[error(transparent)]
    Message(#[from] Refusal),
    /// The branch is pushed and the pull request is there, but `[DONE]` did not arrive.
    #[error("{url} is up to date, but [DONE] was not delivered; run finish again. {error}")]
    Delivery {
        /// The pull request.
        url: String,
        /// Why.
        error: SendError,
    },
}

/// Finishes the task from its worktree.
///
/// # Errors
///
/// Returns [`FinishError`]; every refusal comes before anything is pushed.
pub fn finish(
    herdr: &dyn HerdrPort,
    store: &dyn StatePort,
    forge: &dyn ForgePort,
    git: &dyn GitPort,
    request: &FinishRequest,
    waits: Waits,
) -> Result<Finished, FinishError> {
    let run = store
        .load()
        .map_err(Failure::from)?
        .ok_or(Failure::UnknownTask(request.task))?;
    let task = task_of(&run, request.task)?;
    let open = forge
        .pull_request(&task.branch)
        .map_err(Failure::from)?
        .filter(|pr| pr.state == PullRequestState::Open);
    let (body, checks) = given(request, open.as_ref())?;
    ready(git, &run, task, request, body)?;
    let head = git.head(&request.worktree).map_err(Failure::from)?;
    git.push(&request.worktree, &task.branch)
        .map_err(|error| Failure::Refused(format!("not pushed: {error}")))?;
    let url = publish(forge, &run, task, request, open.as_ref(), body)?;
    let message = Message::compose(Kind::Done, request.task, |field| {
        Some(match field.key {
            "pr" => url.clone(),
            "branch" => task.branch.clone(),
            "head" => head.clone(),
            _ => checks.to_owned(),
        })
    })?;
    let sent = send(herdr, store, &message, request.to.as_deref(), waits).map_err(|error| {
        FinishError::Delivery {
            url: url.clone(),
            error,
        }
    })?;
    Ok(Finished {
        url,
        head,
        opened: open.is_none(),
        sent,
    })
}

/// The body and checks, once every option this call needs is there.
fn given<'a>(
    request: &'a FinishRequest,
    open: Option<&PullRequest>,
) -> Result<(&'a str, &'a str), FinishError> {
    let text = |value: &'a Option<String>| value.as_deref().filter(|text| !text.trim().is_empty());
    let title = text(&request.title);
    let body = text(&request.body);
    let checks = text(&request.checks);
    let mut missing = Vec::new();
    if open.is_none() && title.is_none() {
        missing.push("--title");
    }
    if body.is_none() {
        missing.push("--body-file");
    }
    if checks.is_none() {
        missing.push("--checks");
    }
    match (body, checks) {
        (Some(body), Some(checks)) if missing.is_empty() => Ok((body, checks)),
        _ => Err(FinishError::Missing(missing)),
    }
}

/// Refuses a worktree, branch or body that must not be published.
fn ready(
    git: &dyn GitPort,
    run: &Run,
    task: &Task,
    request: &FinishRequest,
    body: &str,
) -> Result<(), Failure> {
    let refused = |why: String| Failure::Refused(format!("nothing was pushed: {why}"));
    let path = &request.worktree;
    let branch = git.checked_out(path)?;
    if branch.as_deref() != Some(task.branch.as_str()) {
        return Err(refused(format!(
            "run finish in the worktree of {}",
            task.branch
        )));
    }
    let unclosed: Vec<String> = task
        .issues
        .iter()
        .filter(|issue| !closing::closes(body, **issue))
        .map(|issue| format!("Closes #{issue}"))
        .collect();
    if !unclosed.is_empty() {
        return Err(refused(format!("the body lacks {}", unclosed.join(", "))));
    }
    let base = base_of(run);
    git.fetch(base)?;
    let changed = git.uncommitted(path)?;
    if !changed.is_empty() {
        return Err(refused(format!(
            "uncommitted files: {}",
            changed.join(", ")
        )));
    }
    if !git.up_to_date(path, base)? {
        return Err(refused(format!(
            "{} is behind origin/{base}; rebase and run the checks again",
            task.branch
        )));
    }
    Ok(())
}

fn publish(
    forge: &dyn ForgePort,
    run: &Run,
    task: &Task,
    request: &FinishRequest,
    open: Option<&PullRequest>,
    body: &str,
) -> Result<String, Failure> {
    let title = request.title.as_deref();
    match open {
        Some(found) => {
            forge.edit_pull_request(&task.branch, title, body)?;
            Ok(found.url.clone())
        }
        None => Ok(forge.open_pull_request(
            base_of(run),
            &task.branch,
            title.unwrap_or_default(),
            body,
        )?),
    }
}
