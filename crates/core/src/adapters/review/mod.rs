//! Reads and writes what the review engine consumes: Markdown plans, JSON snapshots, Git diffs,
//! CEL rules, and findings and ledgers. Each review pillar is a sibling module.

pub mod diff;
pub mod findings;
pub mod ledger;
pub mod plan;
