//! The command line of `tools release notes`.

use clap::{Arg, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The verb that prints the release notes of a tag.
pub const NOTES: &str = "notes";
const TAG: &str = "tag";
const REPO: &str = "repo";
const CHANGELOG: &str = "changelog";
const OUTPUT: &str = "output";

/// The parsed arguments of `tools release notes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    tag: String,
    repo: Option<String>,
    changelog: Option<PathBuf>,
    output: Option<PathBuf>,
}

impl Arguments {
    /// Reads the arguments of the `notes` verb.
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let text = |name: &str| matches.get_one::<String>(name).cloned();
        Self {
            config: text(CONFIG).map(PathBuf::from),
            tag: text(TAG).unwrap_or_default(),
            repo: text(REPO),
            changelog: text(CHANGELOG).map(PathBuf::from),
            output: text(OUTPUT).map(PathBuf::from),
        }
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

    /// `--repo`, `<owner>/<repo>`.
    #[must_use]
    pub fn repo(&self) -> Option<&str> {
        self.repo.as_deref()
    }

    /// `--changelog`, overriding `[release.changelog] file`.
    #[must_use]
    pub fn changelog(&self) -> Option<&Path> {
        self.changelog.as_deref()
    }

    /// `--output`; the notes go to standard output without it.
    #[must_use]
    pub fn output(&self) -> Option<&Path> {
        self.output.as_deref()
    }
}

/// The `notes` verb.
pub fn command() -> Command {
    Command::new(NOTES)
        .about(
            "Print the changelog section of a release tag with its relative links made absolute at the tag",
        )
        .arg(
            Arg::new(TAG)
                .required(true)
                .value_name("TAG")
                .help("The release tag, X.Y.Z or X.Y.Z-rc.N behind the tag prefix"),
        )
        .arg(
            Arg::new(REPO)
                .long(REPO)
                .value_name("OWNER/REPO")
                .help("The repository the links point at (default: $GITHUB_REPOSITORY, then the origin remote)"),
        )
        .arg(
            Arg::new(CHANGELOG)
                .long(CHANGELOG)
                .value_name("FILE")
                .help("The changelog to read (default: [release.changelog] file)"),
        )
        .arg(
            Arg::new(OUTPUT)
                .long(OUTPUT)
                .value_name("FILE")
                .help("Write the notes to FILE instead of standard output"),
        )
}
