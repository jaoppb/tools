//! The scripted Herdr, code host and repository the `tools agents` tests share, with the real
//! state file.

#![allow(dead_code)] // Each test binary uses its own part.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

use tools::agents::{Ports, run_with};
use tools::cli::{Invocation, parse as parse_command_line};
use tools_core::adapters::agents::StateFile;
use tools_core::application::agents::{
    AgentInfo, AgentStatus, Checks, ForgeError, ForgePort, GitPort, GitPortError, HerdrError,
    HerdrPort, MergeMethod, Mergeable, PullRequest, PullRequestState, StatePort, Worktree,
};
use tools_core::domain::agents::{Run, Task};

pub const WORKTREE: &str = "/work/feat-7";
/// The head of task 7's branch.
pub const HEAD: &str = "abc1234def";

/// A Herdr that answers from a script and writes down what it was asked to type.
#[derive(Default)]
pub struct FakeHerdr {
    /// The states `agent` reports, in turn; the last one repeats. Empty means no agent.
    pub states: RefCell<VecDeque<AgentStatus>>,
    /// Whether `start` finds a startup dialog.
    pub start_blocked: bool,
    pub screen: String,
    /// Whether every wait times out.
    pub never_ready: bool,
    pub prompts: RefCell<Vec<(String, String)>>,
    pub waits: RefCell<Vec<Duration>>,
    pub enters: RefCell<u32>,
    /// Whether the workspace of a worktree to remove is gone.
    pub workspace_gone: bool,
    pub removed: RefCell<Vec<String>>,
}

impl FakeHerdr {
    pub fn in_states(states: &[AgentStatus]) -> Self {
        Self {
            states: RefCell::new(states.iter().copied().collect()),
            ..Self::default()
        }
    }

    pub fn typed_nothing(&self) -> bool {
        self.prompts.borrow().is_empty() && *self.enters.borrow() == 0
    }
}

impl HerdrPort for FakeHerdr {
    fn agent(&self, target: &str) -> Result<AgentInfo, HerdrError> {
        let mut states = self.states.borrow_mut();
        let status = if states.len() > 1 {
            states.pop_front()
        } else {
            states.front().copied()
        };
        status
            .map(|status| AgentInfo {
                status,
                pane: "w9:p1".to_owned(),
            })
            .ok_or_else(|| HerdrError::NotFound(format!("no agent {target}")))
    }

    fn wait(
        &self,
        _target: &str,
        until: &[AgentStatus],
        timeout: Duration,
    ) -> Result<(), HerdrError> {
        self.waits.borrow_mut().push(timeout);
        let now = self.states.borrow().front().copied();
        if now.is_some_and(|now| until.contains(&now)) && !self.never_ready {
            return Ok(());
        }
        Err(HerdrError::Timeout("timed out".to_owned()))
    }

    fn prompt(&self, target: &str, text: &str) -> Result<(), HerdrError> {
        self.prompts
            .borrow_mut()
            .push((target.to_owned(), text.to_owned()));
        Ok(())
    }

    fn remove_worktree(&self, workspace: &str) -> Result<(), HerdrError> {
        if self.workspace_gone {
            return Err(HerdrError::NotFound(format!("no workspace {workspace}")));
        }
        self.removed.borrow_mut().push(workspace.to_owned());
        Ok(())
    }

    fn create_worktree(
        &self,
        _branch: &str,
        _base: &str,
        _label: &str,
    ) -> Result<Worktree, HerdrError> {
        Ok(Worktree {
            workspace: "w9".to_owned(),
            pane: "w9:p1".to_owned(),
            path: WORKTREE.to_owned(),
        })
    }

    fn start(
        &self,
        _name: &str,
        _kind: &str,
        _pane: &str,
        _args: &[String],
    ) -> Result<(), HerdrError> {
        if self.start_blocked {
            return Err(HerdrError::NotReady("blocked at startup".to_owned()));
        }
        Ok(())
    }

    fn screen(&self, _target: &str) -> Result<String, HerdrError> {
        Ok(self.screen.clone())
    }

    fn press_enter(&self, _target: &str) -> Result<(), HerdrError> {
        *self.enters.borrow_mut() += 1;
        Ok(())
    }
}

pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tools-agents-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// A state file recording task 7 of a run coordinated from `w1:p1`.
pub fn recorded(name: &str) -> StateFile {
    let path = scratch(name).join("state.json");
    let _ = std::fs::remove_file(&path);
    let store = StateFile::new(path);
    store
        .update(&mut |run: &mut Run| {
            run.coordinator = Some("w1:p1".to_owned());
            run.tasks = vec![Task {
                id: 7,
                issues: vec![7],
                agent: "w7".to_owned(),
                pane: Some("w9:p1".to_owned()),
                branch: "feat/7".to_owned(),
                ..Task::default()
            }];
        })
        .expect("state written");
    store
}

/// Runs `tools agents <words>` in a repository that has nothing to say.
pub fn agents(
    words: &[&str],
    herdr: &FakeHerdr,
    store: &StateFile,
    forge: &FakeForge,
) -> (String, u8, String) {
    let git = FakeGit::default();
    let temp = std::env::temp_dir();
    run_in(words, herdr, store, forge, &git, temp.clone(), temp)
}

/// Runs `tools agents <words>` from `cwd`; the text, the exit code and the JSON output.
pub fn run_in(
    words: &[&str],
    herdr: &FakeHerdr,
    store: &StateFile,
    forge: &FakeForge,
    git: &FakeGit,
    cwd: PathBuf,
    temp: PathBuf,
) -> (String, u8, String) {
    let line = ["tools", "agents"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    let arguments = match parse_command_line(line) {
        Ok(Invocation::Agents(arguments)) => arguments,
        other => panic!("not an agents command line: {other:?}"),
    };
    let ports = Ports {
        herdr,
        store,
        forge,
        git,
        pane: Some("w1:p1".to_owned()),
        state_path: store.path().to_path_buf(),
        shell_pause: Duration::ZERO,
        poll: Duration::ZERO,
        cwd,
        temp,
    };
    let mut out = Vec::new();
    let exit = run_with(&arguments, &ports, &mut out).unwrap_or_else(|exit| exit);
    let out = String::from_utf8(out).expect("utf-8");
    (exit.text.clone(), exit.code, out)
}

pub fn task(store: &StateFile) -> Task {
    let run = store.load().expect("readable").expect("a run");
    run.task(7).expect("task 7").clone()
}

/// An open pull request of task 7 that nothing speaks against.
pub fn pull_request() -> PullRequest {
    PullRequest {
        url: "https://x/pull/1".to_owned(),
        state: PullRequestState::Open,
        head: HEAD.to_owned(),
        checks: Checks::Passed,
        draft: false,
        mergeable: Mergeable::Yes,
        changes_requested: false,
        base: "main".to_owned(),
        closes: vec![7],
    }
}

/// A code host with at most one pull request.
#[derive(Default)]
pub struct FakeForge {
    pub pull_request: RefCell<Option<PullRequest>>,
    /// Answers given, in turn, before `pull_request`.
    pub earlier: RefCell<VecDeque<PullRequest>>,
    /// Heads of the pull requests merged into the base.
    pub merged_heads: Vec<String>,
    /// Commits the base contains.
    pub contained: Vec<String>,
    /// Whether a merge is only queued.
    pub queues: bool,
    /// Issues a merge leaves open.
    pub left_open: Vec<u64>,
    pub merges: RefCell<Vec<(String, MergeMethod, String)>>,
    /// The bodies of the pull requests opened or edited.
    pub written: RefCell<Vec<String>>,
}

impl FakeForge {
    pub fn with(found: PullRequest) -> Self {
        Self {
            pull_request: RefCell::new(Some(found)),
            ..Self::default()
        }
    }
}

impl ForgePort for FakeForge {
    fn pull_request(&self, _branch: &str) -> Result<Option<PullRequest>, ForgeError> {
        let earlier = self.earlier.borrow_mut().pop_front();
        Ok(earlier.or_else(|| self.pull_request.borrow().clone()))
    }

    fn merged_heads(&self, _branch: &str, _base: &str) -> Result<Vec<String>, ForgeError> {
        Ok(self.merged_heads.clone())
    }

    fn contained(&self, _base: &str, sha: &str) -> Result<bool, ForgeError> {
        Ok(self.contained.iter().any(|known| known == sha))
    }

    fn merge_method(&self) -> Result<MergeMethod, ForgeError> {
        Ok(MergeMethod::Squash)
    }

    fn merge(&self, url: &str, method: MergeMethod, head: &str) -> Result<(), ForgeError> {
        self.merges
            .borrow_mut()
            .push((url.to_owned(), method, head.to_owned()));
        if let Some(found) = self.pull_request.borrow_mut().as_mut()
            && !self.queues
        {
            found.state = PullRequestState::Merged;
        }
        Ok(())
    }

    fn issue_open(&self, issue: u64) -> Result<bool, ForgeError> {
        Ok(self.left_open.contains(&issue))
    }

    fn open_pull_request(
        &self,
        _base: &str,
        _branch: &str,
        _title: &str,
        body: &str,
    ) -> Result<String, ForgeError> {
        self.written.borrow_mut().push(format!("opened: {body}"));
        Ok("https://x/pull/2".to_owned())
    }

    fn edit_pull_request(
        &self,
        _branch: &str,
        _title: Option<&str>,
        body: &str,
    ) -> Result<(), ForgeError> {
        self.written.borrow_mut().push(format!("edited: {body}"));
        Ok(())
    }
}

/// A repository that answers from its fields and writes down what would change it.
#[derive(Default)]
pub struct FakeGit {
    pub checked_out: Option<String>,
    pub local: Option<String>,
    pub remote: Option<String>,
    /// Uncommitted files by worktree.
    pub uncommitted: HashMap<String, Vec<String>>,
    /// Committed changes by branch.
    pub changed: HashMap<String, Vec<String>>,
    pub behind: bool,
    pub push_rejected: bool,
    pub did: RefCell<Vec<String>>,
}

impl FakeGit {
    fn note(&self, what: String) -> Result<(), GitPortError> {
        self.did.borrow_mut().push(what);
        Ok(())
    }
}

impl GitPort for FakeGit {
    fn fetch(&self, _base: &str) -> Result<(), GitPortError> {
        Ok(())
    }

    fn branch_tip(&self, _branch: &str) -> Result<Option<String>, GitPortError> {
        Ok(self.local.clone())
    }

    fn remote_tip(&self, _branch: &str) -> Result<Option<String>, GitPortError> {
        Ok(self.remote.clone())
    }

    fn delete_branch(&self, branch: &str, expected: &str) -> Result<(), GitPortError> {
        self.note(format!("delete {branch} at {expected}"))
    }

    fn delete_remote_branch(&self, branch: &str, expected: &str) -> Result<(), GitPortError> {
        self.note(format!("delete origin/{branch} at {expected}"))
    }

    fn checked_out(&self, _worktree: &str) -> Result<Option<String>, GitPortError> {
        Ok(self.checked_out.clone())
    }

    fn head(&self, _worktree: &str) -> Result<String, GitPortError> {
        Ok(HEAD.to_owned())
    }

    fn uncommitted(&self, worktree: &str) -> Result<Vec<String>, GitPortError> {
        Ok(self.uncommitted.get(worktree).cloned().unwrap_or_default())
    }

    fn changed_since_base(&self, _base: &str, branch: &str) -> Result<Vec<String>, GitPortError> {
        Ok(self.changed.get(branch).cloned().unwrap_or_default())
    }

    fn up_to_date(&self, _worktree: &str, _base: &str) -> Result<bool, GitPortError> {
        Ok(!self.behind)
    }

    fn push(&self, _worktree: &str, branch: &str) -> Result<(), GitPortError> {
        if self.push_rejected {
            return Err(GitPortError("rejected".to_owned()));
        }
        self.note(format!("push {branch}"))
    }

    fn remove_worktree(&self, path: &str) -> Result<(), GitPortError> {
        self.note(format!("remove worktree {path}"))
    }
}
