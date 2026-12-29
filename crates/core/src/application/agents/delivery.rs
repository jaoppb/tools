//! The one way a message reaches an agent. It never presses a key and never sends to an agent
//! with a dialog open.

use std::time::Duration;

use super::ports::{AgentStatus, HerdrError, HerdrPort};

/// How long delivery waits for a busy target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waits {
    /// How long a `blocked` target is waited on before giving up.
    pub blocked: Duration,
    /// How long a `working` target is waited on before the message is queued.
    pub working: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            blocked: Duration::from_secs(360),
            working: Duration::from_secs(120),
        }
    }
}

/// What happened to a message that was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delivery {
    /// The target was still working, so the message waits behind its turn.
    pub queued: bool,
}

/// Why a message was not delivered, or may not have been.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DeliveryError {
    /// A dialog is open on the target.
    #[error(
        "{target} is blocked on a dialog that waits for the person; nothing was sent. Answer it, or ask the person to, then run this again"
    )]
    Blocked {
        /// The target.
        target: String,
    },
    /// The message was submitted but the target was not seen to start.
    #[error(
        "the message was submitted to {target} but no activity was seen ({reason}); read its screen before sending again"
    )]
    Unconfirmed {
        /// The target.
        target: String,
        /// What Herdr said.
        reason: String,
    },
    /// Herdr failed.
    #[error("{0}")]
    Herdr(#[from] HerdrError),
}

/// Sends `text` to `target`. A `working` target is waited on once and then sent to; a
/// `blocked` one is waited on and refused if its dialog stays open.
///
/// # Errors
///
/// Returns [`DeliveryError::Blocked`] when nothing was sent.
pub fn deliver(
    herdr: &dyn HerdrPort,
    target: &str,
    text: &str,
    waits: Waits,
) -> Result<Delivery, DeliveryError> {
    let blocked = || DeliveryError::Blocked {
        target: target.to_owned(),
    };
    let mut status = herdr.agent(target)?.status;
    if status == AgentStatus::Blocked {
        let free = [AgentStatus::Idle, AgentStatus::Done, AgentStatus::Working];
        settle(herdr.wait(target, &free, waits.blocked))?;
        status = herdr.agent(target)?.status;
    }
    if status == AgentStatus::Working {
        let free = [AgentStatus::Idle, AgentStatus::Done, AgentStatus::Blocked];
        settle(herdr.wait(target, &free, waits.working))?;
        status = herdr.agent(target)?.status;
    }
    if status == AgentStatus::Blocked {
        return Err(blocked());
    }
    match herdr.prompt(target, text) {
        Ok(()) => Ok(Delivery {
            queued: status == AgentStatus::Working,
        }),
        Err(HerdrError::Blocked(_)) => Err(blocked()),
        Err(HerdrError::Timeout(reason)) => Err(DeliveryError::Unconfirmed {
            target: target.to_owned(),
            reason,
        }),
        Err(error) => Err(error.into()),
    }
}

/// A wait that ran out of time is not a failure: the state is read again.
fn settle(waited: Result<(), HerdrError>) -> Result<(), HerdrError> {
    match waited {
        Err(HerdrError::Timeout(_)) => Ok(()),
        other => other,
    }
}
