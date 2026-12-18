//! The command line of `tools review ledger`.

use std::path::PathBuf;

use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::cli::UsageError;
use crate::review::cli::usage;
use crate::review::findings::cli::{INPUT, JSON, LENS, reviewer_args};

/// The sub-noun.
pub const NOUN: &str = "ledger";
const INIT: &str = "init";
const ADD: &str = "add";
const DISPOSE: &str = "dispose";
const BRIEF: &str = "brief";
const VERDICT: &str = "verdict";
const SHIFT: &str = "shift";
const LEDGER: &str = "ledger";
const BASE: &str = "base";
const LENSES: &str = "lenses";
const MAX_ROUNDS: &str = "max-rounds";
const FORCE: &str = "force";
const ROUND: &str = "round";
const SHA: &str = "sha";
const ID: &str = "id";
const TO: &str = "to";
const REASON: &str = "reason";
const DIFF: &str = "diff";

/// The parsed arguments of a `tools review ledger` verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `ledger init --ledger <path> --base <ref> [--lenses a,b] [--max-rounds N] [--force]`.
    Init {
        /// The ledger file.
        ledger: PathBuf,
        /// The ref the review is against.
        base: String,
        /// The initial active lenses.
        lenses: Vec<String>,
        /// The round limit.
        max_rounds: u32,
        /// Whether to overwrite an existing file.
        force: bool,
    },
    /// `ledger add --ledger <path> --lens <lens> --round N [--sha S] [--input FILE] [--json]`.
    Add {
        /// The ledger file.
        ledger: PathBuf,
        /// The lens that reviewed.
        lens: String,
        /// The round number.
        round: u32,
        /// The commit that was reviewed.
        sha: Option<String>,
        /// The reviewer output; standard input when absent.
        input: Option<PathBuf>,
        /// Whether to print JSON.
        json: bool,
    },
    /// `ledger dispose --ledger <path> <id> [--lens L] <fixed|rejected|deferred> [--reason T]`.
    Dispose {
        /// The ledger file.
        ledger: PathBuf,
        /// The finding id.
        id: String,
        /// The lens, when the id is in several.
        lens: Option<String>,
        /// The new disposition.
        to: String,
        /// Why.
        reason: Option<String>,
    },
    /// `ledger brief --ledger <path> --lens <lens> [--json]`.
    Brief {
        /// The ledger file.
        ledger: PathBuf,
        /// The lens.
        lens: String,
        /// Whether to print JSON.
        json: bool,
    },
    /// `ledger verdict --ledger <path> [--json]`.
    Verdict {
        /// The ledger file.
        ledger: PathBuf,
        /// Whether to print JSON.
        json: bool,
    },
    /// `ledger shift --ledger <path> [--diff FILE|-] [--sha S] [--lenses a,b]`.
    Shift {
        /// The ledger file.
        ledger: PathBuf,
        /// The unified diff of the delta; `-` for standard input.
        diff: Option<PathBuf>,
        /// The new `prev_round_sha`.
        sha: Option<String>,
        /// The new `active_lenses`.
        lenses: Option<Vec<String>>,
        /// Whether to print JSON.
        json: bool,
    },
}

fn ledger_arg() -> Arg {
    Arg::new(LEDGER)
        .long(LEDGER)
        .value_name("PATH")
        .required(true)
        .help("The review-ledger/v1 file (scratch space, never committed)")
}

fn json_arg() -> Arg {
    Arg::new(JSON)
        .long(JSON)
        .action(ArgAction::SetTrue)
        .help("Print JSON on standard output")
}

fn round_arg(required: bool) -> Arg {
    Arg::new(ROUND)
        .long(ROUND)
        .value_name("N")
        .required(required)
        .value_parser(clap::value_parser!(u32))
        .help("The round number, from 1")
}

/// The `ledger` sub-noun.
#[must_use]
pub fn command() -> Command {
    Command::new(NOUN)
        .about("The round ledger: dispositions, per-lens brief and computed verdict")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(INIT)
                .about("Create an empty ledger (refuses to overwrite without --force)")
                .arg(ledger_arg())
                .arg(Arg::new(BASE).long(BASE).value_name("REF").required(true))
                .arg(
                    Arg::new(LENSES)
                        .long(LENSES)
                        .value_name("A,B")
                        .value_delimiter(',')
                        .help("The initial active lenses"),
                )
                .arg(
                    Arg::new(MAX_ROUNDS)
                        .long(MAX_ROUNDS)
                        .value_name("N")
                        .value_parser(clap::value_parser!(u32))
                        .default_value("5"),
                )
                .arg(Arg::new(FORCE).long(FORCE).action(ArgAction::SetTrue)),
        )
        .subcommand(reviewer_args(
            Command::new(ADD)
                .about("Record a reviewer's output as a round (exit 2 and no write when invalid)")
                .arg(ledger_arg())
                .arg(round_arg(true))
                .arg(
                    Arg::new(SHA)
                        .long(SHA)
                        .value_name("SHA")
                        .help("The commit that was reviewed"),
                ),
            true,
        ))
        .subcommand(
            Command::new(DISPOSE)
                .about("Move an open finding to fixed, rejected or deferred")
                .arg(ledger_arg())
                .arg(Arg::new(ID).value_name("ID").required(true))
                .arg(
                    Arg::new(TO)
                        .value_name("DISPOSITION")
                        .required(true)
                        .value_parser(["fixed", "rejected", "deferred"]),
                )
                .arg(
                    Arg::new(LENS)
                        .long(LENS)
                        .value_name("LENS")
                        .help("Needed only when several lenses share the id"),
                )
                .arg(
                    Arg::new(REASON)
                        .long(REASON)
                        .value_name("TEXT")
                        .help("Required for rejected and deferred"),
                ),
        )
        .subcommand(
            Command::new(BRIEF)
                .about("The delta brief of one lens: its findings and nothing else")
                .arg(ledger_arg())
                .arg(Arg::new(LENS).long(LENS).value_name("LENS").required(true))
                .arg(json_arg()),
        )
        .subcommand(
            Command::new(VERDICT)
                .about("The computed round verdict (exit 0 approve, 1 reject)")
                .arg(ledger_arg())
                .arg(json_arg()),
        )
        .subcommand(
            Command::new(SHIFT)
                .about(
                    "Re-map open findings across a delta and update prev_round_sha / active_lenses",
                )
                .arg(ledger_arg())
                .arg(Arg::new(DIFF).long(DIFF).value_name("FILE").help(
                    "A unified diff of the delta (`git diff prev..HEAD`), or - for standard input",
                ))
                .arg(Arg::new(SHA).long(SHA).value_name("SHA"))
                .arg(
                    Arg::new(LENSES)
                        .long(LENSES)
                        .value_name("A,B")
                        .value_delimiter(',')
                        .help("Replace active_lenses"),
                )
                .arg(json_arg()),
        )
}

/// Reads the verb of the `ledger` sub-noun.
///
/// # Errors
///
/// A [`UsageError`] for a missing verb or a `shift` with nothing to do.
pub fn parse(matches: &ArgMatches) -> Result<Arguments, UsageError> {
    let text = |verb: &ArgMatches, name: &str| verb.get_one::<String>(name).cloned();
    let path = |verb: &ArgMatches| {
        verb.get_one::<String>(LEDGER)
            .map(PathBuf::from)
            .unwrap_or_default()
    };
    let list = |verb: &ArgMatches| {
        verb.get_many::<String>(LENSES)
            .map(|values| values.cloned().collect::<Vec<_>>())
    };
    match matches.subcommand() {
        Some((INIT, verb)) => Ok(Arguments::Init {
            ledger: path(verb),
            base: text(verb, BASE).unwrap_or_default(),
            lenses: list(verb).unwrap_or_default(),
            max_rounds: verb.get_one::<u32>(MAX_ROUNDS).copied().unwrap_or(5),
            force: verb.get_flag(FORCE),
        }),
        Some((ADD, verb)) => Ok(Arguments::Add {
            ledger: path(verb),
            lens: text(verb, LENS).unwrap_or_default(),
            round: verb.get_one::<u32>(ROUND).copied().unwrap_or(1),
            sha: text(verb, SHA),
            input: text(verb, INPUT).map(PathBuf::from),
            json: verb.get_flag(JSON),
        }),
        Some((DISPOSE, verb)) => Ok(Arguments::Dispose {
            ledger: path(verb),
            id: text(verb, ID).unwrap_or_default(),
            lens: text(verb, LENS),
            to: text(verb, TO).unwrap_or_default(),
            reason: text(verb, REASON),
        }),
        Some((BRIEF, verb)) => Ok(Arguments::Brief {
            ledger: path(verb),
            lens: text(verb, LENS).unwrap_or_default(),
            json: verb.get_flag(JSON),
        }),
        Some((VERDICT, verb)) => Ok(Arguments::Verdict {
            ledger: path(verb),
            json: verb.get_flag(JSON),
        }),
        Some((SHIFT, verb)) => {
            let arguments = Arguments::Shift {
                ledger: path(verb),
                diff: text(verb, DIFF).map(PathBuf::from),
                sha: text(verb, SHA),
                lenses: list(verb),
                json: verb.get_flag(JSON),
            };
            if let Arguments::Shift {
                diff: None,
                sha: None,
                lenses: None,
                ..
            } = arguments
            {
                return Err(usage("`ledger shift` needs --diff, --sha or --lenses"));
            }
            Ok(arguments)
        }
        _ => Err(usage(
            "a verb is required: `tools review ledger init|add|dispose|brief|verdict|shift`",
        )),
    }
}
