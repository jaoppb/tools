//! The config-driven workflow engine.
//!
//! Rules are written in CEL over a versioned fact schema, loaded from a
//! `[workflow]` block and evaluated first-match-wins, parents before children.
//! Nothing here knows the words "type", "area" or "epic": the vocabulary lives
//! in `[workflow.params]`, the facts and the rules of a preset.

mod audit;
mod config;
mod contain;
mod engine;
mod error;
mod explain;
mod expr;
mod helpers;
mod params;
mod schema;
mod subject;
mod template;

pub use crate::workflow::audit::{Audit, AuditExplain, Finding, IssueAudit};
pub use crate::workflow::config::{
    DEFAULT_DESIGN_LABEL, ReadyConfig, RuleId, Workflow, WorkflowConfig,
};
pub use crate::workflow::engine::{Decision, Engine, Evaluation, LabelChange, Outcome, Violation};
pub use crate::workflow::error::LoadError;
pub use crate::workflow::explain::{Explain, RuleResult};
pub use crate::workflow::helpers::{release, release_after, release_after_with};
pub use crate::workflow::subject::{FieldValue, ParentResolver, ResolveError, Subject};

pub(crate) use crate::workflow::config::{preset_audit_ids, preset_status_names, wrappable_params};
#[cfg(feature = "review")]
pub(crate) use crate::workflow::contain::contain;
#[cfg(feature = "review")]
pub(crate) use crate::workflow::expr::Expr;
