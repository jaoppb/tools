//! The command line of `tools release issue`.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The verb that files the bump issue of a release.
pub const ISSUE: &str = "issue";
const TARGET: &str = "target";
const BASE: &str = "base";
const PARENT: &str = "parent";
const DRY_RUN: &str = "dry-run";
const RC: &str = "rc";

/// The parsed arguments of `tools release issue`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    target: String,
    base: Option<String>,
    parent: Option<String>,
    dry_run: bool,
    rc: bool,
}

impl Arguments {
    /// Reads the arguments of the `issue` verb.
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let text = |name: &str| matches.get_one::<String>(name).cloned();
        Self {
            config: matches.get_one::<String>(CONFIG).map(PathBuf::from),
            target: text(TARGET).unwrap_or_default(),
            base: text(BASE),
            parent: text(PARENT),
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

    /// `--base`, overriding `[release.bump] base`.
    #[must_use]
    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// `--parent`, unparsed.
    #[must_use]
    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }

    /// Whether `--rc` was given.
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

/// The `issue` verb.
pub fn command() -> Command {
    Command::new(ISSUE)
        .about("File the release's version bump issue (reusing an open one), with its milestone and board card")
        .arg(
            Arg::new(TARGET)
                .required(true)
                .value_name("major|minor|patch|rc|final|X.Y.Z|X.Y.Z-rc.N")
                .help("The target of the bump the issue is for, resolved as `tools release bump` does; a release and its candidates share one issue"),
        )
        .arg(
            Arg::new(RC)
                .long(RC)
                .action(ArgAction::SetTrue)
                .help("With major, minor or patch: that version's first release candidate (X.Y.Z-rc.1)"),
        )
        .arg(
            Arg::new(BASE)
                .long(BASE)
                .value_name("BRANCH")
                .help("The branch the release is made from (default: [release.bump] base, else main)"),
        )
        .arg(
            Arg::new(PARENT)
                .long(PARENT)
                .value_name("N")
                .help("File the issue as a sub-issue of this one (default: [release.issue] parent)"),
        )
        .arg(
            Arg::new(DRY_RUN)
                .long(DRY_RUN)
                .action(ArgAction::SetTrue)
                .help("Check everything and print the issue that would be filed or reused, without writing"),
        )
}
