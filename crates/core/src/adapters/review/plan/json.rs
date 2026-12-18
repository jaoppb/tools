//! `review-plan/v1` snapshots and `review-plan-diff/v1` diffs as JSON.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::domain::review::plan::{IssueChange, PlanDiff, PlanIssue, PlanSnapshot};

/// The schema name of a plan snapshot.
pub const SCHEMA: &str = "review-plan/v1";
const DIFF_SCHEMA: &str = "review-plan-diff/v1";

/// Why JSON is not a plan snapshot.
#[derive(Debug, thiserror::Error)]
pub enum SchemaError {
    /// Not JSON of the snapshot's shape.
    #[error("not a plan snapshot: {0}")]
    Shape(#[from] serde_json::Error),
    /// A snapshot of another schema.
    #[error("unsupported schema `{0}`, expected `{SCHEMA}`")]
    Schema(String),
    /// Two entries share an id.
    #[error("duplicate issue id `{0}`")]
    Duplicate(String),
}

#[derive(Serialize, Deserialize)]
struct Wire {
    schema: String,
    issues: Vec<WireIssue>,
}

#[derive(Serialize, Deserialize)]
struct WireIssue {
    id: String,
    scope: String,
    non_goals: BTreeSet<String>,
    acceptance_criteria: BTreeSet<String>,
    grill_decisions: BTreeSet<String>,
    dependencies: BTreeSet<String>,
    touched_files: BTreeSet<String>,
}

/// The pretty JSON of `snapshot`.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn snapshot_to_json(snapshot: &PlanSnapshot) -> Result<String, serde_json::Error> {
    let wire = Wire {
        schema: SCHEMA.to_owned(),
        issues: snapshot
            .issues()
            .map(|issue| WireIssue {
                id: issue.id.clone(),
                scope: issue.scope.clone(),
                non_goals: issue.non_goals.clone(),
                acceptance_criteria: issue.acceptance_criteria.clone(),
                grill_decisions: issue.grill_decisions.clone(),
                dependencies: issue.dependencies.clone(),
                touched_files: issue.touched_files.clone(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&wire)
}

/// Reads a snapshot back.
///
/// # Errors
///
/// [`SchemaError`] when `text` is not a snapshot of this schema.
pub fn snapshot_from_json(text: &str) -> Result<PlanSnapshot, SchemaError> {
    let wire: Wire = serde_json::from_str(text)?;
    if wire.schema != SCHEMA {
        return Err(SchemaError::Schema(wire.schema));
    }
    let mut seen = BTreeSet::new();
    let mut issues = Vec::new();
    for issue in wire.issues {
        if !seen.insert(issue.id.clone()) {
            return Err(SchemaError::Duplicate(issue.id));
        }
        issues.push(PlanIssue {
            id: issue.id,
            scope: issue.scope,
            non_goals: issue.non_goals,
            acceptance_criteria: issue.acceptance_criteria,
            grill_decisions: issue.grill_decisions,
            dependencies: issue.dependencies,
            touched_files: issue.touched_files,
        });
    }
    Ok(PlanSnapshot::new(issues))
}

/// The pretty JSON of `diff`, schema `review-plan-diff/v1`.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn diff_json(diff: &PlanDiff) -> Result<String, serde_json::Error> {
    let issues: Vec<Value> = diff
        .issues
        .iter()
        .map(|(id, change)| match change {
            IssueChange::Added => json!({"id": id, "change": "added"}),
            IssueChange::Removed => json!({"id": id, "change": "removed"}),
            IssueChange::Changed(fields) => json!({
                "id": id,
                "change": "changed",
                "fields": fields.iter().map(|f| json!({
                    "field": f.field, "added": f.added, "removed": f.removed
                })).collect::<Vec<_>>(),
            }),
        })
        .collect();
    let edges = |edges: &[(String, String)]| -> Vec<Value> {
        edges
            .iter()
            .map(|(from, to)| json!({"from": from, "to": to}))
            .collect()
    };
    serde_json::to_string_pretty(&json!({
        "schema": DIFF_SCHEMA,
        "changed": diff.is_changed(),
        "issues": issues,
        "edges_added": edges(&diff.edges_added),
        "edges_removed": edges(&diff.edges_removed),
        "cycles": diff.cycles,
    }))
}
