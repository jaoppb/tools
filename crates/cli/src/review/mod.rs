//! `tools review`: the deterministic review engine, offline (no GitHub calls). Each pillar is a
//! sub-noun in its own module with its own `cli` module: `plan` today.
//!
//! - `plan snapshot` extracts `review-plan/v1` from Markdown issue bodies.
//! - `plan diff` reports what changed between two snapshots.
//!
//! Exit codes: 0 ok, 1 violations (a plan change or cycle), 2 bad input.

pub mod cli;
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
        Arguments::Plan(arguments) => plan::run_to(arguments, out),
    }
}
