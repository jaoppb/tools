//! The ports of `tools agents`.

use std::time::Duration;

use crate::domain::agents::Run;

/// What Herdr says an agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    /// Ready for input, seen.
    Idle,
    /// Running a turn.
    Working,
    /// An approval or question dialog is open.
    Blocked,
    /// Ready for input, not yet seen.
    Done,
    /// Herdr cannot tell.
    Unknown,
}

impl AgentStatus {
    /// Herdr's word for it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Unknown => "unknown",
        }
    }
}

/// One live agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInfo {
    /// Its state.
    pub status: AgentStatus,
    /// The pane it runs in.
    pub pane: String,
}

/// A worktree Herdr created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    /// The workspace opened for it.
    pub workspace: String,
    /// The shell pane in that workspace.
    pub pane: String,
    /// The worktree directory.
    pub path: String,
}

/// How Herdr refuses or fails.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HerdrError {
    /// The `herdr` program is not installed.
    #[error("herdr is not installed or is not on the PATH")]
    Missing,
    /// No agent has that name or pane.
    #[error("{0}")]
    NotFound(String),
    /// The agent has a dialog open; no input was sent.
    #[error("{0}")]
    Blocked(String),
    /// The agent started but is blocked on a startup dialog.
    #[error("{0}")]
    NotReady(String),
    /// The pane's shell is still busy.
    #[error("{0}")]
    PaneBusy(String),
    /// A wait ran out of time, or a sent prompt produced no activity.
    #[error("{0}")]
    Timeout(String),
    /// Any other failure.
    #[error("{0}")]
    Failed(String),
}

/// The Herdr session.
pub trait HerdrPort {
    /// The agent named `target`, or running in the pane `target`.
    ///
    /// # Errors
    ///
    /// Returns [`HerdrError::NotFound`] when there is none.
    fn agent(&self, target: &str) -> Result<AgentInfo, HerdrError>;

    /// Waits until `target` is in one of `until`.
    ///
    /// # Errors
    ///
    /// Returns [`HerdrError::Timeout`] when `timeout` passes first.
    fn wait(
        &self,
        target: &str,
        until: &[AgentStatus],
        timeout: Duration,
    ) -> Result<(), HerdrError>;

    /// Submits `text` to `target` and waits until it is seen working or blocked.
    ///
    /// # Errors
    ///
    /// [`HerdrError::Blocked`] means nothing was sent; [`HerdrError::Timeout`] means it was
    /// sent but no activity was seen.
    fn prompt(&self, target: &str, text: &str) -> Result<(), HerdrError>;

    /// Removes the worktree of `workspace` and closes it, only when it is clean.
    ///
    /// # Errors
    ///
    /// Returns [`HerdrError`]; [`HerdrError::NotFound`] when there is no such workspace.
    fn remove_worktree(&self, workspace: &str) -> Result<(), HerdrError>;

    /// Creates a worktree on the new `branch` from `base`, with a workspace labelled `label`.
    ///
    /// # Errors
    ///
    /// Returns [`HerdrError`] when Herdr cannot create it.
    fn create_worktree(
        &self,
        branch: &str,
        base: &str,
        label: &str,
    ) -> Result<Worktree, HerdrError>;

    /// Starts an agent of `kind` named `name` in `pane`.
    ///
    /// # Errors
    ///
    /// [`HerdrError::NotReady`] means it runs but is blocked on a startup dialog.
    fn start(&self, name: &str, kind: &str, pane: &str, args: &[String]) -> Result<(), HerdrError>;

    /// The text currently on the agent's screen.
    ///
    /// # Errors
    ///
    /// Returns [`HerdrError`] when it cannot be read.
    fn screen(&self, target: &str) -> Result<String, HerdrError>;

    /// Presses Enter once.
    ///
    /// # Errors
    ///
    /// Returns [`HerdrError`] when the key cannot be sent.
    fn press_enter(&self, target: &str) -> Result<(), HerdrError>;
}

/// The state file cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct StateError(pub String);

/// Where the run is recorded.
pub trait StatePort {
    /// The run; `None` when none was recorded.
    ///
    /// # Errors
    ///
    /// Returns [`StateError`] when the file cannot be read or understood.
    fn load(&self) -> Result<Option<Run>, StateError>;

    /// Reads the run (or an empty one), applies `change` and writes it, excluding other writers.
    ///
    /// # Errors
    ///
    /// Returns [`StateError`] when the file cannot be read, locked or written.
    fn update(&self, change: &mut dyn FnMut(&mut Run)) -> Result<(), StateError>;
}

/// The pull request of a branch cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ForgeError(pub String);

/// Whether a pull request is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRequestState {
    /// Open.
    Open,
    /// Merged.
    Merged,
    /// Closed without merging.
    Closed,
}

impl PullRequestState {
    /// The word shown.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Closed => "closed",
        }
    }
}

/// The checks of a pull request, taken together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checks {
    /// There are none.
    None,
    /// Some have not finished and none failed.
    Pending,
    /// All succeeded or were skipped.
    Passed,
    /// At least one failed.
    Failed,
}

impl Checks {
    /// The word shown.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }
}

/// The pull request of a task branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// Its URL.
    pub url: String,
    /// Open, merged or closed.
    pub state: PullRequestState,
    /// The head commit.
    pub head: String,
    /// The checks.
    pub checks: Checks,
    /// Whether it is a draft.
    pub draft: bool,
    /// Whether it can be merged.
    pub mergeable: Mergeable,
    /// Whether a reviewer asked for changes.
    pub changes_requested: bool,
    /// The branch it merges into.
    pub base: String,
    /// The issues of this repository it closes when merged.
    pub closes: Vec<u64>,
}

/// The code host.
pub trait ForgePort {
    /// The newest pull request from `branch`; `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host cannot be asked.
    fn pull_request(&self, branch: &str) -> Result<Option<PullRequest>, ForgeError>;

    /// The head commits of the pull requests from `branch` that were merged into `base`.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host cannot be asked.
    fn merged_heads(&self, branch: &str, base: &str) -> Result<Vec<String>, ForgeError>;

    /// Whether `base` on the host has the commit `sha`; `false` when the host has no such commit.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host cannot be asked.
    fn contained(&self, base: &str, sha: &str) -> Result<bool, ForgeError>;

    /// The method the repository allows: a merge commit, else squash, else rebase.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host cannot be asked.
    fn merge_method(&self) -> Result<MergeMethod, ForgeError>;

    /// Merges the pull request at `url`, only while its head is still `head`, without
    /// administrator rights.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host refuses.
    fn merge(&self, url: &str, method: MergeMethod, head: &str) -> Result<(), ForgeError>;

    /// Whether the issue is still open.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host cannot be asked.
    fn issue_open(&self, issue: u64) -> Result<bool, ForgeError>;

    /// Opens a pull request from `branch` into `base`; returns its URL.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host refuses.
    fn open_pull_request(
        &self,
        base: &str,
        branch: &str,
        title: &str,
        body: &str,
    ) -> Result<String, ForgeError>;

    /// Sets the body, and the title when given, of the pull request of `branch`.
    ///
    /// # Errors
    ///
    /// Returns [`ForgeError`] when the host refuses.
    fn edit_pull_request(
        &self,
        branch: &str,
        title: Option<&str>,
        body: &str,
    ) -> Result<(), ForgeError>;
}

/// Whether the host can merge a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mergeable {
    /// No conflicts.
    Yes,
    /// It conflicts with its base.
    Conflicting,
    /// The host has not worked it out.
    Unknown,
}

/// How a pull request is merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMethod {
    /// A merge commit.
    Merge,
    /// One squashed commit.
    Squash,
    /// Rebased commits.
    Rebase,
}

impl MergeMethod {
    /// `gh pr merge`'s word for it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
            Self::Rebase => "rebase",
        }
    }
}

/// How `git` fails.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct GitPortError(pub String);

/// The local repository, its `origin` remote and its worktrees.
pub trait GitPort {
    /// Fetches `base` from `origin`.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn fetch(&self, base: &str) -> Result<(), GitPortError>;

    /// The commit the local `branch` is at; `None` when there is no such branch.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn branch_tip(&self, branch: &str) -> Result<Option<String>, GitPortError>;

    /// The commit `branch` is at on `origin`; `None` when `origin` has no such branch.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn remote_tip(&self, branch: &str) -> Result<Option<String>, GitPortError>;

    /// Deletes the local `branch`, only while it is at `expected`.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn delete_branch(&self, branch: &str, expected: &str) -> Result<(), GitPortError>;

    /// Deletes `branch` on `origin`, only while it is at `expected`.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn delete_remote_branch(&self, branch: &str, expected: &str) -> Result<(), GitPortError>;

    /// The branch checked out in `worktree`; `None` on a detached `HEAD`.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn checked_out(&self, worktree: &str) -> Result<Option<String>, GitPortError>;

    /// The commit `worktree` is at.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn head(&self, worktree: &str) -> Result<String, GitPortError>;

    /// The changed and untracked files of `worktree`, ignored ones excluded.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn uncommitted(&self, worktree: &str) -> Result<Vec<String>, GitPortError>;

    /// The files `branch` changes since it left `origin/<base>`.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn changed_since_base(&self, base: &str, branch: &str) -> Result<Vec<String>, GitPortError>;

    /// Whether `worktree` has every commit of `origin/<base>`.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git fails.
    fn up_to_date(&self, worktree: &str, base: &str) -> Result<bool, GitPortError>;

    /// Pushes `branch` from `worktree` to `origin`, never forced.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] with what git said when it is rejected.
    fn push(&self, worktree: &str, branch: &str) -> Result<(), GitPortError>;

    /// Removes the worktree at `path`, only when it is clean.
    ///
    /// # Errors
    ///
    /// Returns [`GitPortError`] when git refuses.
    fn remove_worktree(&self, path: &str) -> Result<(), GitPortError>;
}
