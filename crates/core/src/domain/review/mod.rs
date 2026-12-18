//! The rules of the review engine: what a plan snapshot holds and how two snapshots differ, and
//! how a diff is classified into lenses.
//!
//! This layer imports only `std`: it never reads Markdown, JSON, Git or a file. The adapters in
//! [`crate::adapters::review`] build the values here. Each review pillar is a sibling module.

pub mod diff;
pub mod plan;
