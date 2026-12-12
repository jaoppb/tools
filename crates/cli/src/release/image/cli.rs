//! The command line of `tools release image`.

use clap::{Arg, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The noun of the container image verbs.
pub const IMAGE: &str = "image";
const TAGS: &str = "tags";
const TAG: &str = "tag";

/// The parsed arguments of `tools release image`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    tag: String,
}

impl Arguments {
    /// Reads the arguments of the `image` noun (`matches` is its own).
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let config = matches.get_one::<String>(CONFIG).map(PathBuf::from);
        let tag = matches
            .subcommand_matches(TAGS)
            .and_then(|m| m.get_one::<String>(TAG))
            .cloned()
            .unwrap_or_default();
        Self { config, tag }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The release tag.
    #[must_use]
    pub fn tag(&self) -> &str {
        &self.tag
    }
}

/// The `image` noun with its `tags` verb.
pub fn command() -> Command {
    Command::new(IMAGE)
        .about("Container image tags of a release")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(TAGS)
                .about(
                    "Print the image tags of a release tag: X.Y.Z, X.Y and latest for a final release (see [release.image] floating), only X.Y.Z-rc.N for a release candidate",
                )
                .arg(
                    Arg::new(TAG)
                        .required(true)
                        .value_name("TAG")
                        .help("The release tag, X.Y.Z or X.Y.Z-rc.N behind the tag prefix"),
                ),
        )
}
