//! `tools repo [<entity>] check|sync`: repository settings, labels, milestones and rulesets against
//! `tools.toml`.
//!
//! `check` exits with 0 when everything is in sync, with 1 on drift (an undeclared label,
//! milestone or ruleset counts when its `unmanaged` policy is `error`) and with 2 on configuration
//! or runtime errors; `sync` reconciles GitHub to `tools.toml` and exits with 1 while such an item
//! remains. `check` accepts the pending close of the release's milestone (see [`pending_close`]).
//! A label that issues or pull requests (open or closed) still carry is never deleted by `sync`
//! (it exits 1 naming it); `sync --no-delete` skips every deletion. A settings write is checked
//! against GitHub's reply and against a re-read after the other writes; a setting that did not
//! take effect makes `sync` exit 1 naming it. A setting or bypass actor list GitHub withholds
//! from the token is never taken to match: the run exits 2 naming it, and `check --skip <entity>`
//! leaves that part out.

pub mod cli;
pub mod consistency;
mod pending_close;

use tools_core::adapters::github::{GhRepo, Target};
use tools_core::application::{RepoSync, RepoSyncError};

use crate::Exit;
use cli::Arguments;

/// Runs `tools repo [<entity>] check|sync`.
///
/// # Errors
///
/// Returns an [`Exit`] with code 1 on drift or file problems, and 2 when the run cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    let resolved = arguments.resolve().map_err(Exit::failed)?;
    if let Some(files) = &resolved.local_files {
        // Reported alone, before any GitHub drift, so the two kinds never share a run.
        let problems = consistency::check(&arguments.root(), files);
        if !problems.is_empty() {
            return Err(Exit::new(problems.join("\n"), 1));
        }
    }
    let is_multi = resolved.repos.len() > 1;
    let mut outputs = Vec::new();
    let mut drift_outputs = Vec::new();
    let skipped: Vec<&str> = arguments
        .skipped()
        .into_iter()
        .map(cli::Entity::noun)
        .collect();
    let notice =
        (!skipped.is_empty()).then(|| format!("not audited (--skip): {}", skipped.join(", ")));

    for (repo, spec) in &resolved.repos {
        let single_target = Target::single(repo.owner(), repo.name(), resolved.target.project());
        let repo_sync = RepoSync::new(GhRepo::new(single_target), spec.clone())
            .with_no_delete(arguments.no_delete())
            .with_pending_close(resolved.pending_close.clone());
        match repo_sync.run(arguments.mode()) {
            Ok(outcome) => {
                let text = outcome.to_string();
                if !text.is_empty() {
                    if is_multi {
                        outputs.push(format!("[{}]\n{text}", repo.name()));
                    } else {
                        outputs.push(text);
                    }
                }
            }
            Err(RepoSyncError::Drift(outcome)) => {
                if is_multi {
                    drift_outputs.push(format!("[{}]\n{outcome}", repo.name()));
                } else {
                    drift_outputs.push(outcome.to_string());
                }
            }
            Err(RepoSyncError::Read(reason) | RepoSyncError::Write(reason)) => {
                let text = if is_multi {
                    format!("[{}] {reason}", repo.name())
                } else {
                    reason
                };
                return Err(Exit::new(text, 2));
            }
        }
    }

    if !drift_outputs.is_empty() {
        drift_outputs.splice(0..0, notice.clone());
        return Err(Exit::new(drift_outputs.join("\n"), 1));
    }

    outputs.splice(0..0, notice);
    Ok(Exit::new(outputs.join("\n"), 0))
}
