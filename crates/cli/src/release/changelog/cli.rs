//! The command line of `tools release changelog`.

use clap::{Arg, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The noun of the changelog verbs.
pub const CHANGELOG_NOUN: &str = "changelog";
const CHECK: &str = "check";
const VERSION: &str = "version";
const FILE: &str = "changelog";

/// The parsed arguments of `tools release changelog`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    version: String,
    changelog: Option<PathBuf>,
}

impl Arguments {
    /// Reads the arguments of the `changelog` noun (`matches` is its own).
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let sub = matches.subcommand_matches(CHECK);
        let text = |name: &str| sub.and_then(|m| m.get_one::<String>(name)).cloned();
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            version: text(VERSION).unwrap_or_default(),
            changelog: text(FILE).map(PathBuf::from),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The release version or tag given.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// `--changelog`, overriding `[release.changelog] file`.
    #[must_use]
    pub fn changelog(&self) -> Option<&Path> {
        self.changelog.as_deref()
    }
}

/// The `changelog` noun with its `check` verb.
pub fn command() -> Command {
    Command::new(CHANGELOG_NOUN)
        .about("Checks of the release changelog")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(CHECK)
                .about(
                    "Exit 1 when the section of a release lacks a heading required by [[release.changelog.required_sections]]; pass when it has no section yet",
                )
                .arg(
                    Arg::new(VERSION)
                        .required(true)
                        .value_name("VERSION")
                        .help("The release version X.Y.Z or X.Y.Z-rc.N, or its tag with the tag prefix"),
                )
                .arg(
                    Arg::new(FILE)
                        .long(FILE)
                        .value_name("FILE")
                        .help("The changelog to read (default: [release.changelog] file)"),
                ),
        )
}
