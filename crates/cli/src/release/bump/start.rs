//! Where a bump starts: the commit it branches from and the state to put back on a failure.
//!
//! Three starting points are accepted, each at `origin/<base>` with a clean tree: the base branch
//! itself, the bump branch (a worktree made for the bump issue, with no commits of its own) and a
//! detached `HEAD`. Linked worktrees cannot all hold the base branch, so the bump must not need
//! it. Anything else is refused.

use tools_core::adapters::git::GitError;
use tools_core::adapters::git::worktree::Worktree;

use super::quote;
use crate::release::REMOTE;

/// The kind of starting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The base branch is checked out.
    Base,
    /// The bump branch is checked out, with no commits of its own.
    Branch,
    /// `HEAD` is detached.
    Detached,
}

/// A checked starting point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    kind: Kind,
    base: String,
    branch: String,
    sha: String,
}

fn git(error: GitError) -> String {
    error.to_string()
}

impl Start {
    /// Which starting point the checkout is, before anything is fetched; refuses any other branch.
    ///
    /// # Errors
    ///
    /// Returns the message when git fails or the checkout is on another branch.
    pub fn kind(tree: &Worktree, base: &str, branch: &str) -> Result<Kind, String> {
        Ok(match tree.current_branch().map_err(git)?.as_deref() {
            Some(current) if current == base => Kind::Base,
            Some(current) if current == branch => Kind::Branch,
            None => Kind::Detached,
            Some(current) => {
                return Err(format!(
                    "a version bump starts from the '{base}' branch, the bump branch '{branch}' or a detached HEAD at {REMOTE}/{base} (currently on '{current}'); check one out or pass --base <branch>"
                ));
            }
        })
    }

    /// Checks that `HEAD` is at `origin/<base>` (fetched by the caller) and that the bump branch
    /// does not collide: a local one may only be the checkout itself, and one on the remote only
    /// when it is at the starting commit.
    ///
    /// # Errors
    ///
    /// Returns the message when `HEAD` is elsewhere, or the branch exists where it must not.
    pub fn check(tree: &Worktree, kind: Kind, base: &str, branch: &str) -> Result<Self, String> {
        let head = tree.resolve("HEAD").map_err(git)?;
        let upstream = tree
            .resolve(&format!("refs/remotes/{REMOTE}/{base}"))
            .map_err(git)?;
        let Some(sha) = head.filter(|head| Some(head) == upstream.as_ref()) else {
            return Err(match kind {
                Kind::Base => format!(
                    "local '{base}' is not at {REMOTE}/{base}: update it first (git pull --ff-only)"
                ),
                Kind::Branch => format!(
                    "'{branch}' is not at {REMOTE}/{base}: it has commits of its own or is behind; rebase or reset it onto {REMOTE}/{base} first"
                ),
                Kind::Detached => format!(
                    "the detached HEAD is not at {REMOTE}/{base}: check out {REMOTE}/{base} (git switch --detach {REMOTE}/{base})"
                ),
            });
        };
        if kind != Kind::Branch
            && tree
                .resolve(&format!("refs/heads/{branch}"))
                .map_err(git)?
                .is_some()
        {
            return Err(format!("branch '{branch}' already exists locally"));
        }
        match tree.remote_branch(REMOTE, branch).map_err(git)? {
            Some(remote) if kind != Kind::Branch || remote != sha => {
                Err(format!("branch '{branch}' already exists on {REMOTE}"))
            }
            _ => Ok(Self {
                kind,
                base: base.to_owned(),
                branch: branch.to_owned(),
                sha,
            }),
        }
    }

    /// Whether the bump creates its branch (it is not already checked out).
    #[must_use]
    pub fn creates_branch(&self) -> bool {
        self.kind != Kind::Branch
    }

    /// A line for the dry run.
    #[must_use]
    pub fn describe(&self) -> String {
        let short = &self.sha[..self.sha.len().min(12)];
        match self.kind {
            Kind::Base => format!("Start:   '{}' at {short}", self.base),
            Kind::Branch => format!("Start:   the bump branch '{}' at {short}", self.branch),
            Kind::Detached => format!("Start:   a detached HEAD at {short}"),
        }
    }

    /// Puts the working tree back on the starting point as it was: discards changes to tracked
    /// files, then returns to the base branch, resets the bump branch or detaches again, and
    /// deletes the branch the bump created. Untracked files are left alone.
    pub fn roll_back(&self, tree: &Worktree) {
        tree.discard_changes();
        match self.kind {
            Kind::Base => tree.leave_and_delete(&self.branch, &self.base, false),
            Kind::Branch => tree.reset_hard(&self.sha),
            Kind::Detached => tree.leave_and_delete(&self.branch, &self.sha, true),
        }
    }

    /// Where `roll_back` leaves the tree, for the message.
    #[must_use]
    pub fn back_on(&self) -> String {
        match self.kind {
            Kind::Base => format!("'{}'", self.base),
            Kind::Branch => format!("'{}' at its starting commit", self.branch),
            Kind::Detached => "the detached HEAD it started on".to_owned(),
        }
    }

    /// The shell command that discards a pushed-or-kept bump commit locally.
    #[must_use]
    pub fn discard(&self) -> String {
        let (base, branch, sha) = (quote(&self.base), quote(&self.branch), quote(&self.sha));
        match self.kind {
            Kind::Base => format!("git switch {base} && git branch -D {branch}"),
            Kind::Branch => format!("git reset --hard {sha}"),
            Kind::Detached => format!("git switch --detach {sha} && git branch -D {branch}"),
        }
    }
}
