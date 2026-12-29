//! `pr check` and `pr merge`: whether a task's pull request may be merged, and merging it.

use std::time::{Duration, Instant};

use crate::domain::agents::{Run, Task};

use super::failure::{Failure, base_of, task_of};
use super::ports::{Checks, ForgePort, MergeMethod, Mergeable, PullRequest, PullRequestState};

/// How often the issues a merge closes are looked at before they are reported open.
const CLOSE_LOOKS: u32 = 5;

/// The shortest commit id accepted as naming a head.
const SHORTEST_SHA: usize = 7;

/// What `pr check` and `pr merge` are asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    /// The task.
    pub task: u64,
    /// The verified head, when not the one the worker's `[DONE]` recorded.
    pub sha: Option<String>,
    /// Whether a pull request without any check may be merged.
    pub allow_no_checks: bool,
    /// How long unfinished checks are waited for; zero looks once.
    pub wait: Duration,
    /// How long to pause between two looks.
    pub poll: Duration,
}

/// What `pr check` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The pull request.
    pub pull_request: PullRequest,
    /// Every reason it may not be merged; none means it may.
    pub refusals: Vec<String>,
    /// Whether waiting could change the answer.
    transient: bool,
}

/// A pull request that was merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    /// Its URL.
    pub url: String,
    /// The head that was merged.
    pub head: String,
    /// How.
    pub method: MergeMethod,
    /// The issues it was to close that are still open.
    pub still_open: Vec<u64>,
}

/// Judges the pull request of the task's branch.
///
/// # Errors
///
/// Returns [`Failure`] when the task or its pull request is missing or the forge fails.
pub fn check(forge: &dyn ForgePort, run: &Run, gate: &Gate) -> Result<Verdict, Failure> {
    let task = task_of(run, gate.task)?;
    let started = Instant::now();
    loop {
        let pull_request = forge
            .pull_request(&task.branch)?
            .ok_or_else(|| Failure::Refused(format!("{} has no pull request", task.branch)))?;
        let verdict = judge(task, base_of(run), gate, pull_request);
        let left = gate.wait.saturating_sub(started.elapsed());
        if !verdict.transient || left.is_zero() {
            return Ok(verdict);
        }
        std::thread::sleep(gate.poll.min(left));
    }
}

fn judge(task: &Task, base: &str, gate: &Gate, found: PullRequest) -> Verdict {
    let mut lasting = Vec::new();
    let mut passing = Vec::new();
    match found.state {
        PullRequestState::Open => {}
        state => lasting.push(format!("the pull request is {}", state.name())),
    }
    if found.draft {
        lasting.push("it is a draft".to_owned());
    }
    if found.changes_requested {
        lasting.push("a reviewer requested changes".to_owned());
    }
    match found.mergeable {
        Mergeable::Yes => {}
        Mergeable::Conflicting => lasting.push(format!("it conflicts with {}", found.base)),
        Mergeable::Unknown => passing.push("GitHub has not decided if it can merge".to_owned()),
    }
    if found.base != base {
        lasting.push(format!(
            "it merges into {}, the run's base is {base}",
            found.base
        ));
    }
    for issue in task
        .issues
        .iter()
        .filter(|issue| !found.closes.contains(issue))
    {
        lasting.push(format!("it does not close #{issue}"));
    }
    match gate.sha.as_ref().or(task.head_sha.as_ref()) {
        None => lasting.push(
            "no verified head is recorded; pass --sha <commit> once it is verified".to_owned(),
        ),
        Some(sha) if sha.len() < SHORTEST_SHA || !found.head.starts_with(sha.as_str()) => {
            lasting.push(format!("head is {}, verified was {sha}", found.head));
        }
        Some(_) => {}
    }
    match found.checks {
        Checks::Passed => {}
        Checks::Failed => lasting.push("a check failed".to_owned()),
        Checks::Pending => passing.push("checks are pending".to_owned()),
        Checks::None if gate.allow_no_checks => {}
        Checks::None => {
            passing.push("no check is reported; --allow-no-checks accepts that".to_owned());
        }
    }
    let transient = lasting.is_empty() && !passing.is_empty();
    lasting.append(&mut passing);
    Verdict {
        pull_request: found,
        refusals: lasting,
        transient,
    }
}

/// Merges the task's pull request when [`check`] has nothing against it, pinned to the head it
/// judged, then looks whether the issues it closes are closed.
///
/// # Errors
///
/// Returns [`Failure::Refused`] with every reason against merging, or when the merge was only
/// queued.
pub fn merge(forge: &dyn ForgePort, run: &Run, gate: &Gate) -> Result<Merged, Failure> {
    let verdict = check(forge, run, gate)?;
    if !verdict.refusals.is_empty() {
        return Err(Failure::Refused(format!(
            "not merged: {}",
            verdict.refusals.join("; ")
        )));
    }
    let task = task_of(run, gate.task)?;
    let found = verdict.pull_request;
    let method = forge.merge_method()?;
    forge.merge(&found.url, method, &found.head)?;
    let now = forge.pull_request(&task.branch)?;
    if now.is_none_or(|now| now.state != PullRequestState::Merged) {
        return Err(Failure::Refused(format!(
            "GitHub accepted the merge of {} but it is not merged yet, probably queued",
            found.url
        )));
    }
    let mut open = found.closes.clone();
    for look in 1..=CLOSE_LOOKS {
        let mut still = Vec::new();
        for issue in open {
            if forge.issue_open(issue)? {
                still.push(issue);
            }
        }
        open = still;
        if open.is_empty() || look == CLOSE_LOOKS {
            break;
        }
        std::thread::sleep(gate.poll);
    }
    Ok(Merged {
        url: found.url,
        head: found.head,
        method,
        still_open: open,
    })
}
