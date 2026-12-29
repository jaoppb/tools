//! `cleanup`: remove a finished task's worktree, branches and scratch directory, keeping
//! whatever is not proven to be safe on the remote.

use std::path::{Path, PathBuf};

use crate::domain::agents::{Task, scratch};

use super::failure::{Failure, base_of, task_of};
use super::ports::{
    AgentStatus, ForgePort, GitPort, HerdrError, HerdrPort, PullRequestState, StatePort,
};

/// What `cleanup` is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupRequest {
    /// The task.
    pub task: u64,
    /// Whether the worktree was never used, so there is no merged pull request.
    pub unused: bool,
    /// Whether the branches stay.
    pub keep_branches: bool,
    /// Where `cleanup` runs from, which must not be the worktree it removes.
    pub cwd: PathBuf,
    /// The system's temporary directory.
    pub temp: PathBuf,
}

/// What `cleanup` did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// What was removed.
    pub removed: Vec<String>,
    /// What stays, and why.
    pub kept: Vec<String>,
    /// Whether something stays that was not asked to, because it is not proven.
    pub unproven: bool,
}

/// A branch tip and whether it may be deleted.
struct Tip {
    sha: String,
    proven: bool,
}

/// Cleans up the task.
///
/// # Errors
///
/// Returns [`Failure::Refused`], having removed nothing, when the agent is busy, the pull request
/// is not merged or the worktree holds uncommitted files.
pub fn cleanup(
    herdr: &dyn HerdrPort,
    git: &dyn GitPort,
    forge: &dyn ForgePort,
    store: &dyn StatePort,
    request: &CleanupRequest,
) -> Result<CleanupReport, Failure> {
    let run = store.load()?.ok_or(Failure::UnknownTask(request.task))?;
    let task = task_of(&run, request.task)?;
    let base = base_of(&run);
    idle(herdr, task)?;
    let worktree = task
        .worktree
        .as_deref()
        .filter(|path| Path::new(path).exists());
    if let Some(path) = worktree {
        clean(git, task, path, &request.cwd)?;
    }
    let local = git.branch_tip(&task.branch)?;
    let remote = git.remote_tip(&task.branch)?;
    let (local, remote) = if request.unused {
        unused(forge, task, base, local, remote)?
    } else {
        merged(forge, task, base, local, remote)?
    };

    let mut report = CleanupReport::default();
    if let Some(path) = worktree {
        remove_worktree(herdr, git, task, path)?;
        report.removed.push(format!("worktree {path}"));
    }
    let name = &task.branch;
    for (tip, what, on_remote) in [
        (local, format!("local branch {name}"), false),
        (remote, format!("remote branch {name}"), true),
    ] {
        let Some(tip) = tip else { continue };
        if request.keep_branches {
            report.kept.push(format!("{what}: --keep-branches"));
        } else if !tip.proven {
            report.unproven = true;
            report.kept.push(format!(
                "{what}: {} is neither on {base} nor the head of a pull request merged into it",
                tip.sha
            ));
        } else {
            let deleted = if on_remote {
                git.delete_remote_branch(name, &tip.sha)
            } else {
                git.delete_branch(name, &tip.sha)
            };
            deleted?;
            report.removed.push(what);
        }
    }
    if let Some(path) = &task.scratch {
        remove_scratch(Path::new(path), &request.temp, &mut report);
    }
    store.update(&mut |run| {
        if let Some(task) = run.task_mut(request.task) {
            task.cleaned = true;
        }
    })?;
    Ok(report)
}

fn refused(why: String) -> Failure {
    Failure::Refused(format!("nothing was removed: {why}"))
}

fn idle(herdr: &dyn HerdrPort, task: &Task) -> Result<(), Failure> {
    match herdr.agent(&task.agent) {
        Ok(info) if matches!(info.status, AgentStatus::Working | AgentStatus::Blocked) => Err(
            refused(format!("agent {} is {}", task.agent, info.status.name())),
        ),
        Ok(_) | Err(HerdrError::NotFound(_)) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn clean(git: &dyn GitPort, task: &Task, path: &str, cwd: &Path) -> Result<(), Failure> {
    if cwd.starts_with(path) {
        return Err(refused(format!("run cleanup from outside {path}")));
    }
    let branch = git.checked_out(path)?;
    if branch.as_deref() != Some(task.branch.as_str()) {
        return Err(refused(format!(
            "{path} has {} checked out, not {}",
            branch.as_deref().unwrap_or("a detached HEAD"),
            task.branch
        )));
    }
    let changed = git.uncommitted(path)?;
    if !changed.is_empty() {
        return Err(refused(format!(
            "{path} has uncommitted files: {}",
            changed.join(", ")
        )));
    }
    Ok(())
}

type Tips = (Option<Tip>, Option<Tip>);

/// For a merged task: each tip is proven on its own.
fn merged(
    forge: &dyn ForgePort,
    task: &Task,
    base: &str,
    local: Option<String>,
    remote: Option<String>,
) -> Result<Tips, Failure> {
    let found = forge.pull_request(&task.branch)?;
    if found.is_none_or(|pr| pr.state != PullRequestState::Merged) {
        return Err(refused(format!(
            "{} has no merged pull request; --unused removes a worktree that was never used",
            task.branch
        )));
    }
    let heads = forge.merged_heads(&task.branch, base)?;
    let prove = |sha: String| -> Result<Tip, Failure> {
        let proven = heads.contains(&sha) || forge.contained(base, &sha)?;
        Ok(Tip { sha, proven })
    };
    Ok((
        local.map(prove).transpose()?,
        remote.map(prove).transpose()?,
    ))
}

/// For `--unused`: no pull request, and no commit `base` lacks.
fn unused(
    forge: &dyn ForgePort,
    task: &Task,
    base: &str,
    local: Option<String>,
    remote: Option<String>,
) -> Result<Tips, Failure> {
    if let Some(found) = forge.pull_request(&task.branch)? {
        return Err(refused(format!("{} was used: {}", task.branch, found.url)));
    }
    let prove = |sha: String| -> Result<Tip, Failure> {
        if !forge.contained(base, &sha)? {
            return Err(refused(format!(
                "{} was used: {sha} is not on {base}",
                task.branch
            )));
        }
        Ok(Tip { sha, proven: true })
    };
    Ok((
        local.map(prove).transpose()?,
        remote.map(prove).transpose()?,
    ))
}

fn remove_worktree(
    herdr: &dyn HerdrPort,
    git: &dyn GitPort,
    task: &Task,
    path: &str,
) -> Result<(), Failure> {
    if let Some(workspace) = &task.workspace {
        match herdr.remove_worktree(workspace) {
            Ok(()) => return Ok(()),
            // The workspace was closed; the worktree is still there.
            Err(HerdrError::NotFound(_)) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(git.remove_worktree(path)?)
}

fn remove_scratch(path: &Path, temp: &Path, report: &mut CleanupReport) {
    let shown = format!("scratch directory {}", path.display());
    if !path.exists() {
        return;
    }
    // Resolved, so that a link below the temporary directory cannot lead out of it.
    let resolved = path.canonicalize().ok().zip(temp.canonicalize().ok());
    let allowed = scratch::deletable(path, temp)
        && resolved.is_some_and(|(path, temp)| scratch::deletable(&path, &temp));
    let why = if allowed {
        match std::fs::remove_dir_all(path) {
            Ok(()) => {
                report.removed.push(shown);
                return;
            }
            Err(error) => error.to_string(),
        }
    } else {
        format!("it is not a directory inside {}", temp.display())
    };
    report.unproven = true;
    report.kept.push(format!("{shown}: {why}"));
}
