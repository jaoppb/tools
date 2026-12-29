//! `report`, `go` and `hold`: find the target, deliver, record.

use crate::domain::agents::{Kind, Message, Run};

use super::delivery::{Delivery, DeliveryError, Waits, deliver};
use super::ports::{HerdrPort, StateError, StatePort};

/// Why a message could not be sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SendError {
    /// Nothing says where to send it.
    #[error("{0}; pass --to <agent or pane>")]
    NoTarget(String),
    /// The state cannot be read.
    #[error(transparent)]
    State(#[from] StateError),
    /// Delivery failed.
    #[error(transparent)]
    Delivery(#[from] DeliveryError),
}

/// A message that was delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    /// Where it went.
    pub target: String,
    /// The text.
    pub text: String,
    /// How it was delivered.
    pub delivery: Delivery,
    /// Why the state does not record it; it was still sent.
    pub unrecorded: Option<StateError>,
}

/// Sends `message` to `to`, or to the target the run records, and records it.
///
/// # Errors
///
/// Returns [`SendError`] when there is no target or delivery fails.
pub fn send(
    herdr: &dyn HerdrPort,
    store: &dyn StatePort,
    message: &Message,
    to: Option<&str>,
    waits: Waits,
) -> Result<Sent, SendError> {
    let run = store.load()?;
    let target = match to {
        Some(target) => target.to_owned(),
        None => recorded(run.as_ref(), message)?,
    };
    let text = message.text();
    let delivery = deliver(herdr, &target, &text, waits)?;
    let known = run.is_some_and(|run| run.task(message.task()).is_some());
    let unrecorded = if known {
        store.update(&mut |run| record(run, message, &text)).err()
    } else {
        None
    };
    Ok(Sent {
        target,
        text,
        delivery,
        unrecorded,
    })
}

fn recorded(run: Option<&Run>, message: &Message) -> Result<String, SendError> {
    let task = message.task();
    let Some(run) = run else {
        return Err(SendError::NoTarget("no run is recorded".to_owned()));
    };
    if matches!(message.kind(), Kind::Go | Kind::Hold) {
        let worker = run
            .task(task)
            .ok_or_else(|| SendError::NoTarget(format!("task {task} is not in the run")))?;
        return Ok(worker.pane.clone().unwrap_or_else(|| worker.agent.clone()));
    }
    run.coordinator
        .clone()
        .ok_or_else(|| SendError::NoTarget("the run records no coordinator pane".to_owned()))
}

fn record(run: &mut Run, message: &Message, text: &str) {
    let Some(task) = run.task_mut(message.task()) else {
        return;
    };
    let text = text.to_owned();
    match message.kind() {
        Kind::Go => {
            task.last_go = Some(text);
            task.open_question = None;
        }
        Kind::Hold => task.last_hold = Some(text),
        kind => {
            if kind == Kind::Question {
                task.open_question = message.get("question").map(str::to_owned);
            }
            if kind == Kind::Done {
                task.open_question = None;
                task.pr_url = message.get("pr").map(str::to_owned);
                task.head_sha = message.get("head").map(str::to_owned);
            }
            task.last_report = Some(text);
        }
    }
}
