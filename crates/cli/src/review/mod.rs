//! `tools review`: the deterministic review engine, offline (no GitHub calls). Each pillar is a
//! sub-noun in its own module with its own `cli` module: `plan` and `diff` today.
//!
//! - `plan snapshot` extracts `review-plan/v1` from Markdown issue bodies.
//! - `plan diff` reports what changed between two snapshots.
//! - `diff classify` picks baselines and lenses for a git range with declarative rules.
//! - `findings parse` validates reviewer output; `ledger` keeps findings and the round verdict.
//!
//! Exit codes: 0 ok, 1 violations (a plan change or cycle), 2 bad input (`diff classify` is
//! information: 0 or 2).

pub mod cli;
pub mod diff;
pub mod findings;
pub mod ledger;
pub mod plan;

use std::io::Write;

use crate::Exit;
use cli::Arguments;

/// Runs a `tools review` verb; machine-readable output goes to standard output.
///
/// # Errors
///
/// Returns an [`Exit`] with code 2 when the run cannot complete.
pub fn run(arguments: &Arguments) -> Result<Exit, Exit> {
    run_to(arguments, &mut std::io::stdout().lock())
}

/// Runs a `tools review` verb, writing machine-readable output to `out`.
///
/// # Errors
///
/// As [`run`].
pub fn run_to(arguments: &Arguments, out: &mut dyn Write) -> Result<Exit, Exit> {
    match arguments {
        Arguments::Diff(arguments) => diff::run_to(arguments, out),
        Arguments::Findings(arguments) => findings::run_to(arguments, out),
        Arguments::Ledger(arguments) => ledger::run_to(arguments, out),
        Arguments::Plan(arguments) => plan::run_to(arguments, out),
    }
}
