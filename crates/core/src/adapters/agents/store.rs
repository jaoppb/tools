//! The state file (`agents-state/v1`): read, locked, and replaced atomically. Coordinator and
//! workers write it from their own worktrees.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::application::agents::{StateError, StatePort};
use crate::domain::agents::{Run, Task};

/// The schema written.
pub const SCHEMA: &str = "agents-state/v1";

/// How long to wait for another writer.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// The age at which a lock is taken to be left by a writer that died.
const LOCK_STALE: Duration = Duration::from_secs(60);

/// A state file at a path.
#[derive(Debug, Clone)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    /// The file at `path`.
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn error(&self, what: impl std::fmt::Display) -> StateError {
        StateError(format!("state file {}: {what}", self.path.display()))
    }

    fn beside(&self, suffix: &str) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(suffix);
        PathBuf::from(name)
    }

    fn lock(&self) -> Result<Lock, StateError> {
        let path = self.beside(".lock");
        let started = Instant::now();
        loop {
            match fs::File::create_new(&path) {
                Ok(_) => return Ok(Lock(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|data| data.modified())
                        .ok()
                        .and_then(|at| at.elapsed().ok())
                        .is_some_and(|age| age > LOCK_STALE);
                    if stale {
                        match fs::remove_file(&path) {
                            Err(error) if error.kind() != ErrorKind::NotFound => {
                                return Err(self.error(error));
                            }
                            _ => {}
                        }
                    } else if started.elapsed() > LOCK_WAIT {
                        return Err(
                            self.error(format_args!("another writer holds {}", path.display()))
                        );
                    } else {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
                Err(error) => return Err(self.error(error)),
            }
        }
    }
}

struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        // A lock that cannot be removed goes stale and is taken over.
        let _removed = fs::remove_file(&self.0).ok();
    }
}

impl StatePort for StateFile {
    fn load(&self) -> Result<Option<Run>, StateError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(self.error(error)),
        };
        let wire: Wire = serde_json::from_str(&text).map_err(|error| self.error(error))?;
        if wire.schema != SCHEMA {
            return Err(self.error(format_args!("schema {} is not {SCHEMA}", wire.schema)));
        }
        Ok(Some(wire.into()))
    }

    fn update(&self, change: &mut dyn FnMut(&mut Run)) -> Result<(), StateError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| self.error(error))?;
        }
        let _lock = self.lock()?;
        let mut run = self.load()?.unwrap_or_default();
        change(&mut run);
        let mut text =
            serde_json::to_string_pretty(&Wire::from(run)).map_err(|error| self.error(error))?;
        text.push('\n');
        let temporary = self.beside(&format!(".tmp-{}", std::process::id()));
        fs::write(&temporary, text).map_err(|error| self.error(error))?;
        fs::rename(&temporary, &self.path).map_err(|error| self.error(error))
    }
}

#[derive(Serialize, Deserialize)]
struct Wire {
    schema: String,
    coordinator: Option<String>,
    base: Option<String>,
    pr_policy: Option<String>,
    tasks: Vec<WireTask>,
}

#[derive(Serialize, Deserialize)]
struct WireTask {
    id: u64,
    issues: Vec<u64>,
    blocked_by: Vec<u64>,
    agent: String,
    kind: String,
    pane: Option<String>,
    workspace: Option<String>,
    worktree: Option<String>,
    branch: String,
    start_args: Vec<String>,
    last_report: Option<String>,
    last_go: Option<String>,
    last_hold: Option<String>,
    open_question: Option<String>,
    pr_url: Option<String>,
    head_sha: Option<String>,
    #[serde(default)]
    scratch: Option<String>,
    #[serde(default)]
    scratch_root: Option<String>,
    #[serde(default)]
    cleaned: bool,
}

impl From<Wire> for Run {
    fn from(wire: Wire) -> Self {
        Self {
            coordinator: wire.coordinator,
            base: wire.base,
            pr_policy: wire.pr_policy,
            tasks: wire.tasks.into_iter().map(Task::from).collect(),
        }
    }
}

impl From<Run> for Wire {
    fn from(run: Run) -> Self {
        Self {
            schema: SCHEMA.to_owned(),
            coordinator: run.coordinator,
            base: run.base,
            pr_policy: run.pr_policy,
            tasks: run.tasks.into_iter().map(WireTask::from).collect(),
        }
    }
}

impl From<WireTask> for Task {
    fn from(wire: WireTask) -> Self {
        Self {
            id: wire.id,
            issues: wire.issues,
            blocked_by: wire.blocked_by,
            agent: wire.agent,
            kind: wire.kind,
            pane: wire.pane,
            workspace: wire.workspace,
            worktree: wire.worktree,
            branch: wire.branch,
            start_args: wire.start_args,
            last_report: wire.last_report,
            last_go: wire.last_go,
            last_hold: wire.last_hold,
            open_question: wire.open_question,
            pr_url: wire.pr_url,
            head_sha: wire.head_sha,
            scratch: wire.scratch,
            scratch_root: wire.scratch_root,
            cleaned: wire.cleaned,
        }
    }
}

impl From<Task> for WireTask {
    fn from(task: Task) -> Self {
        Self {
            id: task.id,
            issues: task.issues,
            blocked_by: task.blocked_by,
            agent: task.agent,
            kind: task.kind,
            pane: task.pane,
            workspace: task.workspace,
            worktree: task.worktree,
            branch: task.branch,
            start_args: task.start_args,
            last_report: task.last_report,
            last_go: task.last_go,
            last_hold: task.last_hold,
            open_question: task.open_question,
            pr_url: task.pr_url,
            head_sha: task.head_sha,
            scratch: task.scratch,
            scratch_root: task.scratch_root,
            cleaned: task.cleaned,
        }
    }
}
