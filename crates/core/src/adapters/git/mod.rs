//! Running `git` in a repository for the release flow.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

pub mod worktree;

/// How running `git` can fail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    /// The `git` program is not installed.
    #[error("git is not installed or is not on the PATH")]
    Missing,
    /// `git` ran and failed.
    #[error("{0}")]
    Failed(String),
}

/// Who git records as the author of a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// `user.name`.
    pub name: String,
    /// `user.email`.
    pub email: String,
}

impl Identity {
    /// The `github-actions[bot]` account, which tags in GitHub Actions.
    #[must_use]
    pub fn github_actions() -> Self {
        Self {
            name: "github-actions[bot]".to_owned(),
            email: "41898282+github-actions[bot]@users.noreply.github.com".to_owned(),
        }
    }
}

/// The `git` program run in one repository directory.
#[derive(Debug, Clone)]
pub struct Git {
    program: String,
    directory: PathBuf,
}

impl Git {
    /// `git` run in `directory`.
    #[must_use]
    pub fn new(directory: &Path) -> Self {
        Self {
            program: "git".to_owned(),
            directory: directory.to_path_buf(),
        }
    }

    /// The commit `tag` points at on `remote`, peeled through an annotated tag; `None` when the
    /// remote has no such tag.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git is missing or cannot query the remote.
    pub fn remote_tag_commit(&self, remote: &str, tag: &str) -> Result<Option<String>, GitError> {
        let reference = format!("refs/tags/{tag}");
        let peeled_reference = format!("{reference}^{{}}");
        let listing = self.run(&["ls-remote", "--tags", remote, &reference, &peeled_reference])?;
        Ok(peel(&listing, &reference))
    }

    /// The repository's common `.git` directory, the same from every worktree.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git is missing or the directory is in no repository.
    pub fn common_dir(&self) -> Result<PathBuf, GitError> {
        let printed = self.run(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
        Ok(PathBuf::from(printed.trim()))
    }

    /// The URL of `remote`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git is missing or the repository has no such remote.
    pub fn remote_url(&self, remote: &str) -> Result<String, GitError> {
        Ok(self.run(&["remote", "get-url", remote])?.trim().to_owned())
    }

    /// The text of `file` (relative to the directory git runs in) at `revision`; `None` when
    /// the revision or the file does not exist there.
    ///
    /// # Errors
    ///
    /// Returns [`GitError::Missing`] when git is not installed.
    pub fn show_file(&self, revision: &str, file: &str) -> Result<Option<String>, GitError> {
        if revision.starts_with('-') {
            return Ok(None);
        }
        let object = format!("{revision}:./{file}");
        match self.run(&["show", &object]) {
            Ok(text) => Ok(Some(text)),
            Err(GitError::Failed(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether `revision` names a commit this repository has.
    ///
    /// # Errors
    ///
    /// Returns [`GitError::Missing`] when git is not installed.
    pub fn has_commit(&self, revision: &str) -> Result<bool, GitError> {
        Ok(self.verify_commit(revision)?.is_some())
    }

    /// The commit `revision` resolves to, trying it as given and then as a branch of `remote`
    /// (`refs/remotes/<remote>/<revision>`); `None` when neither resolves.
    ///
    /// # Errors
    ///
    /// Returns [`GitError::Missing`] when git is not installed.
    pub fn resolve_commit(&self, remote: &str, revision: &str) -> Result<Option<String>, GitError> {
        if let Some(commit) = self.verify_commit(revision)? {
            return Ok(Some(commit));
        }
        self.verify_commit(&format!("refs/remotes/{remote}/{revision}"))
    }

    fn verify_commit(&self, revision: &str) -> Result<Option<String>, GitError> {
        if revision.is_empty() || revision.starts_with('-') {
            return Ok(None);
        }
        let object = format!("{revision}^{{commit}}");
        match self.run(&["rev-parse", "--verify", "--quiet", &object]) {
            Ok(commit) => Ok(Some(commit.trim().to_owned())),
            Err(GitError::Failed(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Creates the annotated tag `tag` (its message is the tag) at `commit`, as `tagger` when
    /// given (it overrides `user.*` and `GIT_COMMITTER_*`) and as git's identity otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git is missing or cannot create the tag.
    pub fn create_annotated_tag(
        &self,
        tag: &str,
        commit: &str,
        tagger: Option<&Identity>,
    ) -> Result<(), GitError> {
        let tagger = tagger.map(|tagger| {
            [
                ("GIT_COMMITTER_NAME", tagger.name.as_str()),
                ("GIT_COMMITTER_EMAIL", tagger.email.as_str()),
            ]
        });
        self.run_with(
            &["tag", "-a", tag, "-m", tag, commit],
            tagger.as_ref().map_or(&[][..], |pairs| &pairs[..]),
        )
        .map(drop)
    }

    /// Pushes the tag `tag` to `remote`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError`] when git is missing or the push fails.
    pub fn push_tag(&self, remote: &str, tag: &str) -> Result<(), GitError> {
        let reference = format!("refs/tags/{tag}");
        self.run(&["push", remote, &reference]).map(drop)
    }

    fn run(&self, arguments: &[&str]) -> Result<String, GitError> {
        self.run_with(arguments, &[])
    }

    fn run_with(
        &self,
        arguments: &[&str],
        environment: &[(&str, &str)],
    ) -> Result<String, GitError> {
        let output = Command::new(&self.program)
            .args(arguments)
            .envs(environment.iter().copied())
            .current_dir(&self.directory)
            .output()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => GitError::Missing,
                _ => GitError::Failed(format!("failed to run git: {error}")),
            })?;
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

/// The commit of `reference` in an `ls-remote` listing: an annotated tag lists its peeled commit
/// as `<reference>^{}`, a lightweight one only itself.
fn peel(listing: &str, reference: &str) -> Option<String> {
    let peeled_reference = format!("{reference}^{{}}");
    let mut direct = None;
    let mut peeled = None;
    for line in listing.lines() {
        let mut fields = line.split('\t');
        let (Some(commit), Some(name)) = (fields.next(), fields.next()) else {
            continue;
        };
        if name == peeled_reference {
            peeled = Some(commit.to_owned());
        } else if name == reference {
            direct = Some(commit.to_owned());
        }
    }
    peeled.or(direct)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_annotated_tag_resolves_to_its_peeled_commit() {
        let listing = "aaa\trefs/tags/v1.0.0\nbbb\trefs/tags/v1.0.0^{}\n";
        assert_eq!(peel(listing, "refs/tags/v1.0.0"), Some("bbb".into()));
    }

    #[test]
    fn a_lightweight_tag_resolves_to_itself() {
        let listing = "ccc\trefs/tags/v1.0.0\n";
        assert_eq!(peel(listing, "refs/tags/v1.0.0"), Some("ccc".into()));
    }

    #[test]
    fn a_missing_tag_resolves_to_nothing() {
        assert_eq!(peel("", "refs/tags/v1.0.0"), None);
        assert_eq!(peel("ddd\trefs/tags/v1.0.00\n", "refs/tags/v1.0.0"), None);
    }
}
