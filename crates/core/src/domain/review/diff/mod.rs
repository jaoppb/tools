//! The diff pillar: the facts of a diff (files, kinds, signals), the rules that turn facts into
//! lens decisions, and the report of one classification.
//!
//! Nothing here reads Git, CEL or JSON: the adapters in [`crate::adapters::review::diff`] build
//! the [`Facts`], evaluate the [`Rules`] and render the [`Report`].

mod facts;
mod report;
mod rules;

pub use facts::{
    Facts, FileChange, Kinds, Signals, Status, UNKNOWN, builtin_kind_names, is_lockfile, scan_line,
};
pub use report::{Decision, Lens, ProseLens, Report, Rerun, Trivial, UNKNOWN_KIND_RULE, trivial};
pub use rules::{
    BaselineRule, LensRule, OverrideError, Overrides, PROSE_LENSES, RuleOverride, Rules,
};
