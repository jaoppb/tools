//! The command line of `tools design`, parsed with clap.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The verb that checks the design files and writes nothing.
pub const CHECK: &str = "check";
/// The verb that prints the resolved lint rule catalogue.
pub const RULES: &str = "rules";
/// The verb that converts a legacy `design.json` once.
pub const MIGRATE: &str = "migrate";
/// The verb that writes platform theme files from the token file.
pub const GENERATE: &str = "generate";
const FORMAT: &str = "format";
const LEGACY: &str = "legacy";
const OUT: &str = "out";
const FORCE: &str = "force";
const PLATFORM: &str = "platform";

/// The output format of `tools design check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Lines on standard error.
    #[default]
    Text,
    /// A JSON report on standard output.
    Json,
    /// A SARIF 2.1.0 report on standard output.
    Sarif,
}

/// The parsed arguments of a `tools design` verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arguments {
    /// `tools design check`.
    Check {
        /// The `--config` path.
        config: Option<PathBuf>,
        /// The `--format`.
        format: Format,
    },
    /// `tools design rules --format json`.
    Rules {
        /// The `--config` path.
        config: Option<PathBuf>,
    },
    /// `tools design migrate <legacy>`.
    Migrate {
        /// The `--config` path.
        config: Option<PathBuf>,
        /// The legacy `design.json`.
        legacy: PathBuf,
        /// Where to write the tokens; `[design].tokens` when absent.
        out: Option<PathBuf>,
        /// Overwrite an existing file.
        force: bool,
    },
    /// `tools design generate [--platform <name>]`.
    Generate {
        /// The `--config` path.
        config: Option<PathBuf>,
        /// Restrict generation to one platform.
        platform: Option<String>,
    },
}

impl Arguments {
    /// Reads the arguments of `verb`.
    #[must_use]
    pub fn from_matches(verb: &str, matches: &ArgMatches) -> Self {
        let config = matches.get_one::<String>(CONFIG).map(PathBuf::from);
        match verb {
            RULES => Self::Rules { config },
            MIGRATE => Self::Migrate {
                config,
                legacy: matches
                    .get_one::<String>(LEGACY)
                    .map(PathBuf::from)
                    .unwrap_or_default(),
                out: matches.get_one::<String>(OUT).map(PathBuf::from),
                force: matches.get_flag(FORCE),
            },
            GENERATE => Self::Generate {
                config,
                platform: matches.get_one::<String>(PLATFORM).cloned(),
            },
            _ => Self::Check {
                config,
                format: match matches.get_one::<String>(FORMAT).map(String::as_str) {
                    Some("json") => Format::Json,
                    Some("sarif") => Format::Sarif,
                    _ => Format::Text,
                },
            },
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        match self {
            Self::Check { config, .. }
            | Self::Rules { config }
            | Self::Migrate { config, .. }
            | Self::Generate { config, .. } => config.as_deref(),
        }
    }
}

/// The `tools design` command.
#[must_use]
pub fn command() -> Command {
    Command::new("design")
        .about("Check design tokens, their docs and surfaces, and print the design lint rules")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CHECK)
                .about("Check the token file, platform mappings, docs and surfaces (exit 1 on an error)")
                .arg(
                    Arg::new(FORMAT)
                        .long(FORMAT)
                        .value_parser(["text", "json", "sarif"])
                        .default_value("text")
                        .help("Output format; json and sarif go to standard output"),
                ),
        )
        .subcommand(
            Command::new(RULES)
                .about("Print the resolved lint rule catalogue the adapters consume")
                .arg(
                    Arg::new(FORMAT)
                        .long(FORMAT)
                        .value_parser(["json"])
                        .default_value("json")
                        .help("Output format"),
                ),
        )
        .subcommand(
            Command::new(MIGRATE)
                .about("Convert a legacy Impeccable design.json into the DTCG token file, once")
                .arg(
                    Arg::new(LEGACY)
                        .value_name("DESIGN_JSON")
                        .required(true)
                        .help("The legacy design.json"),
                )
                .arg(
                    Arg::new(OUT)
                        .long(OUT)
                        .value_name("FILE")
                        .help("Where to write the tokens (default: [design].tokens)"),
                )
                .arg(
                    Arg::new(FORCE)
                        .long(FORCE)
                        .action(ArgAction::SetTrue)
                        .help("Overwrite the output file when it exists"),
                ),
        )
        .subcommand(
            Command::new(GENERATE)
                .about("Generate platform theme files from the DTCG token file")
                .arg(
                    Arg::new(PLATFORM)
                        .long(PLATFORM)
                        .value_name("NAME")
                        .help("Generate outputs for this platform only"),
                ),
        )
}
