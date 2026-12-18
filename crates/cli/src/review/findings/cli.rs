//! The command line of `tools review findings`.

use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::cli::UsageError;
use crate::review::cli::usage;

/// The sub-noun.
pub const NOUN: &str = "findings";
const PARSE: &str = "parse";
/// The `--lens` argument.
pub const LENS: &str = "lens";
/// The `--round` argument.
pub const ROUND: &str = "round";
/// The `--input` argument.
pub const INPUT: &str = "input";
/// The `--json` argument.
pub const JSON: &str = "json";

/// The parsed arguments of a `tools review findings` verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `tools review findings parse --lens <lens> [--round N] [--input FILE] [--json]`.
    Parse {
        /// The lens that reviewed.
        lens: String,
        /// The round number.
        round: u32,
        /// The reviewer output; standard input when absent.
        input: Option<PathBuf>,
        /// Whether to print `review-findings-parse/v1` JSON.
        json: bool,
    },
}

/// The `--lens`, `--round`, `--input` and `--json` arguments shared with `ledger add`.
pub fn reviewer_args(command: Command, with_json: bool) -> Command {
    let command = command
        .arg(
            Arg::new(LENS)
                .long(LENS)
                .value_name("LENS")
                .required(true)
                .help("The lens that wrote the output"),
        )
        .arg(
            Arg::new(INPUT)
                .short('i')
                .long(INPUT)
                .value_name("FILE")
                .help("Read the reviewer output from FILE instead of standard input"),
        );
    if with_json {
        command.arg(
            Arg::new(JSON)
                .long(JSON)
                .action(ArgAction::SetTrue)
                .help("Print JSON on standard output"),
        )
    } else {
        command
    }
}

/// The `findings` sub-noun.
#[must_use]
pub fn command() -> Command {
    Command::new(NOUN)
        .about("Parse reviewer pipe-line output into review-finding/v1")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            reviewer_args(
                Command::new(PARSE).about(
                    "Validate reviewer output (exit 0 approve, 1 reject, 2 malformed, every error listed)",
                ),
                true,
            )
            .arg(
                Arg::new(ROUND)
                    .long(ROUND)
                    .value_name("N")
                    .value_parser(clap::value_parser!(u32))
                    .default_value("1")
                    .help("The round number recorded on the findings"),
            ),
        )
}

/// Reads the verb of the `findings` sub-noun.
///
/// # Errors
///
/// A [`UsageError`] for a missing verb.
pub fn parse(matches: &ArgMatches) -> Result<Arguments, UsageError> {
    match matches.subcommand() {
        Some((PARSE, verb)) => Ok(Arguments::Parse {
            lens: verb.get_one::<String>(LENS).cloned().unwrap_or_default(),
            round: verb.get_one::<u32>(ROUND).copied().unwrap_or(1),
            input: verb.get_one::<String>(INPUT).map(PathBuf::from),
            json: verb.get_flag(JSON),
        }),
        _ => Err(usage("a verb is required: `tools review findings parse`")),
    }
}
