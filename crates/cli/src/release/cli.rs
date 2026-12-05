//! The command line of `tools release`, parsed with clap.

use clap::{Arg, ArgMatches, Command};
use std::path::PathBuf;

use crate::cli::CONFIG;

/// The read-only verb that reports the version and its tag.
pub const CHECK: &str = "check";
const TAG: &str = "tag";

/// The parsed arguments of `tools release check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    tag: Option<String>,
}

impl Arguments {
    /// Reads the arguments of the `check` verb.
    #[must_use]
    pub fn from_matches(_verb: &str, matches: &ArgMatches) -> Self {
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            tag: matches.get_one::<String>(TAG).cloned(),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&std::path::Path> {
        self.config.as_deref()
    }

    /// The tag given with `--tag`, which must be the release tag of the version.
    #[must_use]
    pub fn tag(&self) -> Option<&str> {
        self.tag.as_deref()
    }
}

/// The `release` noun with its `check` verb.
pub fn command() -> Command {
    Command::new("release")
        .about("Reports and checks the release version and its tag, as declared under [release]")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CHECK)
                .about(
                    "Print the version, its tag and whether origin has that tag; with --tag, exit 1 unless the tag is the version's release tag",
                )
                .arg(
                    Arg::new(TAG)
                        .long(TAG)
                        .value_name("TAG")
                        .help(
                            "Release tag to check against the version (offline: origin is not queried)",
                        ),
                ),
        )
}
