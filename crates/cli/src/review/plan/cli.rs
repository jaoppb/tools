//! The command line of `tools review plan`.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::PathBuf;

use crate::cli::UsageError;
use crate::review::cli::usage;

/// The sub-noun.
pub const NOUN: &str = "plan";
const SNAPSHOT: &str = "snapshot";
const DIFF: &str = "diff";
const INPUT: &str = "input";
const ID: &str = "id";
const OUT: &str = "output";
const OLD: &str = "old";
const NEW: &str = "new";
const JSON: &str = "json";

/// The parsed arguments of a `tools review plan` verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `tools review plan snapshot <file...|-> [--id N] [-o snap.json]`.
    Snapshot {
        /// The Markdown files, or `-` for standard input.
        inputs: Vec<PathBuf>,
        /// The `--id`.
        id: Option<String>,
        /// Where to write the snapshot; standard output when absent.
        out: Option<PathBuf>,
    },
    /// `tools review plan diff <old.json> <new.json> [--json]`.
    Diff {
        /// The earlier snapshot.
        old: PathBuf,
        /// The later snapshot.
        new: PathBuf,
        /// Whether to print `review-plan-diff/v1` JSON.
        json: bool,
    },
}

/// The `plan` sub-noun.
#[must_use]
pub fn command() -> Command {
    Command::new(NOUN)
        .about("Snapshot and diff the plan of issues (scope, non-goals, acceptance, dependencies)")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(SNAPSHOT)
                .about("Extract a review-plan/v1 snapshot from Markdown issue bodies (exit 2 on a missing section)")
                .arg(
                    Arg::new(INPUT)
                        .value_name("FILE")
                        .required(true)
                        .num_args(1..)
                        .help("Markdown file named <issue>.md, or - for standard input (needs --id)"),
                )
                .arg(
                    Arg::new(ID)
                        .long(ID)
                        .value_name("N")
                        .help("Issue number; required for standard input, else the numeric file stem"),
                )
                .arg(
                    Arg::new(OUT)
                        .short('o')
                        .long(OUT)
                        .value_name("FILE")
                        .help("Write the snapshot here instead of standard output"),
                ),
        )
        .subcommand(
            Command::new(DIFF)
                .about("Report what changed between two snapshots (exit 1 on a change or cycle)")
                .arg(Arg::new(OLD).value_name("OLD").required(true))
                .arg(Arg::new(NEW).value_name("NEW").required(true))
                .arg(
                    Arg::new(JSON)
                        .long(JSON)
                        .action(ArgAction::SetTrue)
                        .help("Print review-plan-diff/v1 JSON on standard output"),
                ),
        )
}

/// Reads the verb of the `plan` sub-noun.
///
/// # Errors
///
/// A [`UsageError`] for a missing verb.
pub fn parse(matches: &ArgMatches) -> Result<Arguments, UsageError> {
    let path = |matches: &ArgMatches, name: &str| {
        matches
            .get_one::<String>(name)
            .map(PathBuf::from)
            .unwrap_or_default()
    };
    match matches.subcommand() {
        Some((SNAPSHOT, verb)) => Ok(Arguments::Snapshot {
            inputs: verb
                .get_many::<String>(INPUT)
                .map(|values| values.map(PathBuf::from).collect())
                .unwrap_or_default(),
            id: verb.get_one::<String>(ID).cloned(),
            out: verb.get_one::<String>(OUT).map(PathBuf::from),
        }),
        Some((DIFF, verb)) => Ok(Arguments::Diff {
            old: path(verb, OLD),
            new: path(verb, NEW),
            json: verb.get_flag(JSON),
        }),
        _ => Err(usage(
            "a verb is required: `tools review plan snapshot|diff`",
        )),
    }
}
