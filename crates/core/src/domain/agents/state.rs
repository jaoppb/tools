//! What one run knows: the coordinator and each task. Herdr and GitHub stay the source of truth
//! for what is running and merged; this records what only the run knows.

/// One run of agents in a repository.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    /// The coordinator's pane, where workers report.
    pub coordinator: Option<String>,
    /// The branch the tasks start from.
    pub base: Option<String>,
    /// The pull request merge and review policy.
    pub pr_policy: Option<String>,
    /// The tasks, in the order they were spawned.
    pub tasks: Vec<Task>,
}

impl Run {
    /// The task numbered `id`.
    #[must_use]
    pub fn task(&self, id: u64) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }

    /// The task numbered `id`, to change it.
    pub fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }
}

/// One task (or batch, numbered by its lowest issue) and its agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    /// The task number.
    pub id: u64,
    /// The issues of the batch.
    pub issues: Vec<u64>,
    /// Tasks that must merge first.
    pub blocked_by: Vec<u64>,
    /// The agent's Herdr name.
    pub agent: String,
    /// The agent's Herdr kind.
    pub kind: String,
    /// The pane the agent runs in.
    pub pane: Option<String>,
    /// The Herdr workspace.
    pub workspace: Option<String>,
    /// The worktree directory.
    pub worktree: Option<String>,
    /// The task branch.
    pub branch: String,
    /// The arguments the agent was started with.
    pub start_args: Vec<String>,
    /// The last report the worker sent.
    pub last_report: Option<String>,
    /// The last `[GO]` sent to the worker.
    pub last_go: Option<String>,
    /// The last `[HOLD]` sent to the worker.
    pub last_hold: Option<String>,
    /// A question waiting for an answer.
    pub open_question: Option<String>,
    /// The pull request.
    pub pr_url: Option<String>,
    /// The verified head commit the worker reported.
    pub head_sha: Option<String>,
    /// The scratch directory `cleanup` deletes.
    pub scratch: Option<String>,
    /// The temporary directory `spawn` checked `scratch` against.
    pub scratch_root: Option<String>,
    /// Whether `cleanup` removed its worktree.
    pub cleaned: bool,
}
