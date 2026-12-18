//! The command line of `tools review diff`.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::PathBuf;

use crate::cli::{CONFIG, UsageError};
use crate::review::cli::usage;

/// The sub-noun.
pub const NOUN: &str = "diff";
const CLASSIFY: &str = "classify";
const RANGE: &str = "range";
const PREV: &str = "prev";
const LEDGER: &str = "ledger";
const JSON: &str = "json";
const DIRECTORY: &str = "directory";

/// The parsed arguments of a `tools review diff` verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `tools review diff classify <base>..<head> [--prev <sha>] [--ledger <file>] [--json]`.
    Classify {
        /// `<base>..<head>`.
        range: String,
        /// The commit of the previous round.
        prev: Option<String>,
        /// A round ledger to read the previous round from.
        ledger: Option<PathBuf>,
        /// Whether to print `review-diff/v1` JSON.
        json: bool,
        /// The repository directory (`-C`); the working directory when absent.
        directory: Option<PathBuf>,
        /// The `--config` path.
        config: Option<PathBuf>,
    },
}

/// The `diff` sub-noun.
#[must_use]
pub fn command() -> Command {
    Command::new(NOUN)
        .about("Classify a git diff into baselines and lenses with declarative rules")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CLASSIFY)
                .about("Which baselines and lenses run for <base>..<head>, and what a later round invalidates (exit 2 on bad input)")
                .arg(
                    Arg::new(RANGE)
                        .value_name("BASE..HEAD")
                        .required(true)
                        .help("The range to classify"),
                )
                .arg(
                    Arg::new(PREV)
                        .long(PREV)
                        .value_name("SHA")
                        .help("The commit the previous round reviewed: also classifies the delta since it"),
                )
                .arg(
                    Arg::new(LEDGER)
                        .long(LEDGER)
                        .value_name("FILE")
                        .help("A round ledger: reads prev_round_sha and active_lenses (--prev wins)"),
                )
                .arg(
                    Arg::new(JSON)
                        .long(JSON)
                        .action(ArgAction::SetTrue)
                        .help("Print review-diff/v1 JSON on standard output"),
                )
                .arg(
                    Arg::new(DIRECTORY)
                        .short('C')
                        .value_name("DIR")
                        .help("Run git in DIR instead of the working directory"),
                ),
        )
}

/// Reads the verb of the `diff` sub-noun.
///
/// # Errors
///
/// A [`UsageError`] for a missing verb.
pub fn parse(matches: &ArgMatches) -> Result<Arguments, UsageError> {
    match matches.subcommand() {
        Some((CLASSIFY, verb)) => Ok(Arguments::Classify {
            range: verb.get_one::<String>(RANGE).cloned().unwrap_or_default(),
            prev: verb.get_one::<String>(PREV).cloned(),
            ledger: verb.get_one::<String>(LEDGER).map(PathBuf::from),
            json: verb.get_flag(JSON),
            directory: verb.get_one::<String>(DIRECTORY).map(PathBuf::from),
            config: verb.get_one::<String>(CONFIG).map(PathBuf::from),
        }),
        _ => Err(usage("a verb is required: `tools review diff classify`")),
    }
}
