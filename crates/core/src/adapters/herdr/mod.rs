//! The `herdr` command line behind [`HerdrPort`].

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::application::agents::{AgentInfo, AgentStatus, HerdrError, HerdrPort, Worktree};

/// How long a prompt may take to be seen working.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long an agent may take to start.
const START_TIMEOUT: Duration = Duration::from_secs(90);

/// The `herdr` program, run for the repository in `directory`.
#[derive(Debug, Clone)]
pub struct HerdrCli {
    program: String,
    directory: PathBuf,
}

impl HerdrCli {
    /// `program` for the repository in `directory`.
    #[must_use]
    pub fn new(program: &str, directory: &Path) -> Self {
        Self {
            program: program.to_owned(),
            directory: directory.to_path_buf(),
        }
    }

    fn run(&self, arguments: &[&str]) -> Result<String, HerdrError> {
        let output = Command::new(&self.program)
            .current_dir(&self.directory)
            .args(arguments)
            .output()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => HerdrError::Missing,
                _ => HerdrError::Failed(error.to_string()),
            })?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        Err(failure(
            &String::from_utf8_lossy(&output.stderr),
            &output.status.to_string(),
        ))
    }

    /// The `result` object of a JSON reply.
    fn reply(&self, arguments: &[&str]) -> Result<Value, HerdrError> {
        let printed = self.run(arguments)?;
        let mut value: Value = serde_json::from_str(&printed)
            .map_err(|error| HerdrError::Failed(format!("herdr answered {error}")))?;
        Ok(value["result"].take())
    }
}

/// Herdr's JSON error on standard error.
fn failure(stderr: &str, status: &str) -> HerdrError {
    let value: Value = serde_json::from_str(stderr.trim()).unwrap_or(Value::Null);
    let code = value["error"]["code"].as_str().unwrap_or_default();
    let said = value["error"]["message"]
        .as_str()
        .unwrap_or_else(|| stderr.trim());
    let said = if said.is_empty() { status } else { said }.to_owned();
    match code {
        "agent_not_found" | "workspace_not_found" => HerdrError::NotFound(said),
        "agent_blocked" => HerdrError::Blocked(said),
        "agent_not_ready" => HerdrError::NotReady(said),
        "agent_pane_busy" => HerdrError::PaneBusy(said),
        "timeout" | "agent_prompt_stalled" => HerdrError::Timeout(said),
        _ => HerdrError::Failed(said),
    }
}

fn text(value: &Value, what: &str) -> Result<String, HerdrError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| HerdrError::Failed(format!("herdr's reply carries no {what}")))
}

fn millis(duration: Duration) -> String {
    duration.as_millis().to_string()
}

impl HerdrPort for HerdrCli {
    fn agent(&self, target: &str) -> Result<AgentInfo, HerdrError> {
        let reply = self.reply(&["agent", "get", target])?;
        let agent = &reply["agent"];
        let status = match agent["agent_status"].as_str() {
            Some("idle") => AgentStatus::Idle,
            Some("working") => AgentStatus::Working,
            Some("blocked") => AgentStatus::Blocked,
            Some("done") => AgentStatus::Done,
            _ => AgentStatus::Unknown,
        };
        Ok(AgentInfo {
            status,
            pane: text(&agent["pane_id"], "pane")?,
        })
    }

    fn wait(
        &self,
        target: &str,
        until: &[AgentStatus],
        timeout: Duration,
    ) -> Result<(), HerdrError> {
        let mut arguments = vec!["agent", "wait", target];
        for status in until {
            arguments.extend(["--until", status.name()]);
        }
        let timeout = millis(timeout);
        arguments.extend(["--timeout", &timeout]);
        self.run(&arguments).map(|_| ())
    }

    fn prompt(&self, target: &str, message: &str) -> Result<(), HerdrError> {
        let timeout = millis(PROMPT_TIMEOUT);
        self.run(&[
            "agent",
            "prompt",
            target,
            message,
            "--wait",
            "--until",
            "working",
            "--until",
            "blocked",
            "--timeout",
            &timeout,
        ])
        .map(|_| ())
    }

    fn remove_worktree(&self, workspace: &str) -> Result<(), HerdrError> {
        self.run(&["worktree", "remove", "--workspace", workspace])
            .map(drop)
    }

    fn create_worktree(
        &self,
        branch: &str,
        base: &str,
        label: &str,
    ) -> Result<Worktree, HerdrError> {
        // A worktree must be created from the primary workspace, not from a linked one.
        // Without `--cwd`, Herdr lists the repository of the focused workspace.
        let here = self.directory.to_str().ok_or_else(|| {
            HerdrError::Failed("the current directory is not valid UTF-8".to_owned())
        })?;
        let listing = self.reply(&["worktree", "list", "--cwd", here])?;
        let source = &listing["source"];
        let (flag, from) = match source["source_workspace_id"].as_str() {
            Some(workspace) => ("--workspace", workspace.to_owned()),
            None => ("--cwd", text(&source["repo_root"], "repository root")?),
        };
        let reply = self.reply(&[
            "worktree",
            "create",
            flag,
            &from,
            "--branch",
            branch,
            "--base",
            base,
            "--label",
            label,
            "--no-focus",
        ])?;
        Ok(Worktree {
            workspace: text(&reply["root_pane"]["workspace_id"], "workspace")?,
            pane: text(&reply["root_pane"]["pane_id"], "pane")?,
            path: text(&reply["worktree"]["path"], "worktree path")?,
        })
    }

    fn start(&self, name: &str, kind: &str, pane: &str, args: &[String]) -> Result<(), HerdrError> {
        let timeout = millis(START_TIMEOUT);
        let mut arguments = vec![
            "agent",
            "start",
            name,
            "--kind",
            kind,
            "--pane",
            pane,
            "--timeout",
            &timeout,
        ];
        if !args.is_empty() {
            arguments.push("--");
            arguments.extend(args.iter().map(String::as_str));
        }
        self.run(&arguments).map(|_| ())
    }

    fn screen(&self, target: &str) -> Result<String, HerdrError> {
        self.run(&["agent", "read", target, "--source", "visible"])
    }

    fn press_enter(&self, target: &str) -> Result<(), HerdrError> {
        self.run(&["agent", "send-keys", target, "enter"])
            .map(|_| ())
    }
}
