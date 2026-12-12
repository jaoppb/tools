//! Source files stay under the configured line limit.

use super::{SourceFile, Workspace};
use crate::domain::architecture::{Architecture, Location, Rule, Violation};

/// Rejects every Rust file, tests included, longer than `max_file_lines`.
pub fn check(workspace: &Workspace, settings: &Architecture) -> Vec<Violation> {
    workspace
        .sources()
        .iter()
        .filter_map(|source| oversized(source, settings.max_file_lines()))
        .collect()
}

fn oversized(source: &SourceFile, limit: usize) -> Option<Violation> {
    let lines = source.text().lines().count();
    if lines <= limit {
        return None;
    }
    let location = Location::new(source.path(), limit.saturating_add(1));
    let message = format!("file has {lines} lines (max {limit})");
    Some(Violation::new(Rule::FileSize, location, message))
}
