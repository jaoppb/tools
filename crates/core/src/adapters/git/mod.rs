//! Running `git` in a repository for the release flow.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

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

    fn run(&self, arguments: &[&str]) -> Result<String, GitError> {
        let output = Command::new(&self.program)
            .args(arguments)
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
