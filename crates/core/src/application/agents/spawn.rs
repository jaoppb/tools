//! `spawn`: a worktree, an agent in it, the trust prompt if asked, then the brief.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::domain::agents::{Task, trust};

use super::delivery::{DeliveryError, Waits, deliver};
use super::ports::{AgentStatus, HerdrError, HerdrPort, StateError, StatePort, Worktree};
use super::scratch;

/// What to spawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnRequest {
    /// The task number.
    pub task: u64,
    /// The branch prefix, such as `feat`.
    pub branch_type: String,
    /// The branch to start from.
    pub base: String,
    /// The agent kind.
    pub kind: String,
    /// The agent name.
    pub name: String,
    /// The absolute path of the brief file.
    pub brief: String,
    /// The issues of the batch.
    pub issues: Vec<u64>,
    /// Tasks that must merge first.
    pub blocked_by: Vec<u64>,
    /// The pull request policy of the run.
    pub pr_policy: Option<String>,
    /// The coordinator's pane.
    pub coordinator: String,
    /// The agent's start arguments.
    pub args: Vec<String>,
    /// The scratch directory `cleanup` deletes.
    pub scratch: Option<String>,
    /// The temporary directory `scratch` is checked against and recorded with.
    pub temp: PathBuf,
    /// Whether the workspace trust prompt may be confirmed.
    pub confirm_trust: bool,
    /// How long to pause between tries while the new shell loads.
    pub shell_pause: Duration,
}

/// A spawned worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spawned {
    /// The worktree and pane.
    pub worktree: Worktree,
    /// The branch.
    pub branch: String,
    /// Whether the trust prompt was confirmed.
    pub confirmed_trust: bool,
}

/// Why a spawn stopped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpawnError {
    /// The task is already recorded.
    #[error("task {0} is already in the run")]
    Exists(u64),
    /// `cleanup` would refuse the scratch directory.
    #[error("scratch directory {path}: {why}; nothing was created")]
    Scratch {
        /// The directory.
        path: String,
        /// Why it is refused.
        why: String,
    },
    /// The agent waits on a startup dialog, or did not become ready after it was confirmed.
    #[error(
        "agent {name} in pane {pane} waits on a startup dialog ({why}); {keys}. Answer it in that pane, then send the brief: herdr agent prompt {name} \"Read {brief} completely and follow it.\""
    )]
    Waiting {
        /// The agent.
        name: String,
        /// Its pane.
        pane: String,
        /// Why it was left alone.
        why: String,
        /// What was typed into the pane.
        keys: &'static str,
        /// The brief to send afterwards.
        brief: String,
    },
    /// The state cannot be used.
    #[error(transparent)]
    State(#[from] StateError),
    /// Herdr failed.
    #[error(transparent)]
    Herdr(#[from] HerdrError),
    /// The brief did not arrive.
    #[error(transparent)]
    Delivery(#[from] DeliveryError),
}

/// How many times a start is tried while the new pane's shell loads.
const START_TRIES: u32 = 12;

/// How long a confirmed agent has to become ready.
const AFTER_TRUST: Duration = Duration::from_secs(30);

/// Creates the worktree, starts the agent, records the task and sends the brief. The task is
/// recorded as soon as the worktree exists, so a later failure is visible in `status`.
///
/// # Errors
///
/// Returns [`SpawnError`]; the worktree and agent already created are left in place.
pub fn spawn(
    herdr: &dyn HerdrPort,
    store: &dyn StatePort,
    request: &SpawnRequest,
    waits: Waits,
) -> Result<Spawned, SpawnError> {
    if let Some(run) = store.load()?
        && run.task(request.task).is_some()
    {
        return Err(SpawnError::Exists(request.task));
    }
    if let Some(path) = &request.scratch {
        scratch::check(Path::new(path), &[&request.temp]).map_err(|why| SpawnError::Scratch {
            path: path.clone(),
            why,
        })?;
    }
    let branch = format!("{}/{}", request.branch_type, request.task);
    let label = format!("{}-{}", request.branch_type, request.task);
    let worktree = herdr.create_worktree(&branch, &request.base, &label)?;
    record(store, request, &worktree, &branch)?;
    let confirmed_trust = start(herdr, request, &worktree)?;
    let text = format!("Read {} completely and follow it.", request.brief);
    deliver(herdr, &request.name, &text, waits)?;
    Ok(Spawned {
        worktree,
        branch,
        confirmed_trust,
    })
}

fn record(
    store: &dyn StatePort,
    request: &SpawnRequest,
    worktree: &Worktree,
    branch: &str,
) -> Result<(), StateError> {
    store.update(&mut |run| {
        run.coordinator = Some(request.coordinator.clone());
        run.base = Some(request.base.clone());
        if request.pr_policy.is_some() {
            run.pr_policy.clone_from(&request.pr_policy);
        }
        run.tasks.push(Task {
            id: request.task,
            issues: request.issues.clone(),
            blocked_by: request.blocked_by.clone(),
            agent: request.name.clone(),
            kind: request.kind.clone(),
            pane: Some(worktree.pane.clone()),
            workspace: Some(worktree.workspace.clone()),
            worktree: Some(worktree.path.clone()),
            branch: branch.to_owned(),
            start_args: request.args.clone(),
            scratch: request.scratch.clone(),
            scratch_root: request
                .scratch
                .as_ref()
                .map(|_| request.temp.display().to_string()),
            ..Task::default()
        });
    })
}

/// Starts the agent; returns whether a trust prompt was confirmed.
fn start(
    herdr: &dyn HerdrPort,
    request: &SpawnRequest,
    worktree: &Worktree,
) -> Result<bool, SpawnError> {
    let mut tries = 1;
    loop {
        match herdr.start(&request.name, &request.kind, &worktree.pane, &request.args) {
            Ok(()) => return Ok(false),
            Err(HerdrError::PaneBusy(_)) if tries < START_TRIES => {
                tries += 1;
                std::thread::sleep(request.shell_pause);
            }
            Err(HerdrError::NotReady(_)) => break,
            Err(error) => return Err(error.into()),
        }
    }
    let waiting = |why: String, keys: &'static str| SpawnError::Waiting {
        name: request.name.clone(),
        pane: worktree.pane.clone(),
        why,
        keys,
        brief: request.brief.clone(),
    };
    const UNTOUCHED: &str = "no key was pressed";
    if !request.confirm_trust {
        return Err(waiting("--no-confirm-trust".to_owned(), UNTOUCHED));
    }
    let screen = herdr.screen(&request.name)?;
    trust::recognise(&screen, &worktree.path).map_err(|why| waiting(why.to_string(), UNTOUCHED))?;
    herdr.press_enter(&request.name)?;
    herdr
        .wait(
            &request.name,
            &[AgentStatus::Idle, AgentStatus::Done],
            AFTER_TRUST,
        )
        .map_err(|error| {
            let why = format!("not ready after confirming trust: {error}");
            waiting(why, "one Enter was pressed on the trust prompt")
        })?;
    Ok(true)
}
