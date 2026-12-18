//! The command line of `tools review`, parsed with clap. Each pillar is a sub-noun with its own
//! `cli` module; this file only lists them.

use clap::{ArgMatches, Command};

use crate::cli::UsageError;

use super::{diff, findings, ledger, plan};

/// The parsed arguments of a `tools review` sub-noun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `tools review diff classify`.
    Diff(diff::cli::Arguments),
    /// `tools review findings parse`.
    Findings(findings::cli::Arguments),
    /// `tools review ledger init|add|dispose|brief|verdict|shift`.
    Ledger(ledger::cli::Arguments),
    /// `tools review plan snapshot|diff`.
    Plan(plan::cli::Arguments),
}

/// The `review` noun with its sub-nouns.
#[must_use]
pub fn command() -> Command {
    Command::new("review")
        .about("Deterministic review engine: plan snapshots, diff classification, findings and the round ledger")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(plan::cli::command())
        .subcommand(diff::cli::command())
        .subcommand(findings::cli::command())
        .subcommand(ledger::cli::command())
}

/// Reads the sub-noun and verb of `group`.
///
/// # Errors
///
/// A [`UsageError`] for a missing sub-noun or verb.
pub fn parse(group: &ArgMatches) -> Result<Arguments, UsageError> {
    match group.subcommand() {
        Some((plan::cli::NOUN, matches)) => plan::cli::parse(matches).map(Arguments::Plan),
        Some((diff::cli::NOUN, matches)) => diff::cli::parse(matches).map(Arguments::Diff),
        Some((findings::cli::NOUN, matches)) => {
            findings::cli::parse(matches).map(Arguments::Findings)
        }
        Some((ledger::cli::NOUN, matches)) => ledger::cli::parse(matches).map(Arguments::Ledger),
        _ => Err(usage(
            "a sub-noun and a verb are required: `tools review plan|diff|findings|ledger`",
        )),
    }
}

/// A usage error with `message`.
pub fn usage(message: &str) -> UsageError {
    UsageError::from(
        crate::cli::command().error(clap::error::ErrorKind::MissingSubcommand, message),
    )
}
