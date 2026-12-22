//! The local repository operations of `tools release bump`: branch and tree state, fetching,
//! committing on a branch, rolling back and pushing.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::GitError;

/// `git` run in one working tree.
#[derive(Debug, Clone)]
pub struct Worktree {
    directory: PathBuf,
}

/// A command's result when its failure output must be shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// Whether the command succeeded.
    pub success: bool,
    /// What it wrote on standard error.
    pub stderr: String,
}

impl Worktree {
    /// `git` run in `directory`.
    #[must_use]
    pub fn new(directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
        }
    }

    /// The checked-out branch, `None` on a detached `HEAD`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn current_branch(&self) -> Result<Option<String>, GitError> {
        let branch = self.run(&["branch", "--show-current"])?;
        let branch = branch.trim();
        Ok((!branch.is_empty()).then(|| branch.to_owned()))
    }

    /// The path of `directory` inside the repository, ending in `/` (empty at the top level).
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails, for example outside a repository.
    pub fn prefix(&self) -> Result<String, GitError> {
        Ok(self.run(&["rev-parse", "--show-prefix"])?.trim().to_owned())
    }

    /// The paths, relative to the repository top level, that differ from `HEAD` or are untracked
    /// (ignored files excluded); a rename lists both paths.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn changed_paths(&self) -> Result<Vec<String>, GitError> {
        let listing = self.run(&["status", "--porcelain=v1", "-z", "--untracked-files=all"])?;
        let mut paths = Vec::new();
        let mut entries = listing.split('\0').filter(|entry| !entry.is_empty());
        while let Some(entry) = entries.next() {
            let (status, path) = entry.split_at(entry.len().min(3));
            paths.push(path.to_owned());
            if status.starts_with('R') || status.starts_with('C') {
                paths.extend(entries.next().map(str::to_owned));
            }
        }
        Ok(paths)
    }

    /// Whether `path` (relative to the repository top level) is tracked.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn is_tracked(&self, path: &str) -> Result<bool, GitError> {
        let top = self.run(&["rev-parse", "--show-toplevel"])?;
        let output = self.output_in(
            Path::new(top.trim()),
            &["ls-files", "--error-unmatch", "--", path],
        )?;
        Ok(output.status.success())
    }

    /// Fetches `branch` and every tag from `remote`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when the fetch fails.
    pub fn fetch(&self, remote: &str, branch: &str) -> Result<(), GitError> {
        self.run(&["fetch", "--quiet", "--tags", remote, branch])
            .map(drop)
    }

    /// The commit `revision` names, `None` when it names none.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git cannot run.
    pub fn resolve(&self, revision: &str) -> Result<Option<String>, GitError> {
        let output = self.output(&["rev-parse", "--verify", "--quiet", revision])?;
        Ok(output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned()))
    }

    /// The text of the file `path` (relative to this directory) at `revision`, `None` when
    /// that revision has no such file.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git cannot run.
    pub fn show(&self, revision: &str, path: &str) -> Result<Option<String>, GitError> {
        let spec = format!("{revision}:./{path}");
        let output = self.output(&["show", &spec])?;
        Ok(output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned()))
    }

    /// The commit the branch `branch` of `remote` is at, `None` when `remote` has no such branch.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when the remote cannot be queried.
    pub fn remote_branch(&self, remote: &str, branch: &str) -> Result<Option<String>, GitError> {
        let reference = format!("refs/heads/{branch}");
        let listing = self.run(&["ls-remote", "--heads", remote, &reference])?;
        Ok(listing.lines().find_map(|line| {
            let (sha, name) = line.split_once('\t')?;
            (name == reference).then(|| sha.to_owned())
        }))
    }

    /// Creates `branch` at `HEAD` and switches to it, keeping the working tree.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn create_branch(&self, branch: &str) -> Result<(), GitError> {
        self.run(&["switch", "--quiet", "-c", branch]).map(drop)
    }

    /// Switches to the existing `branch`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn switch(&self, branch: &str) -> Result<(), GitError> {
        self.run(&["switch", "--quiet", branch]).map(drop)
    }

    /// Stages `paths` (relative to `directory`) and commits them with `title` and `body`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn commit(&self, paths: &[String], title: &str, body: &str) -> Result<(), GitError> {
        let mut add = vec!["add", "--"];
        add.extend(paths.iter().map(String::as_str));
        self.run(&add)?;
        self.run(&["commit", "--quiet", "-m", title, "-m", body])
            .map(drop)
    }

    /// Switches to `commit` with a detached `HEAD`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git fails.
    pub fn detach(&self, commit: &str) -> Result<(), GitError> {
        self.run(&["switch", "--quiet", "--detach", commit])
            .map(drop)
    }

    /// Discards staged and unstaged changes to tracked files; untracked files are left alone.
    /// Failures are ignored: a roll back attempts every step.
    pub fn discard_changes(&self) {
        let _ = self.output(&["restore", "--staged", "--worktree", "--", ":/"]);
    }

    /// Moves the checked-out branch and the working tree to `commit`, ignoring a failure.
    pub fn reset_hard(&self, commit: &str) {
        let _ = self.output(&["reset", "--quiet", "--hard", commit]);
    }

    /// Switches to `target` (a branch, or a commit when `detach`) and deletes `branch`, each
    /// step attempted even when an earlier one fails, but only when `branch` is checked out.
    pub fn leave_and_delete(&self, branch: &str, target: &str, detach: bool) {
        if self.current_branch().ok().flatten().as_deref() == Some(branch) {
            let _ = if detach {
                self.output(&["switch", "--quiet", "--detach", target])
            } else {
                self.output(&["switch", "--quiet", target])
            };
            let _ = self.output(&["branch", "--quiet", "-D", branch]);
        }
    }

    /// Pushes `branch` to `remote` and sets its upstream, skipping the `pre-push` hook when
    /// `no_verify`. Its failure is returned with what git said, not as an error.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git cannot run at all.
    pub fn push(&self, remote: &str, branch: &str, no_verify: bool) -> Result<Attempt, GitError> {
        let mut arguments = vec!["push"];
        if no_verify {
            arguments.push("--no-verify");
        }
        arguments.extend(["-u", remote, branch]);
        let output = self.output(&arguments)?;
        Ok(Attempt {
            success: output.status.success(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }

    fn output(&self, arguments: &[&str]) -> Result<Output, GitError> {
        self.output_in(&self.directory, arguments)
    }

    fn output_in(&self, directory: &Path, arguments: &[&str]) -> Result<Output, GitError> {
        Command::new("git")
            .args(arguments)
            .current_dir(directory)
            .output()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => GitError::Missing,
                _ => GitError::Failed(format!("failed to run git: {error}")),
            })
    }

    fn run(&self, arguments: &[&str]) -> Result<String, GitError> {
        let output = self.output(arguments)?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(GitError::Failed(format!(
                "git {} failed: {}",
                arguments.first().copied().unwrap_or_default(),
                String::from_utf8_lossy(&output.stderr).trim()
            )))
        }
    }
}
