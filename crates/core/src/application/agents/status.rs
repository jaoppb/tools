//! `status`: the run as the state file, Herdr and the forge see it now.

use crate::domain::agents::{Run, Task};

use super::ports::{
    AgentStatus, ForgeError, ForgePort, HerdrError, HerdrPort, PullRequest, PullRequestState,
};

/// The run with what Herdr and the forge say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReport {
    /// The coordinator's state; `None` when it is not found or not recorded.
    pub coordinator: Option<AgentStatus>,
    /// The tasks.
    pub tasks: Vec<TaskStatus>,
    /// Where the state file and the live picture disagree.
    pub differences: Vec<String>,
}

/// One task now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStatus {
    /// What the run records.
    pub task: Task,
    /// The agent's state; `None` when there is no such agent.
    pub agent: Option<AgentStatus>,
    /// The pull request of the branch.
    pub pull_request: Option<PullRequest>,
}

/// Why the picture cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StatusError {
    /// Herdr failed.
    #[error(transparent)]
    Herdr(#[from] HerdrError),
    /// The forge failed.
    #[error(transparent)]
    Forge(#[from] ForgeError),
}

/// Reads every task of `run` from Herdr and the forge.
///
/// # Errors
///
/// Returns [`StatusError`] when either cannot be asked; a missing agent is a difference, not an
/// error.
pub fn status(
    herdr: &dyn HerdrPort,
    forge: &dyn ForgePort,
    run: &Run,
) -> Result<StatusReport, StatusError> {
    let mut differences = Vec::new();
    let coordinator = match &run.coordinator {
        Some(pane) => {
            let found = find(herdr, pane)?.map(|(status, _)| status);
            if found.is_none() {
                differences.push(format!("coordinator: no agent in pane {pane}"));
            }
            found
        }
        None => None,
    };
    let mut tasks = Vec::new();
    for task in &run.tasks {
        let found = find(herdr, &task.agent)?;
        let pull_request = forge.pull_request(&task.branch)?;
        compare(
            task,
            found.as_ref(),
            pull_request.as_ref(),
            &mut differences,
        );
        tasks.push(TaskStatus {
            task: task.clone(),
            agent: found.map(|(status, _)| status),
            pull_request,
        });
    }
    Ok(StatusReport {
        coordinator,
        tasks,
        differences,
    })
}

fn find(herdr: &dyn HerdrPort, target: &str) -> Result<Option<(AgentStatus, String)>, HerdrError> {
    match herdr.agent(target) {
        Ok(info) => Ok(Some((info.status, info.pane))),
        Err(HerdrError::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn compare(
    task: &Task,
    agent: Option<&(AgentStatus, String)>,
    pull_request: Option<&PullRequest>,
    differences: &mut Vec<String>,
) {
    if task.cleaned {
        // Its agent and worktree are gone on purpose.
        return;
    }
    let mut differs = |what: String| differences.push(format!("task {}: {what}", task.id));
    match agent {
        None => differs(format!("agent {} is not running", task.agent)),
        Some((_, pane)) => {
            if let Some(recorded) = &task.pane
                && recorded != pane
            {
                differs(format!(
                    "agent {} is in pane {pane}, not {recorded}",
                    task.agent
                ));
            }
        }
    }
    match pull_request {
        None => {
            if let Some(url) = &task.pr_url {
                differs(format!(
                    "{url} is recorded but the branch has no pull request"
                ));
            }
        }
        Some(found) => {
            match &task.pr_url {
                None => differs(format!("{} is not recorded", found.url)),
                Some(url) if *url != found.url => {
                    differs(format!("recorded {url}, the branch has {}", found.url));
                }
                Some(_) => {}
            }
            if found.state == PullRequestState::Open
                && let Some(head) = &task.head_sha
                && !found.head.starts_with(head.as_str())
            {
                differs(format!("head is {}, verified was {head}", found.head));
            }
        }
    }
}
