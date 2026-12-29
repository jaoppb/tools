//! What the verbs print: short text, or JSON with `--json`.

use std::fmt::Write as _;
use std::io::Write;

use serde_json::{Value, json};
use tools_core::application::agents::{Sent, SpawnRequest, Spawned, StatusReport};
use tools_core::domain::agents::Run;

use crate::Exit;

/// Writes `value` to `out`.
pub fn write(out: &mut dyn Write, value: &Value) -> Result<(), Exit> {
    writeln!(out, "{value}").map_err(Exit::failed)
}

pub fn sent(sent: &Sent) -> Value {
    json!({
        "target": sent.target,
        "message": sent.text,
        "queued": sent.delivery.queued,
        "recorded": sent.unrecorded.is_none(),
    })
}

pub fn sent_text(sent: &Sent) -> String {
    let queued = if sent.delivery.queued {
        " (queued behind its current turn)"
    } else {
        ""
    };
    let mut text = format!("sent to {}{queued}: {}", sent.target, sent.text);
    if let Some(why) = &sent.unrecorded {
        text.push_str("\nwarning: it was sent, so do not send it again, but it is not recorded: ");
        text.push_str(&why.to_string());
    }
    text
}

pub fn spawned(request: &SpawnRequest, spawned: &Spawned) -> Value {
    json!({
        "task": request.task,
        "agent": request.name,
        "pane": spawned.worktree.pane,
        "workspace": spawned.worktree.workspace,
        "worktree": spawned.worktree.path,
        "branch": spawned.branch,
        "confirmed_trust": spawned.confirmed_trust,
    })
}

pub fn spawned_text(request: &SpawnRequest, spawned: &Spawned) -> String {
    let trust = if spawned.confirmed_trust {
        " (confirmed the trust prompt)"
    } else {
        ""
    };
    format!(
        "spawned {} in pane {} on {} at {}{trust}; brief sent",
        request.name, spawned.worktree.pane, spawned.branch, spawned.worktree.path
    )
}

pub fn status(run: &Run, report: &StatusReport) -> Value {
    let tasks: Vec<Value> = report
        .tasks
        .iter()
        .map(|found| {
            let task = &found.task;
            json!({
                "task": task.id,
                "issues": task.issues,
                "blocked_by": task.blocked_by,
                "agent": task.agent,
                "kind": task.kind,
                "agent_status": found.agent.map(|status| status.name()),
                "pane": task.pane,
                "worktree": task.worktree,
                "branch": task.branch,
                "open_question": task.open_question,
                "last_report": task.last_report,
                "last_go": task.last_go,
                "last_hold": task.last_hold,
                "head_sha": task.head_sha,
                "pull_request": found.pull_request.as_ref().map(|pr| json!({
                    "url": pr.url,
                    "state": pr.state.name(),
                    "head": pr.head,
                    "checks": pr.checks.name(),
                })),
            })
        })
        .collect();
    json!({
        "coordinator": run.coordinator,
        "coordinator_status": report.coordinator.map(|status| status.name()),
        "base": run.base,
        "pr_policy": run.pr_policy,
        "tasks": tasks,
        "differences": report.differences,
    })
}

pub fn status_text(run: &Run, report: &StatusReport) -> String {
    let mut text = String::new();
    let coordinator = run.coordinator.as_deref().unwrap_or("not recorded");
    let state = report.coordinator.map_or("gone", |status| status.name());
    // Writing to a String cannot fail.
    let _written = writeln!(text, "coordinator {coordinator} ({state})").ok();
    let _written = writeln!(text, "task  agent  state    branch  PR  checks").ok();
    for found in &report.tasks {
        let task = &found.task;
        let agent = found.agent.map_or("gone", |status| status.name());
        let (pull_request, checks) = found.pull_request.as_ref().map_or_else(
            || ("none".to_owned(), "-"),
            |pr| {
                let shown = format!("{} {}", pr.state.name(), pr.url);
                (shown, pr.checks.name())
            },
        );
        let _written = writeln!(
            text,
            "{}  {}  {agent}  {}  {pull_request}  {checks}",
            task.id, task.agent, task.branch
        )
        .ok();
        if let Some(question) = &task.open_question {
            let _written = writeln!(text, "  question: {question}").ok();
        }
    }
    if !report.differences.is_empty() {
        text.push_str("differences:\n");
        for difference in &report.differences {
            let _written = writeln!(text, "  {difference}").ok();
        }
    }
    text.trim_end().to_owned()
}
