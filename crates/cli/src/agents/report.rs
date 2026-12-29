//! What the verbs print: short text, or JSON with `--json`.

use std::fmt::Write as _;
use std::io::Write;

use serde_json::{Value, json};
use tools_core::application::agents::{
    CleanupReport, Finished, Merged, Overlap, Sent, SpawnRequest, Spawned, StatusReport, Verdict,
};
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
                "scratch": task.scratch,
                "cleaned": task.cleaned,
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
        let agent = if task.cleaned {
            "cleaned"
        } else {
            found.agent.map_or("gone", |status| status.name())
        };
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

pub fn checked(task: u64, verdict: &Verdict) -> Value {
    let found = &verdict.pull_request;
    json!({
        "task": task,
        "url": found.url,
        "head": found.head,
        "checks": found.checks.name(),
        "mergeable": verdict.refusals.is_empty(),
        "refusals": verdict.refusals,
    })
}

pub fn checked_text(verdict: &Verdict) -> String {
    let url = &verdict.pull_request.url;
    if verdict.refusals.is_empty() {
        return format!("{url} may be merged at {}", verdict.pull_request.head);
    }
    let mut text = format!("{url} may not be merged:");
    for refusal in &verdict.refusals {
        // Writing to a String cannot fail.
        let _written = write!(text, "\n  {refusal}").ok();
    }
    text
}

pub fn merged(task: u64, merged: &Merged) -> Value {
    json!({
        "task": task,
        "url": merged.url,
        "head": merged.head,
        "method": merged.method.name(),
        "still_open": merged.still_open,
    })
}

pub fn merged_text(merged: &Merged) -> String {
    let mut text = format!(
        "merged {} at {} ({})",
        merged.url,
        merged.head,
        merged.method.name()
    );
    if !merged.still_open.is_empty() {
        let open: Vec<String> = merged
            .still_open
            .iter()
            .map(|issue| format!("#{issue}"))
            .collect();
        let _written = write!(text, "\nstill open: {}", open.join(", ")).ok();
    }
    text
}

pub fn cleaned(task: u64, report: &CleanupReport) -> Value {
    json!({ "task": task, "removed": report.removed, "kept": report.kept })
}

pub fn cleaned_text(task: u64, report: &CleanupReport) -> String {
    let mut text = format!("cleaned task {task}");
    for removed in &report.removed {
        let _written = write!(text, "\n  removed {removed}").ok();
    }
    for kept in &report.kept {
        let _written = write!(text, "\n  kept {kept}").ok();
    }
    text
}

pub fn overlaps(found: &[Overlap]) -> Value {
    let overlaps: Vec<Value> = found
        .iter()
        .map(|overlap| json!({ "file": overlap.file, "tasks": overlap.tasks }))
        .collect();
    json!({ "overlaps": overlaps })
}

pub fn overlaps_text(found: &[Overlap]) -> String {
    if found.is_empty() {
        return "no overlap between running tasks".to_owned();
    }
    let lines: Vec<String> = found
        .iter()
        .map(|overlap| {
            let tasks: Vec<String> = overlap.tasks.iter().map(ToString::to_string).collect();
            format!("{}  tasks {}", overlap.file, tasks.join(", "))
        })
        .collect();
    lines.join("\n")
}

pub fn finished(task: u64, finished: &Finished) -> Value {
    json!({
        "task": task,
        "url": finished.url,
        "head": finished.head,
        "opened": finished.opened,
        "report": sent(&finished.sent),
    })
}

pub fn finished_text(finished: &Finished) -> String {
    let done = if finished.opened { "opened" } else { "updated" };
    format!(
        "{done} {} at {}\n{}",
        finished.url,
        finished.head,
        sent_text(&finished.sent)
    )
}
