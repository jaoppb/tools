//! The command line of `tools release arch`.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::path::{Path, PathBuf};

use crate::cli::CONFIG;

/// The noun of the Arch package verbs.
pub const ARCH: &str = "arch";
const UPDATE: &str = "update";
const CHECK: &str = "check";
const PUBLISH: &str = "publish";
const VERSION: &str = "version";
const DRY_RUN: &str = "dry-run";
const MANIFEST: &str = "manifest";

/// What `tools release arch` is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    /// `update <version> [--dry-run]`.
    Update {
        /// The release version, `X.Y.Z`.
        version: String,
        /// Report without writing.
        dry_run: bool,
    },
    /// `publish <version> [--dry-run]`.
    Publish {
        /// The release version, `X.Y.Z`.
        version: String,
        /// Stage and show the diff without committing or pushing.
        dry_run: bool,
    },
    /// `check [<version>]`.
    Check {
        /// The version every release package must be at, when given.
        version: Option<String>,
        /// Take that version from the `[release.version]` manifest instead.
        manifest: bool,
    },
}

/// The parsed arguments of `tools release arch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    config: Option<PathBuf>,
    verb: Verb,
}

impl Arguments {
    /// Reads the arguments of the `arch` noun (`matches` is its own).
    #[must_use]
    pub fn from_matches(matches: &ArgMatches) -> Self {
        let config = matches.get_one::<String>(CONFIG).map(PathBuf::from);
        let version = |m: &ArgMatches| m.get_one::<String>(VERSION).cloned();
        let verb = match matches.subcommand() {
            Some((UPDATE, m)) => Verb::Update {
                version: version(m).unwrap_or_default(),
                dry_run: m.get_flag(DRY_RUN),
            },
            Some((PUBLISH, m)) => Verb::Publish {
                version: version(m).unwrap_or_default(),
                dry_run: m.get_flag(DRY_RUN),
            },
            Some((_, m)) => Verb::Check {
                version: version(m),
                manifest: m.get_flag(MANIFEST),
            },
            None => Verb::Check {
                version: None,
                manifest: false,
            },
        };
        Self { config, verb }
    }

    /// The `--config` path, when given.
    #[must_use]
    pub fn config(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The verb.
    #[must_use]
    pub const fn verb(&self) -> &Verb {
        &self.verb
    }
}

/// The `arch` noun with its `update` and `check` verbs.
pub fn command() -> Command {
    Command::new(ARCH)
        .about("Update and check the Arch PKGBUILDs declared under [release.arch]")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new(UPDATE)
                .about(
                    "Point the PKGBUILDs at a published release: pkgver, pkgrel=1 and the sha256sums (-git packages are left alone)",
                )
                .arg(
                    Arg::new(VERSION)
                        .required(true)
                        .value_name("X.Y.Z")
                        .help("The published release version (a release candidate has no PKGBUILD)"),
                )
                .arg(
                    Arg::new(DRY_RUN)
                        .long(DRY_RUN)
                        .action(ArgAction::SetTrue)
                        .help("Fetch and verify everything, report what would change, write nothing"),
                ),
        )
        .subcommand(
            Command::new(PUBLISH)
                .about(
                    "Publish the packages that declare `aur` to the AUR: PKGBUILD, extra files and a generated .SRCINFO (the key comes from AUR_SSH_KEY or [release.arch.aur] ssh_key_env)",
                )
                .arg(
                    Arg::new(VERSION)
                        .required(true)
                        .value_name("X.Y.Z")
                        .help("The release version every published PKGBUILD must be at"),
                )
                .arg(
                    Arg::new(DRY_RUN)
                        .long(DRY_RUN)
                        .action(ArgAction::SetTrue)
                        .help("Clone anonymously over https, stage and show the diff; no key, no commit, no push"),
                ),
        )
        .subcommand(
            Command::new(CHECK)
                .about(
                    "Check the PKGBUILDs offline: declared lines present, bash syntax and makepkg --printsrcinfo when makepkg is installed",
                )
                .arg(
                    Arg::new(VERSION)
                        .value_name("X.Y.Z")
                        .help("Also require every release package to be at this pkgver"),
                )
                .arg(
                    Arg::new(MANIFEST)
                        .long(MANIFEST)
                        .action(ArgAction::SetTrue)
                        .conflicts_with(VERSION)
                        .help("Require every release package to be at the version of the [release.version] manifest (skipped at a release candidate, which has no PKGBUILD)"),
                ),
        )
}
