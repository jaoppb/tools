//! `overlap`: files that more than one running task changes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::domain::agents::Run;

use super::failure::{Failure, base_of};
use super::ports::{ForgePort, GitPort, PullRequestState};

/// One file and the running tasks that change it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    /// The file, relative to the repository.
    pub file: String,
    /// The tasks, two or more.
    pub tasks: Vec<u64>,
}

/// The overlaps of the tasks that are neither merged nor cleaned up: what each branch changes
/// since it left the base, and what its worktree holds uncommitted.
///
/// # Errors
///
/// Returns [`Failure`] when git or the forge fails.
pub fn overlap(
    git: &dyn GitPort,
    forge: &dyn ForgePort,
    run: &Run,
) -> Result<Vec<Overlap>, Failure> {
    let base = base_of(run);
    let mut changed: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for task in run.tasks.iter().filter(|task| !task.cleaned) {
        let merged = forge
            .pull_request(&task.branch)?
            .is_some_and(|pr| pr.state == PullRequestState::Merged);
        if merged {
            continue;
        }
        let mut files = Vec::new();
        if git.branch_tip(&task.branch)?.is_some() {
            files = git.changed_since_base(base, &task.branch)?;
        }
        if let Some(path) = &task.worktree
            && Path::new(path).exists()
        {
            files.extend(git.uncommitted(path)?);
        }
        for file in files {
            changed.entry(file).or_default().insert(task.id);
        }
    }
    Ok(changed
        .into_iter()
        .filter(|(_, tasks)| tasks.len() > 1)
        .map(|(file, tasks)| Overlap {
            file,
            tasks: tasks.into_iter().collect(),
        })
        .collect())
}
