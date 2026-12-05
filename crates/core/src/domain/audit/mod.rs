//! The repository's issues as the audit reads them, and the texts of issues
//! and pull requests. The audit rules live in the workflow
//! (`[[workflow.audit]]`).
//!
//! Like the rest of `domain`, it imports only `std`: it never sees `gh`, JSON
//! or the network.

pub mod survey;
pub mod text;

pub use crate::domain::audit::survey::IssueTree;
pub use crate::domain::audit::survey::issue::{BlockedBy, Placement, TreeIssue};
pub use crate::domain::audit::text::{Surface, Text, TextItem, Texts};
