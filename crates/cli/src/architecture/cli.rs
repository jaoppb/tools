//! The command line of `tools architecture check`, parsed with clap.

use clap::{ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The verb that checks the Rust sources against `[architecture]` and writes nothing.
pub const CHECK: &str = "check";

/// The parsed arguments of `tools architecture check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
}

impl Arguments {
    /// Reads the arguments of the `check` verb.
    #[must_use]
    pub fn from_matches(_verb: &str, matches: &ArgMatches) -> Self {
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }
}

/// The `architecture` noun with its `check` verb.
pub fn command() -> Command {
    Command::new("architecture")
        .about("Checks the structure of the Rust code against [architecture] in tools.toml")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CHECK)
                .about("Exit 1 when a Rust file or Cargo manifest breaks an enabled rule"),
        )
}
