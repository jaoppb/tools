//! `git` behind [`GitPort`]: the repository of the current directory and its worktrees.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::application::agents::{GitPort, GitPortError};

/// `git`, run in a repository; `origin` is its remote.
#[derive(Debug, Clone)]
pub struct GitRepository {
    directory: PathBuf,
}

impl GitRepository {
    /// The repository that `directory` is in.
    #[must_use]
    pub fn new(directory: &Path) -> Self {
        Self {
            directory: directory.to_path_buf(),
        }
    }

    fn here(&self, arguments: &[&str]) -> Result<String, GitPortError> {
        run(&self.directory, arguments)
    }
}

/// What git reads before the current directory to find a repository. Git sets them
/// for its hooks, where they would name another repository than `directory`'s.
const LOCATION: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

fn output(directory: &Path, arguments: &[&str]) -> Result<Output, GitPortError> {
    let mut git = Command::new("git");
    for variable in LOCATION {
        git.env_remove(variable);
    }
    git.args(arguments)
        .current_dir(directory)
        .output()
        .map_err(|error| GitPortError(format!("failed to run git: {error}")))
}

fn run(directory: &Path, arguments: &[&str]) -> Result<String, GitPortError> {
    let done = output(directory, arguments)?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
    }
    Err(said(arguments, &done))
}

fn said(arguments: &[&str], done: &Output) -> GitPortError {
    GitPortError(format!(
        "git {} failed: {}",
        arguments.first().copied().unwrap_or_default(),
        String::from_utf8_lossy(&done.stderr).trim()
    ))
}

/// The NUL-separated names of `listing`.
fn names(listing: &str) -> impl Iterator<Item = &str> {
    listing.split('\0').filter(|name| !name.is_empty())
}

impl GitPort for GitRepository {
    fn fetch(&self, base: &str) -> Result<(), GitPortError> {
        self.here(&["fetch", "--quiet", "origin", base]).map(drop)
    }

    fn branch_tip(&self, branch: &str) -> Result<Option<String>, GitPortError> {
        let reference = format!("refs/heads/{branch}");
        let done = output(
            &self.directory,
            &["rev-parse", "--verify", "--quiet", &reference],
        )?;
        Ok(done
            .status
            .success()
            .then(|| String::from_utf8_lossy(&done.stdout).trim().to_owned()))
    }

    fn remote_tip(&self, branch: &str) -> Result<Option<String>, GitPortError> {
        let reference = format!("refs/heads/{branch}");
        let listing = self.here(&["ls-remote", "--heads", "origin", &reference])?;
        Ok(listing.lines().find_map(|line| {
            let (sha, name) = line.split_once('\t')?;
            (name == reference).then(|| sha.to_owned())
        }))
    }

    fn delete_branch(&self, branch: &str, expected: &str) -> Result<(), GitPortError> {
        if self.branch_tip(branch)?.as_deref() != Some(expected) {
            return Err(GitPortError(format!("{branch} moved; it was not deleted")));
        }
        // `branch -D` refuses a branch that a worktree has checked out.
        self.here(&["branch", "--quiet", "-D", branch]).map(drop)
    }

    fn delete_remote_branch(&self, branch: &str, expected: &str) -> Result<(), GitPortError> {
        let lease = format!("--force-with-lease=refs/heads/{branch}:{expected}");
        let delete = format!(":refs/heads/{branch}");
        self.here(&["push", "--quiet", &lease, "origin", &delete])
            .map(drop)
    }

    fn checked_out(&self, worktree: &str) -> Result<Option<String>, GitPortError> {
        let branch = run(Path::new(worktree), &["branch", "--show-current"])?;
        let branch = branch.trim();
        Ok((!branch.is_empty()).then(|| branch.to_owned()))
    }

    fn head(&self, worktree: &str) -> Result<String, GitPortError> {
        let head = run(Path::new(worktree), &["rev-parse", "HEAD"])?;
        Ok(head.trim().to_owned())
    }

    fn uncommitted(&self, worktree: &str) -> Result<Vec<String>, GitPortError> {
        let listing = run(
            Path::new(worktree),
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--no-renames",
            ],
        )?;
        Ok(names(&listing)
            .filter_map(|entry| entry.get(3..).map(str::to_owned))
            .collect())
    }

    fn changed_since_base(&self, base: &str, branch: &str) -> Result<Vec<String>, GitPortError> {
        let range = format!("origin/{base}...refs/heads/{branch}");
        let listing = self.here(&["diff", "--name-only", "--no-renames", "-z", &range])?;
        Ok(names(&listing).map(str::to_owned).collect())
    }

    fn up_to_date(&self, worktree: &str, base: &str) -> Result<bool, GitPortError> {
        let base = format!("origin/{base}");
        let arguments = ["merge-base", "--is-ancestor", &base, "HEAD"];
        let done = output(Path::new(worktree), &arguments)?;
        match done.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(said(&arguments, &done)),
        }
    }

    fn push(&self, worktree: &str, branch: &str) -> Result<(), GitPortError> {
        run(Path::new(worktree), &["push", "-u", "origin", branch]).map(drop)
    }

    fn remove_worktree(&self, path: &str) -> Result<(), GitPortError> {
        self.here(&["worktree", "remove", path]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn git(directory: &Path, arguments: &[&str]) -> String {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c"];
        let mut all = identity.to_vec();
        all.push("commit.gpgsign=false");
        all.extend_from_slice(arguments);
        run(directory, &all).expect("git")
    }

    /// A clone of a bare origin with `main` pushed and `feat/7` in its own worktree.
    fn repository() -> (PathBuf, PathBuf, String) {
        let root = std::env::temp_dir().join(format!("tools-agents-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (origin, clone, tree) = (root.join("origin"), root.join("clone"), root.join("tree"));
        std::fs::create_dir_all(&origin).expect("dir");
        git(&origin, &["init", "--quiet", "--bare", "-b", "main"]);
        let url = origin.display().to_string();
        git(&root, &["clone", "--quiet", &url, "clone"]);
        git(&clone, &["checkout", "--quiet", "-b", "main"]);
        std::fs::write(clone.join("a"), "a").expect("file");
        git(&clone, &["add", "a"]);
        git(&clone, &["commit", "--quiet", "-m", "a"]);
        git(&clone, &["push", "--quiet", "origin", "main"]);
        let path = tree.display().to_string();
        git(
            &clone,
            &["worktree", "add", "--quiet", "-b", "feat/7", &path],
        );
        std::fs::write(tree.join("b"), "b").expect("file");
        git(&tree, &["add", "b"]);
        git(&tree, &["commit", "--quiet", "-m", "b"]);
        (clone, tree, path)
    }

    #[test]
    fn a_worktree_and_its_branches_are_read_pushed_and_removed() {
        let (clone, tree, path) = repository();
        let repository = GitRepository::new(&clone);
        let head = repository.head(&path).expect("head");
        assert_eq!(
            repository.checked_out(&path).expect("branch").as_deref(),
            Some("feat/7")
        );
        assert_eq!(repository.remote_tip("feat/7").expect("tip"), None);
        repository.push(&path, "feat/7").expect("pushed");
        assert_eq!(
            repository.remote_tip("feat/7").expect("tip"),
            Some(head.clone())
        );
        assert_eq!(
            repository.branch_tip("feat/7").expect("tip"),
            Some(head.clone())
        );
        assert_eq!(
            repository
                .changed_since_base("main", "feat/7")
                .expect("diff"),
            ["b"]
        );
        assert!(repository.up_to_date(&path, "main").expect("ancestry"));

        std::fs::write(tree.join("new file"), "").expect("file");
        assert_eq!(repository.uncommitted(&path).expect("status"), ["new file"]);
        assert!(repository.remove_worktree(&path).is_err(), "it is dirty");
        std::fs::remove_file(tree.join("new file")).expect("removed");

        let other = "0".repeat(40);
        assert!(repository.delete_remote_branch("feat/7", &other).is_err());
        repository.remove_worktree(&path).expect("removed");
        assert!(repository.delete_branch("feat/7", &other).is_err());
        repository.delete_branch("feat/7", &head).expect("deleted");
        repository
            .delete_remote_branch("feat/7", &head)
            .expect("deleted");
        assert_eq!(repository.branch_tip("feat/7").expect("tip"), None);
        assert_eq!(repository.remote_tip("feat/7").expect("tip"), None);
        let root = clone.parent().expect("root");
        std::fs::remove_dir_all(root).expect("cleaned");
    }
}
