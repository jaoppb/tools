//! `tools agents` against a scripted Herdr and code host, with the real state file.

#![cfg(feature = "agents")]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use tools::agents::{Ports, run_with};
use tools::cli::{Invocation, parse as parse_command_line};
use tools_core::adapters::agents::StateFile;
use tools_core::adapters::herdr::HerdrCli;
use tools_core::application::agents::{
    AgentInfo, AgentStatus, Checks, ForgeError, ForgePort, HerdrError, HerdrPort, PullRequest,
    PullRequestState, StatePort, Worktree,
};
use tools_core::domain::agents::{Run, Task};

const TRUST: &str = "Yes, I trust this folder";
const WORKTREE: &str = "/work/feat-7";

/// A Herdr that answers from a script and writes down what it was asked to type.
#[derive(Default)]
struct FakeHerdr {
    /// The states `agent` reports, in turn; the last one repeats. Empty means no agent.
    states: RefCell<VecDeque<AgentStatus>>,
    /// Whether `start` finds a startup dialog.
    start_blocked: bool,
    screen: String,
    /// Whether every wait times out.
    never_ready: bool,
    prompts: RefCell<Vec<(String, String)>>,
    waits: RefCell<Vec<Duration>>,
    enters: RefCell<u32>,
}

impl FakeHerdr {
    fn in_states(states: &[AgentStatus]) -> Self {
        Self {
            states: RefCell::new(states.iter().copied().collect()),
            ..Self::default()
        }
    }

    fn typed_nothing(&self) -> bool {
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

/// A code host with at most one pull request.
#[derive(Default)]
struct FakeForge(Option<PullRequest>);

impl ForgePort for FakeForge {
    fn pull_request(&self, _branch: &str) -> Result<Option<PullRequest>, ForgeError> {
        Ok(self.0.clone())
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tools-agents-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// A state file recording task 7 of a run coordinated from `w1:p1`.
fn recorded(name: &str) -> StateFile {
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

/// Runs `tools agents <words>`; the text, the exit code and the JSON output.
fn agents(
    words: &[&str],
    herdr: &FakeHerdr,
    store: &StateFile,
    forge: &FakeForge,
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
        pane: Some("w1:p1".to_owned()),
        state_path: store.path().to_path_buf(),
        shell_pause: Duration::ZERO,
    };
    let mut out = Vec::new();
    let exit = run_with(&arguments, &ports, &mut out).unwrap_or_else(|exit| exit);
    let out = String::from_utf8(out).expect("utf-8");
    (exit.text.clone(), exit.code, out)
}

fn task(store: &StateFile) -> Task {
    let run = store.load().expect("readable").expect("a run");
    run.task(7).expect("task 7").clone()
}

const DONE: [&str; 11] = [
    "report",
    "done",
    "7",
    "--pr",
    "https://x/pull/1",
    "--branch",
    "feat/7",
    "--sha",
    "abc123",
    "--checks",
    "just check ok",
];
const HOLD: [&str; 7] = [
    "hold", "7", "--holds", "push", "--behind", "task 6", "--json",
];
const GO: [&str; 12] = [
    "go",
    "7",
    "--case",
    "standard",
    "--base",
    "origin/main",
    "--overlap",
    "clear",
    "--context",
    "issue 7",
    "--stop",
    "open the PR",
];

#[test]
fn a_blocked_target_gets_no_prompt_and_no_key() {
    let store = recorded("blocked");
    for words in [&DONE[..], &GO[..], &HOLD[..]] {
        let herdr = FakeHerdr::in_states(&[AgentStatus::Blocked]);
        let (text, code, _) = agents(words, &herdr, &store, &FakeForge::default());
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("nothing was sent"), "{text}");
        assert!(herdr.typed_nothing());
        assert_eq!(*herdr.waits.borrow(), [Duration::from_secs(360)]);
    }
    assert_eq!(task(&store).last_report, None);
    assert_eq!(task(&store).last_go, None);
    assert_eq!(task(&store).last_hold, None);
}

#[test]
fn a_missing_field_is_named_and_nothing_is_sent() {
    let store = recorded("missing");
    let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
    let words = ["report", "done", "7", "--pr", "u", "--branch", " "];
    let (text, code, _) = agents(&words, &herdr, &store, &FakeForge::default());
    assert_eq!(code, 1);
    for flag in ["--branch", "--sha", "--checks"] {
        assert!(text.contains(flag), "{text}");
    }
    assert!(!text.contains("--pr"), "{text}");
    assert!(herdr.typed_nothing());
}

#[test]
fn a_report_goes_to_the_coordinator_and_is_recorded() {
    let store = recorded("report");
    let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
    let (text, code, _) = agents(&DONE, &herdr, &store, &FakeForge::default());
    assert_eq!(code, 0, "{text}");
    let prompts = herdr.prompts.borrow();
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0].0, "w1:p1");
    assert!(prompts[0].1.starts_with("[DONE 7] "), "{}", prompts[0].1);
    assert_eq!(task(&store).pr_url.as_deref(), Some("https://x/pull/1"));
    assert_eq!(task(&store).head_sha.as_deref(), Some("abc123"));
}

#[test]
fn a_working_target_is_waited_on_once_and_then_sent_to() {
    let store = recorded("working");
    let herdr = FakeHerdr::in_states(&[AgentStatus::Working]);
    let (text, code, json) = agents(&HOLD, &herdr, &store, &FakeForge::default());
    assert_eq!(code, 0, "{text}");
    assert_eq!(*herdr.waits.borrow(), [Duration::from_secs(120)]);
    assert_eq!(herdr.prompts.borrow()[0].0, "w9:p1");
    assert!(json.contains("\"queued\":true"), "{json}");
    assert!(task(&store).last_hold.is_some());
}

#[test]
fn no_recorded_target_is_an_error_that_asks_for_one() {
    let store = StateFile::new(scratch("untargeted").join("state.json"));
    let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
    let (text, code, _) = agents(&DONE, &herdr, &store, &FakeForge::default());
    assert_eq!(code, 2);
    assert!(text.contains("--to"), "{text}");
    assert!(herdr.typed_nothing());
}

/// Spawns task 7 on a startup dialog showing `screen`.
fn spawn(name: &str, screen: &str, extra: &[&str]) -> (FakeHerdr, StateFile, String, u8) {
    let brief = scratch(name).join("brief.md");
    std::fs::write(&brief, "do it").expect("brief");
    let store = StateFile::new(scratch(name).join("state.json"));
    let _ = std::fs::remove_file(store.path());
    let herdr = FakeHerdr {
        start_blocked: true,
        screen: screen.to_owned(),
        ..FakeHerdr::in_states(&[AgentStatus::Idle])
    };
    let brief = brief.to_str().expect("utf-8");
    let mut words = vec![
        "spawn", "7", "--type", "feat", "--kind", "claude", "--brief", brief,
    ];
    words.extend_from_slice(extra);
    let (text, code, _) = agents(&words, &herdr, &store, &FakeForge::default());
    (herdr, store, text, code)
}

#[test]
fn spawn_confirms_the_trust_prompt_of_the_new_worktree_with_one_enter() {
    let screen = format!("│ Folder: {WORKTREE} │\n│ ❯ 1. {TRUST} │\n│   2. No, exit │");
    let (herdr, store, text, code) = spawn("trust", &screen, &[]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(*herdr.enters.borrow(), 1);
    assert_eq!(herdr.prompts.borrow()[0].0, "w7");
    assert!(herdr.prompts.borrow()[0].1.ends_with("and follow it."));
    assert_eq!(task(&store).branch, "feat/7");
    assert_eq!(task(&store).worktree.as_deref(), Some(WORKTREE));
}

#[test]
fn spawn_presses_no_key_on_any_other_screen_or_when_told_not_to() {
    let good = format!("{WORKTREE}\n❯ {TRUST}\n  No, exit");
    let screens = [
        ("unknown", "Allow this command?\n❯ Yes".to_owned()),
        ("other-option", format!("{WORKTREE}\n  {TRUST}\n❯ No, exit")),
        (
            "other-path",
            format!("/work/feat-70\n❯ {TRUST}\n  No, exit"),
        ),
        ("no-highlight", format!("{WORKTREE}\n  {TRUST}\n  No, exit")),
    ];
    let refused = screens
        .iter()
        .map(|(name, screen)| (*name, screen.as_str(), &[][..]))
        .chain([("told", good.as_str(), &["--no-confirm-trust"][..])]);
    for (name, screen, extra) in refused {
        let (herdr, store, text, code) = spawn(name, screen, extra);
        assert_eq!(code, 1, "{name}: {text}");
        assert!(herdr.typed_nothing(), "{name}");
        assert!(text.contains("w9:p1"), "{name}: {text}");
        assert_eq!(task(&store).agent, "w7", "{name}");
    }
}

#[test]
fn spawn_says_an_enter_was_pressed_when_the_agent_never_gets_ready() {
    let brief = scratch("unready").join("brief.md");
    std::fs::write(&brief, "do it").expect("brief");
    let store = StateFile::new(scratch("unready").join("state.json"));
    let _ = std::fs::remove_file(store.path());
    let herdr = FakeHerdr {
        start_blocked: true,
        never_ready: true,
        screen: format!("{WORKTREE}\n❯ {TRUST}\n  No, exit"),
        ..FakeHerdr::in_states(&[AgentStatus::Blocked])
    };
    let brief = brief.to_str().expect("utf-8");
    let words = [
        "spawn", "7", "--type", "feat", "--kind", "claude", "--brief", brief,
    ];
    let (text, code, _) = agents(&words, &herdr, &store, &FakeForge::default());
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("one Enter was pressed"), "{text}");
    assert_eq!(*herdr.enters.borrow(), 1);
    assert!(herdr.prompts.borrow().is_empty());
}

#[test]
fn spawn_refuses_a_task_already_in_the_run() {
    let store = recorded("twice");
    let brief = scratch("twice").join("brief.md");
    std::fs::write(&brief, "do it").expect("brief");
    let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
    let brief = brief.to_str().expect("utf-8");
    let words = [
        "spawn", "7", "--type", "feat", "--kind", "codex", "--brief", brief,
    ];
    let (text, code, _) = agents(&words, &herdr, &store, &FakeForge::default());
    assert_eq!(code, 1);
    assert!(text.contains("already in the run"), "{text}");
    assert!(herdr.typed_nothing());
}

#[test]
fn status_joins_the_state_file_herdr_and_the_code_host() {
    let store = recorded("status");
    let herdr = FakeHerdr::in_states(&[AgentStatus::Done]);
    let forge = FakeForge(Some(PullRequest {
        url: "https://x/pull/1".to_owned(),
        state: PullRequestState::Open,
        head: "abc".to_owned(),
        checks: Checks::Failed,
    }));
    let (text, code, json) = agents(&["status", "--json"], &herdr, &store, &forge);
    assert_eq!(code, 0, "{text}");
    for shown in ["w7", "done", "feat/7", "https://x/pull/1", "failed"] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    assert!(text.contains("https://x/pull/1 is not recorded"), "{text}");
    assert!(json.contains("\"agent_status\":\"done\""), "{json}");

    let gone = FakeHerdr::default();
    let (text, code, _) = agents(&["status"], &gone, &store, &FakeForge::default());
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("agent w7 is not running"), "{text}");
    assert!(herdr.typed_nothing() && gone.typed_nothing());
}

#[test]
fn status_without_a_run_says_so() {
    let store = StateFile::new(scratch("empty").join("state.json"));
    let herdr = FakeHerdr::default();
    let (text, code, _) = agents(&["status"], &herdr, &store, &FakeForge::default());
    assert_eq!(code, 0);
    assert!(text.contains("no run is recorded"), "{text}");
}

#[cfg(unix)]
#[test]
fn herdr_error_codes_are_told_apart() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = scratch("herdr-cli");
    let program = dir.join("herdr");
    std::fs::write(
        &program,
        "#!/bin/sh\nprintf '{\"error\":{\"code\":\"%s\",\"message\":\"said\"}}' \"$3\" >&2\nexit 1\n",
    )
    .expect("script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let herdr = HerdrCli::new(program.to_str().expect("utf-8"), &dir);
    let said = || "said".to_owned();
    for (code, expected) in [
        ("agent_not_found", HerdrError::NotFound(said())),
        ("agent_blocked", HerdrError::Blocked(said())),
        ("agent_not_ready", HerdrError::NotReady(said())),
        ("agent_pane_busy", HerdrError::PaneBusy(said())),
        ("agent_prompt_stalled", HerdrError::Timeout(said())),
        ("something_else", HerdrError::Failed(said())),
    ] {
        // The script answers with its third argument as the code.
        assert_eq!(herdr.agent(code), Err(expected), "{code}");
    }
    let missing = HerdrCli::new("tools-no-such-herdr", &dir);
    assert_eq!(missing.press_enter("w1"), Err(HerdrError::Missing));
}
