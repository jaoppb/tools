//! The plan pillar's adapters: an issue body in Markdown to a [`PlanIssue`], and snapshots and
//! diffs as JSON.

mod json;
mod markdown;

pub use json::{SCHEMA, SchemaError, diff_json, snapshot_from_json, snapshot_to_json};
pub use markdown::{ExtractError, extract};
