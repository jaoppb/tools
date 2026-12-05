//! The command line of `tools release bump`.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The verb that opens a version bump pull request.
pub const BUMP: &str = "bump";
const TARGET: &str = "target";
const ISSUE: &str = "issue";
const BASE: &str = "base";
const DATE: &str = "date";
const DRY_RUN: &str = "dry-run";
const RC: &str = "rc";

/// The parsed arguments of `tools release bump`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    target: String,
    issue: Option<String>,
    base: Option<String>,
    date: Option<String>,
    dry_run: bool,
    rc: bool,
}

impl Arguments {
    /// Reads the arguments of the `bump` verb.
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let text = |name: &str| matches.get_one::<String>(name).cloned();
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            target: text(TARGET).unwrap_or_default(),
            issue: text(ISSUE),
            base: text(BASE),
            date: text(DATE),
            dry_run: matches.get_flag(DRY_RUN),
            rc: matches.get_flag(RC),
        }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// `major`, `minor`, `patch`, `rc`, `final`, `X.Y.Z` or `X.Y.Z-rc.N`.
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// `--issue`, unparsed.
    #[must_use]
    pub fn issue(&self) -> Option<&str> {
        self.issue.as_deref()
    }

    /// `--base`, overriding `[release.bump] base`.
    #[must_use]
    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// `--date`, unparsed.
    #[must_use]
    pub fn date(&self) -> Option<&str> {
        self.date.as_deref()
    }

    /// Whether `--rc` was given: `major`, `minor` or `patch` starts a release candidate.
    #[must_use]
    pub const fn rc(&self) -> bool {
        self.rc
    }

    /// Whether `--dry-run` was given.
    #[must_use]
    pub const fn dry_run(&self) -> bool {
        self.dry_run
    }
}

/// The `bump` verb.
pub fn command() -> Command {
    Command::new(BUMP)
        .about(
            "Open a pull request bumping the version (and rotating the changelog, when [release.changelog] is set)",
        )
        .arg(
            Arg::new(TARGET)
                .required(true)
                .value_name("major|minor|patch|rc|final|X.Y.Z|X.Y.Z-rc.N")
                .help("The next major, minor or patch version (of a final release); rc: the next release candidate; final: the release of the current candidate; or an explicit version greater than the current one"),
        )
        .arg(
            Arg::new(ISSUE)
                .long(ISSUE)
                .value_name("N")
                .help("The bump issue; required when a [release.bump] template uses {issue} (the defaults do)"),
        )
        .arg(
            Arg::new(BASE)
                .long(BASE)
                .value_name("BRANCH")
                .help("The branch to start from and open the pull request against (default: [release.bump] base, else main)"),
        )
        .arg(
            Arg::new(DATE)
                .long(DATE)
                .value_name("YYYY-MM-DD")
                .help("The release date in the changelog heading (default: today in UTC)"),
        )
        .arg(
            Arg::new(RC)
                .long(RC)
                .action(ArgAction::SetTrue)
                .help("With major, minor or patch: start that version's first release candidate (X.Y.Z-rc.1)"),
        )
        .arg(
            Arg::new(DRY_RUN)
                .long(DRY_RUN)
                .action(ArgAction::SetTrue)
                .help("Check every precondition and print the plan without changing anything (the lock and verify commands are not run)"),
        )
}
